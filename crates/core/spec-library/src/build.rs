//! 建库编排：文档/文件夹直接投入 → 自动整理成规约库格式 + 建 library.db（§10 契约）。

use crate::classify::classify_all;
use crate::edges::{discover_edges, Edge};
use crate::index::{build_index, render_report, Stats};
use crate::model::Entry;
use crate::parse::parse_markdown;
use anyhow::Result;
use std::collections::HashSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// 章节 id（doc:X:sN）→ 文档 id
fn doc_of(id: &str) -> String {
    if let Some(i) = id.find(":s") {
        id[..i].to_string()
    } else {
        id.to_string()
    }
}

/// YAML 标量转义（确定性，规约库自用）：非安全字符 → 双引号转义。
fn yaml_scalar(s: &str) -> String {
    let need_quote = s.is_empty()
        || s.chars().any(|c| matches!(c, ':' | '#' | '\n' | '"' | '\'' | '{' | '}' | '[' | ']' | ',' | '\\' | '\t'))
        || s.starts_with(|c: char| c.is_ascii_digit() || c.is_whitespace() || c.is_control());
    if !need_quote {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// 自动计算输出 graph.yaml（文档层图，单一源）：nodes（文档）+ edges（文档级引用边，去重）。
/// 对应 spec-server /api/spec-library/graph 的 library.db 推导；建库即落盘，后续读取优先。
fn write_graph_yaml(out_dir: &Path, docs: &[Entry], edges: &[Edge]) {
    let mut out = String::from("nodes:\n");
    for d in docs {
        let dim = d.dimension.as_deref().unwrap_or("");
        let _ = writeln!(
            out,
            "- id: {}\n  name: {}\n  kind: document\n  dimension: {}\n  path: {}",
            yaml_scalar(&d.id),
            yaml_scalar(&d.name),
            yaml_scalar(dim),
            yaml_scalar(&d.path),
        );
    }
    out.push_str("edges:\n");
    let mut seen = HashSet::new();
    for e in edges {
        let (f, t) = (doc_of(&e.from), doc_of(&e.to));
        if f != t && seen.insert((f.clone(), t.clone())) {
            let _ = writeln!(
                out,
                "- from: {}\n  to: {}\n  type: {}\n  source: {}",
                yaml_scalar(&f),
                yaml_scalar(&t),
                yaml_scalar(&e.ty),
                yaml_scalar(&e.source),
            );
        }
    }
    let _ = std::fs::write(out_dir.join("graph.yaml"), out);
}

#[derive(Debug, Clone)]
pub struct BuildConfig {
    pub min_section_level: u8,
    pub chunk_tokens: usize,
}

impl Default for BuildConfig {
    fn default() -> Self {
        BuildConfig { min_section_level: 2, chunk_tokens: 512 }
    }
}

impl BuildConfig {
    /// 从 spec-config `build` 节构造（切分阈值配置化）。
    pub fn from_build_section(b: &spec_config::BuildSection) -> BuildConfig {
        BuildConfig {
            min_section_level: b.min_section_level,
            chunk_tokens: b.chunk_tokens,
        }
    }
}

/// 递归发现 .md（确定性：按路径排序）。目录不存在 → Err（防静默建空库）。
/// 跳过上次建库的产物目录（.speccode/、*_lib/、library.db 等），避免把归档副本当源文档二次建库（重复 id）。
pub fn discover_md(folder: &Path) -> Result<Vec<PathBuf>> {
    if !folder.is_dir() {
        return Err(anyhow::anyhow!(
            "输入文件夹不存在或不是目录: {}（相对当前工作目录解析）",
            folder.display()
        ));
    }
    let skip_dir = |name: &str| -> bool {
        name == ".speccode" || name == "target" || name.ends_with("_lib")
    };
    // 自定义递归：可中途剪枝（跳过 .speccode 等产物目录，避免归档副本二次建库）
    fn walk(dir: &Path, out: &mut Vec<PathBuf>, skip_dir: &dyn Fn(&str) -> bool) {
        if let Ok(rd) = std::fs::read_dir(dir) {
            for e in rd.flatten() {
                let p = e.path();
                let name = e.file_name().to_string_lossy().into_owned();
                if e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                    if !skip_dir(&name) {
                        walk(&p, out, skip_dir);
                    }
                } else if e.file_type().map(|t| t.is_file()).unwrap_or(false)
                    && p.extension().map(|x| x.eq_ignore_ascii_case("md")).unwrap_or(false)
                {
                    out.push(p);
                }
            }
        }
    }
    let mut files: Vec<PathBuf> = Vec::new();
    walk(folder, &mut files, &skip_dir);
    files.sort();
    Ok(files)
}

/// 物理归档：.md → 规约库/specs/<维度>/（规范性；逻辑维度以索引为准）。
pub fn organize_files(docs: &[Entry], out_dir: &Path) {
    for d in docs {
        let dim = d.dimension.as_deref().unwrap_or("other");
        let sub = out_dir.join("specs").join(dim);
        std::fs::create_dir_all(&sub).ok();
        let src = Path::new(&d.path);
        if src.exists() {
            let fname = src.file_name().unwrap_or_default();
            let _ = std::fs::copy(src, sub.join(fname));
        }
    }
}

/// 完整建库：folder → 规约库/（specs/ + library.db + report.md）。返回 (build_hash, stats)。
pub fn run_build(folder: &Path, cfg: &BuildConfig, out_dir: &Path) -> Result<(String, Stats)> {
    let mut docs: Vec<Entry> = Vec::new();
    let mut sections: Vec<Entry> = Vec::new();
    let md_files = discover_md(folder)?;
    if md_files.is_empty() {
        return Err(anyhow::anyhow!(
            "未在 {} 下发现任何 .md 文件（检查路径/目录层级）",
            folder.display()
        ));
    }
    for p in md_files {
        let (doc, secs) = parse_markdown(&p, cfg.min_section_level, cfg.chunk_tokens);
        docs.push(doc);
        sections.extend(secs);
    }

    classify_all(&mut docs, &mut sections);

    let (edges, unresolved): (Vec<Edge>, _) = discover_edges(&docs, &sections);
    if !unresolved.is_empty() {
        eprintln!(
            "[edges] {} 条章节级引用未解析（降级文档级边，lint 建议）",
            unresolved.len()
        );
        for r in unresolved.iter().take(5) {
            eprintln!(
                "  [unresolved] {} → #{}",
                r.doc,
                r.anchor.clone().or_else(|| r.number.clone()).or_else(|| r.hint.clone()).unwrap_or_default()
            );
        }
    }

    // 规约库目录（外部独立库用文件夹名；项目内库用 .speccode/，由调用方决定）
    std::fs::create_dir_all(out_dir)?;
    let db_path = out_dir.join("library.db");
    let (build_hash, stats) = build_index(db_path.to_str().unwrap(), &docs, &sections, &edges)?;

    let report = render_report(&stats, &docs, &sections, &edges)?;
    std::fs::write(out_dir.join("report.md"), report)?;

    // 自动计算输出 graph.yaml（文档层图，单一源——前端渲染读这个）
    write_graph_yaml(out_dir, &docs, &edges);

    // 物理归档（规范性）
    organize_files(&docs, out_dir);

    Ok((build_hash, stats))
}

/// 维度分布摘要（供 CLI 打印）。
pub fn dimension_summary(stats: &Stats) -> String {
    let mut parts: Vec<String> = stats
        .docs_by_dimension
        .iter()
        .map(|(d, c)| format!("{}={}", d, c))
        .collect();
    parts.sort();
    parts.join(" · ")
}

pub fn edge_summary(stats: &Stats) -> String {
    let mut parts: Vec<String> = stats
        .edges_by_type
        .iter()
        .map(|(t, c)| format!("{}: {}", t, c))
        .collect();
    parts.sort();
    parts.join(" · ")
}
