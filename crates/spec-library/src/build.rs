//! 建库编排：文档/文件夹直接投入 → 自动整理成规约库格式 + 建 library.db（§10 契约）。

use crate::classify::classify_all;
use crate::edges::{discover_edges, Edge};
use crate::index::{build_index, render_report, Stats};
use crate::model::Entry;
use crate::parse::parse_markdown;
use anyhow::Result;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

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

/// 递归发现 .md（确定性：按路径排序）。目录不存在 → Err（防静默建空库）。
pub fn discover_md(folder: &Path) -> Result<Vec<PathBuf>> {
    if !folder.is_dir() {
        return Err(anyhow::anyhow!(
            "输入文件夹不存在或不是目录: {}（相对当前工作目录解析）",
            folder.display()
        ));
    }
    let mut files: Vec<PathBuf> = Vec::new();
    for entry in WalkDir::new(folder).follow_links(false) {
        if let Ok(e) = entry {
            if e.file_type().is_file() {
                let p = e.path();
                if p.extension().map(|x| x.eq_ignore_ascii_case("md")).unwrap_or(false) {
                    files.push(p.to_path_buf());
                }
            }
        }
    }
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
