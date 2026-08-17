//! 轻量源码扫描（M1 临时实现，正式 tree-sitter 扫描器随 M1 落地）
//!
//! 从源码根扫描对象（Java=类全名 / 其他=相对路径）与对象间依赖。
//! 逻辑迁移自 spec-eval/scan.rs（评估链路验证过的轻量扫描）。
//! ⚠️ 临时：正式 spec-scan（tree-sitter）实现后替换。

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::Result;
use regex::Regex;

/// 扫描对象
#[derive(Debug, Clone)]
pub struct ScannedObject {
    pub id: String,
    pub rel_path: String,
    pub lang: String,
}

/// 扫描结果：对象 + 依赖（对象索引）
#[derive(Debug, Clone)]
pub struct ScanResult {
    pub objects: Vec<ScannedObject>,
    pub deps: Vec<(usize, usize, u32)>,
}

/// 扫描配置
pub struct ScanConfig {
    pub roots: Vec<String>,

    pub excludes: Vec<String>,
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

fn collect_files(
    project_root: &Path,
    cfg: &ScanConfig,
) -> Vec<(PathBuf, String)> {
    let mut out = Vec::new();
    for root in &cfg.roots {
        let root_abs = project_root.join(root);
        let root_str = root.replace('\\', "/");
        if root_abs.is_dir() {
            collect_dir(&root_abs, &root_str, cfg, &mut out);
        }
    }
    out
}

fn collect_dir(dir: &Path, rel_prefix: &str, cfg: &ScanConfig, out: &mut Vec<(PathBuf, String)>) {
    if let Ok(entries) = std::fs::read_dir(dir) {
        for e in entries.flatten() {
            let path = e.path();
            let rel = if rel_prefix.is_empty() {
                path.file_name().unwrap().to_string_lossy().to_string()
            } else {
                format!("{}/{}", rel_prefix, path.file_name().unwrap().to_string_lossy())
            };
            if cfg.excludes.iter().any(|x| rel.starts_with(&format!("{}/", x)) || rel == *x) {
                continue;
            }
            if path.is_dir() {
                collect_dir(&path, &rel, cfg, out);
            } else {
                let ext = Path::new(&rel).extension().and_then(|e| e.to_str()).unwrap_or("");
                if lang_of(ext).is_some() {
                    out.push((path, rel));
                }
            }
        }
    }
}

/// Java 类全名（package + 主类名）
fn java_class_fqn(rel: &str, content: &str) -> (String, String) {
    let file_stem = Path::new(rel)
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

/// Java：import（simple, full）+ 代码标识符
fn java_refs(content: &str) -> (Vec<(String, String)>, Vec<String>) {
    let re = Regex::new(r"(?m)^\s*import\s+(?:static\s+)?([\w.]+)").unwrap();
    let imports: Vec<(String, String)> = re
        .captures_iter(content)
        .filter_map(|c| c.get(1))
        .map(|m| {
            let full = m.as_str().to_string();
            let simple = full.rsplit('.').next().unwrap_or("").to_string();
            (simple, full)
        })
        .collect();
    let idre = Regex::new(r"\b[A-Z]\w+\b").unwrap();
    let mut seen = HashSet::new();
    let mut ids = Vec::new();
    for m in idre.find_iter(content) {
        let s = m.as_str();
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

/// 提取 import 类全名（M2.5 代码级检查用；Java import 是形式语法，正则确定性可靠）
pub fn extract_imports(content: &str, lang: &str) -> Vec<String> {
    if lang == "java" {
        let re = Regex::new(r"(?m)^import\s+(?:static\s+)?([\w.]+)").unwrap();
        return re
            .captures_iter(content)
            .filter_map(|c| c.get(1))
            .map(|m| m.as_str().to_string())
            .collect();
    }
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

/// 轻量扫描：源码根 → 对象 + 依赖
pub fn scan_lite(project_root: &Path, cfg: &ScanConfig) -> Result<ScanResult> {
    let files = collect_files(project_root, cfg);
    let mut objects = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut contents: Vec<(String, String)> = Vec::new(); // (rel, content)

    for (path, rel) in &files {
        let content = std::fs::read_to_string(path).unwrap_or_default();
        let lang = lang_of(Path::new(&rel).extension().and_then(|e| e.to_str()).unwrap_or(""))
            .unwrap_or("other")
            .to_string();
        let id = if lang == "java" {
            let (fqn, _) = java_class_fqn(rel, &content);
            fqn
        } else {
            rel.clone()
        };
        if !index.contains_key(&id) {
            let idx = objects.len();
            index.insert(id.clone(), idx);
            objects.push(ScannedObject {
                id,
                rel_path: rel.clone(),
                lang,
            });
        }
        contents.push((rel.clone(), content));
    }

    // Java 索引：simple name / package
    let mut simple_to_fqn: HashMap<String, Vec<String>> = HashMap::new();
    let mut pkg_to_fqns: HashMap<String, Vec<String>> = HashMap::new();
    for o in &objects {
        if o.lang == "java" {
            let simple = o.id.rsplit('.').next().unwrap_or("").to_string();
            let pkg = o.id.strip_suffix(&format!(".{}", simple)).unwrap_or("").to_string();
            simple_to_fqn.entry(simple).or_default().push(o.id.clone());
            pkg_to_fqns.entry(pkg).or_default().push(o.id.clone());
        }
    }

    let mut dep_counter: HashMap<(usize, usize), u32> = HashMap::new();
    for (rel, content) in &contents {
        let lang = lang_of(Path::new(&rel).extension().and_then(|e| e.to_str()).unwrap_or(""))
            .unwrap_or("other");
        if lang == "other" {
            continue;
        }
        let from_id = if lang == "java" {
            let (fqn, _) = java_class_fqn(rel, content);
            fqn
        } else {
            rel.clone()
        };
        let Some(&from_idx) = index.get(&from_id) else { continue };
        let mut targets: HashSet<String> = HashSet::new();

        if lang == "java" {
            let (imports, body_ids) = java_refs(content);
            let simple_self = from_id.rsplit('.').next().unwrap_or("");
            let pkg_self = from_id.strip_suffix(&format!(".{}", simple_self)).unwrap_or("");
            for (_, full) in &imports {
                if index.contains_key(full) {
                    targets.insert(full.clone());
                }
            }
            for id in body_ids {
                if id == simple_self {
                    continue;
                }
                if let Some((_, full)) = imports.iter().find(|(s, _)| s == &id) {
                    if index.contains_key(full) {
                        targets.insert(full.clone());
                        continue;
                    }
                }
                if let Some(fqns) = pkg_to_fqns.get(pkg_self) {
                    if let Some(f) = fqns.iter().find(|f| f.ends_with(&format!(".{}", id))) {
                        targets.insert(f.clone());
                        continue;
                    }
                }
                if let Some(fqns) = simple_to_fqn.get(&id) {
                    if fqns.len() == 1 {
                        targets.insert(fqns[0].clone());
                    }
                }
            }
        } else {
            for imp in extract_imports(content, lang) {
                if index.contains_key(&imp) {
                    targets.insert(imp.clone());
                }
            }
        }

        for t in targets {
            if t != from_id {
                if let Some(&to_idx) = index.get(&t) {
                    *dep_counter.entry((from_idx, to_idx)).or_insert(0) += 1;
                }
            }
        }
    }

    let mut deps: Vec<(usize, usize, u32)> = dep_counter
        .into_iter()
        .map(|((f, t), w)| (f, t, w))
        .collect();
    deps.sort_by_key(|&(f, t, _)| (f, t));

    Ok(ScanResult { objects, deps })
}

// ---------- B3 依赖提取（M2.5 代码级检查，B1 正则 import 的扩展）----------
//
// ⚠️ 方案 B（2026-08-17）：MVP 用正则提取「可靠子集」——import + extends + implements
//    + 全限定名引用，覆盖主要绕过形态（继承链藏依赖 / 全限定名直引）。
//    字段类型 / 方法调用（calls）正则不可靠，留给后续「扫描器统一优化」里程碑
//    用 tree-sitter 提取器替换（届时只换本函数实现，判定层不动）。

/// 剥离 Java 注释 / 字符串 / 字符字面量（保留换行），避免正则误抓
fn strip_java_lexicals(content: &str) -> String {
    let mut out = String::with_capacity(content.len());
    let chars: Vec<char> = content.chars().collect();
    let n = chars.len();
    let mut i = 0;
    while i < n {
        let c = chars[i];
        // 行注释 //
        if c == '/' && i + 1 < n && chars[i + 1] == '/' {
            while i < n && chars[i] != '\n' {
                out.push(' ');
                i += 1;
            }
            continue;
        }
        // 块注释 /* */
        if c == '/' && i + 1 < n && chars[i + 1] == '*' {
            out.push(' ');
            i += 1;
            while i + 1 < n && !(chars[i] == '*' && chars[i + 1] == '/') {
                out.push(if chars[i] == '\n' { '\n' } else { ' ' });
                i += 1;
            }
            i += 2.min(n - i);
            out.push(' ');
            continue;
        }
        // 字符串 "..."（保留换行位置）
        if c == '"' {
            out.push(' ');
            i += 1;
            while i < n && chars[i] != '"' {
                if chars[i] == '\\' && i + 1 < n {
                    i += 1;
                }
                out.push(if chars[i] == '\n' { '\n' } else { ' ' });
                i += 1;
            }
            if i < n {
                out.push(' ');
            }
            i += 1;
            continue;
        }
        // 字符字面量 '...'
        if c == '\'' {
            out.push(' ');
            i += 1;
            while i < n && chars[i] != '\'' {
                if chars[i] == '\\' && i + 1 < n {
                    i += 1;
                }
                out.push(if chars[i] == '\n' { '\n' } else { ' ' });
                i += 1;
            }
            if i < n {
                out.push(' ');
            }
            i += 1;
            continue;
        }
        out.push(c);
        i += 1;
    }
    out
}

/// 类型引用 → 类名（去泛型）：`com.x.Y` → `com.x.Y`；`Base<T>` → `Base`
fn simple_or_fqn(t: &str) -> Option<String> {
    let base = t.split('<').next().unwrap_or(t).trim();
    if base.is_empty() {
        None
    } else {
        Some(base.to_string())
    }
}

/// 提取一个文件的所有依赖目标（全限定类名）——B3 正则版
///
/// 三类可靠形态：import + extends + implements + 全限定名引用。
/// 非 Java 语言回退到 extract_imports（原行为）。
/// ⚠️ 临时实现：后续 tree-sitter 提取器替换本函数（签名不变）。
pub fn extract_deps(content: &str, lang: &str) -> Vec<String> {
    if lang != "java" {
        return extract_imports(content, lang);
    }
    let src = strip_java_lexicals(content);
    let mut out: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    // 1. import（现有逻辑）
    for imp in extract_imports(&src, "java") {
        if seen.insert(imp.clone()) {
            out.push(imp);
        }
    }

    // 2. extends：class/interface/enum/record X extends Y
    let ext_re = Regex::new(r"(?m)\b(?:class|interface|enum|record)\s+\w+\s+extends\s+([\w$.<>]+)").unwrap();
    for c in ext_re.captures_iter(&src) {
        if let Some(m) = c.get(1) {
            if let Some(fqn) = simple_or_fqn(m.as_str()) {
                if seen.insert(fqn.clone()) {
                    out.push(fqn);
                }
            }
        }
    }

    // 3. implements：class X implements A, B, C
    let imp_re = Regex::new(r"(?m)\bclass\s+\w+\s+implements\s+([\w$.,\s<>]+)").unwrap();
    for c in imp_re.captures_iter(&src) {
        if let Some(m) = c.get(1) {
            for part in m.as_str().split(',') {
                if let Some(fqn) = simple_or_fqn(part) {
                    if seen.insert(fqn.clone()) {
                        out.push(fqn);
                    }
                }
            }
        }
    }

    // 4. 全限定名引用：小写/混合前缀 + 大写类名（可嵌套类），排除 import/package 行
    let fqn_re = Regex::new(r"\b(?:[a-z_$][\w$]*\.)+[A-Z][\w$]*(?:\.[A-Z][\w$]*)*").unwrap();
    for m in fqn_re.find_iter(&src) {
        let line_start = src[..m.start()].rfind('\n').map(|i| i + 1).unwrap_or(0);
        let trimmed = src[line_start..].trim_start();
        if trimmed.starts_with("import ") || trimmed.starts_with("package ") {
            continue; // import 已单独提取；package 不是依赖
        }
        let s = m.as_str().to_string();
        if seen.insert(s.clone()) {
            out.push(s);
        }
    }

    out
}
