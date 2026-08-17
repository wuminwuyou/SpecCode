//! semantic CLI — 语义信号处理（M3 MVP：摄取 + 关键词检索）
//!
//! 用法:
//!   semantic index --dir <文档目录> [--out <semantic.yaml>]   # 摄取 markdown → ID+标题+描述索引
//!   semantic search --query <关键词> [--index <semantic.yaml>] # 关键词检索
//!
//! 语义信号来源（ADR/需求文档，用户上传 markdown）；embedding（向量）待开源模型接入。
//! 索引格式：{ id: S-001, title, description, file }，ID 锚点 + 关键词检索。

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SemanticEntry {
    id: String,
    title: String,
    description: String,
    file: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct SemanticIndex {
    entries: Vec<SemanticEntry>,
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("用法: semantic <index|search> ...（semantic index --dir <dir> / semantic search --query <kw>）");
        std::process::exit(1);
    }
    match args[1].as_str() {
        "index" => cmd_index(&args[2..]),
        "search" => cmd_search(&args[2..]),
        _ => {
            eprintln!("未知子命令: {}", args[1]);
            std::process::exit(1);
        }
    }
}

fn cmd_index(args: &[String]) {
    let mut dir: Option<String> = None;
    let mut out: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--dir" => {
                dir = args.get(i + 1).cloned();
                i += 2;
            }
            "--out" => {
                out = args.get(i + 1).cloned();
                i += 2;
            }
            _ => i += 1,
        }
    }
    let d = match dir {
        Some(x) => x,
        None => {
            eprintln!("用法: semantic index --dir <文档目录> [--out <semantic.yaml>]");
            std::process::exit(1);
        }
    };

    let mut index = SemanticIndex::default();
    let mut files: Vec<PathBuf> = Vec::new();
    collect_md(Path::new(&d), &mut files);
    files.sort();
    for (idx, f) in files.iter().enumerate() {
        if let Ok(content) = std::fs::read_to_string(f) {
            let title = content
                .lines()
                .find(|l| l.trim_start().starts_with("# "))
                .map(|l| l.trim().trim_start_matches("# ").to_string())
                .unwrap_or_else(|| f.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default());
            let description = content
                .lines()
                .map(|l| l.trim())
                .find(|l| !l.is_empty() && !l.starts_with('#'))
                .unwrap_or("")
                .to_string();
            index.entries.push(SemanticEntry {
                id: format!("S-{:03}", idx + 1),
                title,
                description,
                file: f.display().to_string(),
            });
        }
    }

    let out_path = out.map(PathBuf::from).unwrap_or_else(|| PathBuf::from("semantic.yaml"));
    let yaml = serde_yaml::to_string(&index).unwrap_or_default();
    if let Some(parent) = out_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    match std::fs::write(&out_path, yaml) {
        Ok(_) => println!("semantic.yaml 已生成 → {}（{} 条语义信号）", out_path.display(), index.entries.len()),
        Err(e) => {
            eprintln!("写入失败: {}", e);
            std::process::exit(1);
        }
    }
}

fn cmd_search(args: &[String]) {
    let mut query: Option<String> = None;
    let mut index: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--query" => {
                query = args.get(i + 1).cloned();
                i += 2;
            }
            "--index" => {
                index = args.get(i + 1).cloned();
                i += 2;
            }
            _ => i += 1,
        }
    }
    let q = match query {
        Some(x) => x.to_lowercase(),
        None => {
            eprintln!("用法: semantic search --query <关键词> [--index <semantic.yaml>]");
            std::process::exit(1);
        }
    };
    let index_path = index
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("semantic.yaml"));
    let yaml = match std::fs::read_to_string(&index_path) {
        Ok(y) => y,
        Err(e) => {
            eprintln!("读取索引失败: {}", e);
            std::process::exit(1);
        }
    };
    let idx: SemanticIndex = match serde_yaml::from_str(&yaml) {
        Ok(i) => i,
        Err(e) => {
            eprintln!("解析索引失败: {}", e);
            std::process::exit(1);
        }
    };

    // 关键词匹配：query 词在 title/description 中（大小写不敏感）
    let terms: Vec<&str> = q.split_whitespace().collect();
    let hits: Vec<&SemanticEntry> = idx
        .entries
        .iter()
        .filter(|e| {
            let hay = format!("{} {}", e.title, e.description).to_lowercase();
            terms.iter().any(|t| hay.contains(t))
        })
        .collect();

    println!("语义检索 '{}' → {} 条命中", q, hits.len());
    for e in hits {
        println!("  - {} | {} | {}", e.id, e.title, e.file);
        if !e.description.is_empty() {
            println!("      {}", e.description);
        }
    }
}

fn collect_md(dir: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                collect_md(&p, out);
            } else if p.extension().and_then(|e| e.to_str()) == Some("md") {
                out.push(p);
            }
        }
    }
}
