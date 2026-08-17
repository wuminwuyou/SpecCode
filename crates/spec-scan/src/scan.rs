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
    /// 对象 id → index（spec-eval ds.rs 消费）
    pub index: HashMap<String, usize>,
    pub deps: Vec<(usize, usize, u32)>,
}

impl ScanResult {
    /// (from_id, to_id, weight)——spec-eval 写 MDG 用
    pub fn dep_pairs(&self) -> Vec<(String, String, u32)> {
        self.deps
            .iter()
            .map(|&(f, t, w)| (self.objects[f].id.clone(), self.objects[t].id.clone(), w))
            .collect()
    }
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
        "rs" => Some("rs"),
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

/// Java 对象 id：package + 主类型（文件名匹配；tree-sitter 提取，与 scan_lite 对象发现一致）
fn java_object_id(rel: &str, content: &str) -> String {
    let refs = crate::java_tree::parse_java(content);
    let file_stem = Path::new(rel)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Unknown");
    let primary = refs
        .types
        .iter()
        .find(|t| t.name == file_stem)
        .map(|t| t.name.clone())
        .or_else(|| refs.types.first().map(|t| t.name.clone()))
        .unwrap_or_else(|| file_stem.to_string());
    match &refs.package {
        Some(p) if !p.is_empty() => format!("{}.{}", p, primary),
        _ => primary,
    }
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
            java_object_id(rel, &content)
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

    // Java 索引：simple name / package；全对象 id → rel_path（ts 裸路径解析用）
    let mut simple_to_fqn: HashMap<String, Vec<String>> = HashMap::new();
    let mut pkg_to_fqns: HashMap<String, Vec<String>> = HashMap::new();
    let mut fqn_to_rel: HashMap<String, String> = HashMap::new();
    for o in &objects {
        fqn_to_rel.insert(o.id.clone(), o.rel_path.clone());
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
            java_object_id(rel, content)
        } else {
            rel.clone()
        };
        let Some(&from_idx) = index.get(&from_id) else { continue };
        let mut targets: HashSet<String> = HashSet::new();

        if lang == "java" {
            // tree-sitter 依赖提取：import 精确 + full 类型引用 + simple 解析（import/同包/唯一名）
            let refs = crate::java_tree::parse_java(content);
            let simple_self = from_id.rsplit('.').next().unwrap_or("");
            let pkg_self = from_id.strip_suffix(&format!(".{}", simple_self)).unwrap_or("");
            for full in &refs.imports {
                if index.contains_key(full) {
                    targets.insert(full.clone());
                }
            }
            // full 类型引用（scoped 完整 FQN：字段/局部变量/参数/返回类型/静态调用）
            for r in refs
                .type_refs
                .iter()
                .chain(refs.calls.iter())
                .filter_map(|r| r.full.as_ref())
            {
                if index.contains_key(r) {
                    targets.insert(r.clone());
                }
            }
            // simple 类型引用解析：import 映射 / 同包 / 唯一 simple 名
            let simples: Vec<&str> = refs
                .type_refs
                .iter()
                .chain(refs.calls.iter())
                .map(|t| t.simple.as_str())
                .collect();
            for id in simples {
                if id == simple_self {
                    continue;
                }
                if let Some(full) = refs.imports.iter().find(|imp| {
                    imp.rsplit('.').next().map(|s| s == id).unwrap_or(false)
                }) {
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
                if let Some(fqns) = simple_to_fqn.get(id) {
                    if fqns.len() == 1 {
                        targets.insert(fqns[0].clone());
                    }
                }
            }
        } else {
            // 非 Java：逐语言 resolver（回流自 spec-eval，评估链路验证过的逻辑）
            for t in resolve_other_targets(content, lang, rel, &index, &fqn_to_rel) {
                targets.insert(t);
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

    Ok(ScanResult {
        objects,
        index,
        deps,
    })
}

/// 提取一个文件的所有依赖目标（全限定类名/模块路径）——tree-sitter 版（多语言 AST）
///
/// 各语言：java 五关系（import/extends/implements/字段/调用）；rust use 首段（crate 名）；
/// ts import 目标；其余回退 extract_imports（正则）。
pub fn extract_deps(content: &str, lang: &str) -> Vec<String> {
    match lang {
        "java" => extract_java_deps(content),
        "rs" => {
            let refs = crate::rust_tree::parse_rust(content);
            refs.uses
                .iter()
                .filter_map(|u| {
                    let first = u.split("::").next().unwrap_or(u);
                    match first {
                        "crate" | "super" | "self" => None, // 内部模块，跳过
                        _ => Some(first.to_string()),
                    }
                })
                .collect()
        }
        "ts" => {
            let refs = crate::ts_tree::parse_ts(content);
            refs.imports.clone()
        }
        _ => extract_imports(content, lang),
    }
}

/// Java 五关系提取（tree-sitter）：import + extends + implements + 字段/局部变量类型 + 调用 receiver
fn extract_java_deps(content: &str) -> Vec<String> {
    let refs = crate::java_tree::parse_java(content);
    let mut import_map: HashMap<String, String> = HashMap::new();
    for imp in &refs.imports {
        if let Some(simple) = imp.rsplit('.').next() {
            import_map.insert(simple.to_string(), imp.clone());
        }
    }
    let mut out: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for imp in &refs.imports {
        if seen.insert(imp.clone()) {
            out.push(imp.clone());
        }
    }
    let mut push_ref = |r: &crate::java_tree::TypeRef,
                        seen: &mut HashSet<String>,
                        out: &mut Vec<String>| {
        if let Some(full) = &r.full {
            if seen.insert(full.clone()) {
                out.push(full.clone());
            }
        } else if let Some(full) = import_map.get(&r.simple) {
            if seen.insert(full.clone()) {
                out.push(full.clone());
            }
        }
        // 未 import 的 simple 引用跳过（保守，避免误报）
    };
    for r in refs
        .extends
        .iter()
        .chain(refs.implements.iter())
        .chain(refs.type_refs.iter())
        .chain(refs.calls.iter())
    {
        push_ref(r, &mut seen, &mut out);
    }
    out
}

// ---------- 非 Java 逐语言 resolver（回流自 spec-eval scan.rs，评估链路验证过） ----------

fn resolve_other_targets(
    content: &str,
    lang: &str,
    rel: &str,
    index: &HashMap<String, usize>,
    fqn_to_rel: &HashMap<String, String>,
) -> Vec<String> {
    let mut out = Vec::new();
    match lang {
        "ts" => {
            // tree-sitter 提取 import（替代正则），相对路径 resolver 复用
            let refs = crate::ts_tree::parse_ts(content);
            for imp in &refs.imports {
                if let Some(t) = resolve_ts_import(imp, rel, index, fqn_to_rel) {
                    out.push(t);
                }
            }
        }
        "rs" => {
            resolve_rust_imports(content, index, &mut out);
        }
        _ => {
            for imp in extract_imports(content, lang) {
                let t = match lang {
                    "py" => resolve_py_import(&imp, index),
                    "go" => resolve_go_import(&imp, index),
                    "cs" => resolve_cs_import(&imp, index),
                    _ => None,
                };
                if let Some(t) = t {
                    out.push(t);
                }
            }
        }
    }
    out
}

/// Rust use 首段（crate 名）→ 匹配对象（rel 路径含 crate 目录段，下划线→连字符映射）
fn resolve_rust_imports(content: &str, index: &HashMap<String, usize>, out: &mut Vec<String>) {
    let refs = crate::rust_tree::parse_rust(content);
    for u in &refs.uses {
        let first = u.split("::").next().unwrap_or(u);
        if matches!(first, "crate" | "super" | "self") {
            continue; // 内部模块（crate:: / super:: / self::），非外部 crate 依赖
        }
        let dir = first.replace('_', "-"); // spec_domain → spec-domain
        for id in index.keys() {
            // rel 路径任意段含 crate 目录（如 crates/spec-domain/src/lib.rs）
            if id.split('/').any(|seg| seg == dir || seg == first) {
                out.push(id.clone());
            }
        }
    }
}

/// TS/JS：相对导入 → 匹配对象（扩展名猜测 + index.ts 等）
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
