//! 轻量源码扫描器（评估用临时方案）
//!
//! 从源码根扫描出「对象全集」（Java=类全名，其他语言=相对项目根的文件路径）
//! 与对象间依赖，供 DS 解析展开与 MDG 构建。
//!
//! Java 依赖解析要点：
//!   - import 精确类名 → 边（跨包）
//!   - 代码中大写标识符（`\b[A-Z]\w+\b`）→ 同包类匹配 → 边（**同包引用无 import**，
//!     必须靠标识符匹配，否则 PetClinic 这类同包密集项目依赖网会严重稀疏）
//!
//! > ⚠️ 临时实现：评估链路（DS 基准 + Bunch 基线）的支撑工具。
//! > 正式扫描器为 spec-scan（tree-sitter AST），M1 实现时替换本扫描器。

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::Result;
use regex::Regex;

/// 扫描对象（= MDG 节点 = 聚类对象）
#[derive(Debug, Clone)]
pub struct Object {
    /// 对象标识：Java=类全名（如 `com.x.Y`）；其他语言=相对项目根路径（`/` 分隔）
    pub id: String,
    /// 相对项目根的文件路径（`/` 分隔），供 DS 目录/文件路径条目匹配
    pub rel_path: String,
    /// 语言：java/ts/py/go/cs/other
    pub lang: &'static str,
}

/// 项目扫描结果
#[derive(Debug, Clone)]
pub struct ScanResult {
    pub objects: Vec<Object>,
    /// 对象标识 → index
    pub index: HashMap<String, usize>,
    /// 聚合依赖：(from_idx, to_idx, weight)
    pub deps: Vec<(usize, usize, u32)>,
}

impl ScanResult {
    pub fn dep_pairs(&self) -> Vec<(String, String, u32)> {
        self.deps
            .iter()
            .map(|&(f, t, w)| (self.objects[f].id.clone(), self.objects[t].id.clone(), w))
            .collect()
    }
}

/// 扫描配置：源码根（相对项目根）+ 排除前缀（相对项目根）
pub struct ScanConfig {
    pub roots: Vec<String>,
    pub excludes: Vec<String>,
}

fn is_excluded(rel: &str, excludes: &[String]) -> bool {
    excludes.iter().any(|e| rel.starts_with(&format!("{}/", e)) || rel == e)
}

fn lang_of(ext: &str) -> Option<&'static str> {
    match ext {
        "java" => Some("java"),
        "ts" | "tsx" | "js" | "jsx" => Some("ts"),
        "py" => Some("py"),
        "go" => Some("go"),
        "cs" => Some("cs"),
        _ => None,
    }
}

fn collect_files(project_root: &Path, cfg: &ScanConfig) -> Vec<(PathBuf, String)> {
    let mut out = Vec::new();
    for root in &cfg.roots {
        let root_abs = project_root.join(root);
        let root_str = root.replace('\\', "/");
        if !root_abs.is_dir() {
            eprintln!("  [warn] 源码根不存在: {}", root_abs.display());
            continue;
        }
        collect_dir(&root_abs, &root_str, cfg, &mut out);
    }
    out
}

fn collect_dir(dir: &Path, rel_prefix: &str, cfg: &ScanConfig, out: &mut Vec<(PathBuf, String)>) {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return,
    };
    for e in entries.flatten() {
        let path = e.path();
        let rel = if rel_prefix.is_empty() {
            path.file_name().unwrap().to_string_lossy().to_string()
        } else {
            format!("{}/{}", rel_prefix, path.file_name().unwrap().to_string_lossy())
        };
        if path.is_dir() {
            if is_excluded(&rel, &cfg.excludes) {
                continue;
            }
            collect_dir(&path, &rel, cfg, out);
        } else {
            if is_excluded(&rel, &cfg.excludes) {
                continue;
            }
            let ext = Path::new(&rel)
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("");
            if lang_of(ext).is_some() {
                out.push((path, rel));
            }
        }
    }
}

// ─── Java 解析 ──────────────────────────────────────────────────

/// 解析 Java 文件：类全名 + 主类名
fn java_class_fqn(rel_path: &str, content: &str) -> (String, String) {
    let file_stem = Path::new(rel_path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Unknown")
        .to_string();
    let pkg_re = Regex::new(r"(?m)^\s*package\s+([\w.]+)\s*;").unwrap();
    let pkg = pkg_re
        .captures_iter(content)
        .next()
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string())
        .unwrap_or_default();
    let type_re = Regex::new(r"(?m)\b(?:public\s+)?(?:class|interface|enum|record)\s+(\w+)").unwrap();
    let mut primary = file_stem.clone();
    for c in type_re.captures_iter(content) {
        let name = c.get(1).unwrap().as_str();
        if name == file_stem {
            primary = name.to_string();
            break;
        }
        if primary == file_stem {
            primary = name.to_string();
        }
    }
    let fqn = if pkg.is_empty() {
        primary.clone()
    } else {
        format!("{}.{}", pkg, primary)
    };
    (fqn, primary)
}

/// 提取 Java 文件的依赖线索：精确 import 列表 + 代码中大写标识符
fn java_imports_and_bodies(content: &str) -> (Vec<(String, String)>, Vec<String>) {
    let re = Regex::new(r"(?m)^\s*import\s+(?:static\s+)?([\w.*]+)").unwrap();
    let mut imports: Vec<(String, String)> = Vec::new();
    for c in re.captures_iter(content) {
        let full = c.get(1).unwrap().as_str().to_string();
        if full.ends_with(".*") {
            continue;
        }
        let simple = full.rsplit('.').next().unwrap_or("").to_string();
        if simple.is_empty() {
            continue;
        }
        imports.push((simple, full));
    }

    let idre = Regex::new(r"\b[A-Z]\w+\b").unwrap();
    let mut seen = HashSet::new();
    let mut ids = Vec::new();
    for m in idre.find_iter(content) {
        let s = m.as_str();
        // 跳过 import/package 行（该行的类名是声明非引用）
        let line_start = content[..m.start()].rfind('\n').map(|i| i + 1).unwrap_or(0);
        let trimmed = content[line_start..m.end()].trim_start();
        if trimmed.starts_with("import ") || trimmed.starts_with("package ") {
            continue;
        }
        if seen.insert(s.to_string()) {
            ids.push(s.to_string());
        }
    }
    (imports, ids)
}

// ─── 非 Java import 提取 ────────────────────────────────────────

fn extract_imports(content: &str, lang: &str) -> Vec<String> {
    match lang {
        "ts" => {
            let re = Regex::new(r#"(?:from\s+['"])([^'"]+)(?:['"])"#).unwrap();
            let mut out: Vec<String> = re
                .captures_iter(content)
                .filter_map(|c| c.get(1))
                .map(|m| m.as_str().to_string())
                .collect();
            let re2 = Regex::new(r#"(?:^|\s)import\s+['"]([^'"]+)['"]"#).unwrap();
            for c in re2.captures_iter(content) {
                if let Some(m) = c.get(1) {
                    out.push(m.as_str().to_string());
                }
            }
            out
        }
        "py" => {
            let re = Regex::new(r"(?m)^\s*(?:import\s+([\w.]+)|from\s+([\w.]+)\s+import)").unwrap();
            re.captures_iter(content)
                .filter_map(|c| c.get(1).or_else(|| c.get(2)))
                .map(|m| m.as_str().to_string())
                .collect()
        }
        "go" => {
            let mut out = Vec::new();
            if content.contains("import (") {
                let re2 = Regex::new(r#"(?m)^\s+"([\w./-]+)""#).unwrap();
                for c in re2.captures_iter(content) {
                    if let Some(m) = c.get(1) {
                        out.push(m.as_str().to_string());
                    }
                }
            }
            let re = Regex::new(r#"(?m)^\s*import\s+"([^"]+)""#).unwrap();
            for c in re.captures_iter(content) {
                if let Some(m) = c.get(1) {
                    out.push(m.as_str().to_string());
                }
            }
            out
        }
        "cs" => {
            let re = Regex::new(r"(?m)^\s*using\s+([\w.]+)\s*;").unwrap();
            re.captures_iter(content)
                .filter_map(|c| c.get(1))
                .map(|m| m.as_str().to_string())
                .collect()
        }
        _ => Vec::new(),
    }
}

/// 扫描项目
pub fn scan_project(project_root: &Path, cfg: &ScanConfig) -> Result<ScanResult> {
    let files = collect_files(project_root, cfg);

    // 第一遍：建对象 + Java 索引
    let mut objects = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut fqn_to_rel: HashMap<String, String> = HashMap::new();
    // Java 辅助索引
    let mut simple_to_fqn: HashMap<String, Vec<String>> = HashMap::new();
    let mut pkg_to_fqns: HashMap<String, Vec<String>> = HashMap::new();
    // 文件读取缓存（避免二次读）
    let mut contents: Vec<(String, String)> = Vec::new(); // (rel, content)

    for (path, rel) in &files {
        let content = std::fs::read_to_string(path).unwrap_or_default();
        let lang = lang_of(Path::new(&rel).extension().and_then(|e| e.to_str()).unwrap_or(""))
            .unwrap_or("other");
        let id = if lang == "java" {
            let (fqn, simple) = java_class_fqn(rel, &content);
            fqn_to_rel.insert(fqn.clone(), rel.clone());
            let pkg = fqn.strip_suffix(&format!(".{}", simple)).unwrap_or("").to_string();
            simple_to_fqn.entry(simple.clone()).or_default().push(fqn.clone());
            pkg_to_fqns.entry(pkg).or_default().push(fqn.clone());
            fqn
        } else {
            rel.clone()
        };
        if index.contains_key(&id) {
            contents.push((rel.clone(), content));
            continue; // 重复 id：跳过（罕见）
        }
        let idx = objects.len();
        index.insert(id.clone(), idx);
        objects.push(Object {
            id,
            rel_path: rel.clone(),
            lang,
        });
        contents.push((rel.clone(), content));
    }

    // 第二遍：解析依赖
    let mut dep_counter: HashMap<(usize, usize), u32> = HashMap::new();

    for (rel, content) in &contents {
        let lang = lang_of(Path::new(&rel).extension().and_then(|e| e.to_str()).unwrap_or(""))
            .unwrap_or("other");
        if lang == "other" {
            continue;
        }
        let from_id = if lang == "java" {
            let (fqn, _) = java_class_fqn(rel, &content);
            fqn
        } else {
            rel.clone()
        };
        let Some(&from_idx) = index.get(&from_id) else { continue };
        let targets = if lang == "java" {
            resolve_java_targets(&from_id, content, &index, &simple_to_fqn, &pkg_to_fqns)
        } else {
            resolve_other_targets(&from_id, content, lang, rel, &index, &fqn_to_rel)
        };
        for t in targets {
            if t == from_id {
                continue;
            }
            if let Some(&to_idx) = index.get(&t) {
                *dep_counter.entry((from_idx, to_idx)).or_insert(0) += 1;
            }
        }
    }

    let mut deps: Vec<(usize, usize, u32)> = dep_counter
        .into_iter()
        .map(|((f, t), w)| (f, t, w))
        .collect();
    deps.sort_by_key(|&(f, t, _)| (f, t));

    Ok(ScanResult { objects, index, deps })
}

/// Java：import 精确类 + 代码标识符 → 同包/已 import 类
fn resolve_java_targets(
    from_id: &str,
    content: &str,
    index: &HashMap<String, usize>,
    simple_to_fqn: &HashMap<String, Vec<String>>,
    pkg_to_fqns: &HashMap<String, Vec<String>>,
) -> Vec<String> {
    let (imports, body_ids) = java_imports_and_bodies(content);
    let simple_self = from_id.rsplit('.').next().unwrap_or("");
    let pkg_self = from_id.strip_suffix(&format!(".{}", simple_self)).unwrap_or("");

    let mut targets: HashSet<String> = HashSet::new();
    // 1) import 精确类
    for (_, full) in &imports {
        if index.contains_key(full) {
            targets.insert(full.clone());
        }
    }
    // 2) 代码标识符
    for id in body_ids {
        if id == simple_self {
            continue;
        }
        // 2a) 已 import 的 simple name → 精确类
        if let Some((_, full)) = imports.iter().find(|(s, _)| s == &id) {
            if index.contains_key(full) {
                targets.insert(full.clone());
                continue;
            }
        }
        // 2b) 同包类（Java 同包引用无需 import）
        if let Some(fqns) = pkg_to_fqns.get(pkg_self) {
            if fqns.iter().any(|f| f.ends_with(&format!(".{}", id))) {
                // 找该 simple 对应的同包 fqn
                if let Some(f) = fqns.iter().find(|f| f.ends_with(&format!(".{}", id))) {
                    targets.insert(f.clone());
                    continue;
                }
            }
        }
        // 2c) 唯一简单名（跨包引用但 import 遗漏时兜底，仅当唯一）
        if let Some(fqns) = simple_to_fqn.get(&id) {
            if fqns.len() == 1 {
                targets.insert(fqns[0].clone());
            }
        }
    }
    targets.into_iter().collect()
}

/// 非 Java：import 目标匹配对象
fn resolve_other_targets(
    from_id: &str,
    content: &str,
    lang: &str,
    rel: &str,
    index: &HashMap<String, usize>,
    fqn_to_rel: &HashMap<String, String>,
) -> Vec<String> {
    let mut out = Vec::new();
    for imp in extract_imports(content, lang) {
        match lang {
            "ts" => {
                if let Some(t) = resolve_ts_import(&imp, rel, index, fqn_to_rel) {
                    out.push(t);
                }
            }
            "py" => {
                if let Some(t) = resolve_py_import(&imp, index) {
                    out.push(t);
                }
            }
            "go" => {
                if let Some(t) = resolve_go_import(&imp, index) {
                    out.push(t);
                }
            }
            "cs" => {
                if let Some(t) = resolve_cs_import(&imp, index) {
                    out.push(t);
                }
            }
            _ => {}
        }
    }
    let _ = from_id;
    out
}

/// TS/JS：相对导入 → 匹配对象
fn resolve_ts_import(
    imp: &str,
    from_rel: &str,
    index: &HashMap<String, usize>,
    fqn_to_rel: &HashMap<String, String>,
) -> Option<String> {
    if imp.starts_with('.') {
        let from_dir = Path::new(from_rel).parent().unwrap_or(Path::new(""));
        let base = normalize_leading_dots(&from_dir.join(imp).to_string_lossy().replace('\\', "/"));
        let mut candidates = vec![base.clone()];
        if !base.ends_with(".ts") && !base.ends_with(".tsx") && !base.ends_with(".js") {
            candidates.push(format!("{}.ts", base));
            candidates.push(format!("{}.tsx", base));
            candidates.push(format!("{}.js", base));
            candidates.push(format!("{}/index.ts", base));
            candidates.push(format!("{}/index.tsx", base));
        }
        for c in candidates {
            if index.contains_key(&c) {
                return Some(c);
            }
        }
        return None;
    }
    if index.contains_key(imp) {
        return Some(imp.to_string());
    }
    if let Some(rel) = fqn_to_rel.get(imp) {
        return Some(rel.clone());
    }
    None
}

fn normalize_leading_dots(p: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for seg in p.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    parts.join("/")
}

fn resolve_py_import(imp: &str, index: &HashMap<String, usize>) -> Option<String> {
    let module_path = imp.replace('.', "/");
    for c in [format!("{}.py", module_path), format!("{}/__init__.py", module_path)] {
        if index.contains_key(&c) {
            return Some(c);
        }
    }
    if index.contains_key(imp) {
        return Some(imp.to_string());
    }
    None
}

fn resolve_go_import(imp: &str, index: &HashMap<String, usize>) -> Option<String> {
    if index.contains_key(imp) {
        return Some(imp.to_string());
    }
    let prefix = format!("{}/", imp.trim_start_matches('/'));
    for id in index.keys() {
        if id.starts_with(&prefix) {
            return Some(id.clone());
        }
    }
    None
}

fn resolve_cs_import(imp: &str, index: &HashMap<String, usize>) -> Option<String> {
    if index.contains_key(imp) {
        return Some(imp.to_string());
    }
    None
}
