//! 规约库 CLI：
//!   spec-library build <folder> [--out DIR] [--min-section-level N] [--chunk-tokens N]  建库
//!   spec-library query <library.db> "<query>" [--top-k N] [--no-thesaurus] [--no-graph]  检索
//! 对应建库方案 §10（建库）与 §2.7/§11（检索）。

use spec_library::build::{dimension_summary, edge_summary, run_build, BuildConfig};
use spec_library::config::QueryConfig;
use spec_library::retrieve::retrieve;
use std::path::Path;

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!(
            "用法:\n  spec-library build <folder> [--out DIR] [--min-section-level N] [--chunk-tokens N]\n  spec-library query <library.db> \"<query>\" [--top-k N] [--no-thesaurus] [--no-graph]"
        );
        std::process::exit(1);
    }
    match args[1].as_str() {
        "build" => run_build_cmd(&args[2..]),
        "query" => run_query_cmd(&args[2..]),
        other => {
            eprintln!("未知命令 `{}`。", other);
            std::process::exit(1);
        }
    }
}

fn run_query_cmd(args: &[String]) -> anyhow::Result<()> {
    let mut db: Option<String> = None;
    let mut query: Option<String> = None;
    let mut top_k = 10usize;
    let mut cfg = QueryConfig::default();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--top-k" => {
                i += 1;
                top_k = args.get(i).and_then(|s| s.parse().ok()).unwrap_or(10);
            }
            "--no-thesaurus" => cfg.thesaurus = false,
            "--no-graph" => {
                cfg.graph_diffusion = false;
                cfg.multi_signal = false;
            }
            s if db.is_none() => db = Some(s.to_string()),
            s if query.is_none() => query = Some(s.to_string()),
            _ => {}
        }
        i += 1;
    }
    cfg.max_top_k = top_k;
    let db = db.ok_or_else(|| anyhow::anyhow!("缺少 library.db 路径"))?;
    let query = query.ok_or_else(|| anyhow::anyhow!("缺少查询文本"))?;

    let conn = rusqlite::Connection::open(&db)
        .map_err(|e| anyhow::anyhow!("无法打开规约库 {}: {}", db, e))?;
    let (hits, missing, clarify) = retrieve(&conn, &query, &cfg)?;

    println!("== query: {} ==", query);
    println!("  missing_terms: {}", if missing.is_empty() { "（无）".into() } else { missing.join("、") });
    if hits.is_empty() {
        println!("  无命中");
    } else {
        println!("  | rank | id | 维度 | 来源 | 名称 |");
        println!("  |---|---|---|---|---|");
        for (i, h) in hits.iter().enumerate() {
            println!(
                "  | {} | {} | {} | {} | {} |",
                i + 1,
                h.id,
                h.dimension.as_deref().unwrap_or("∅"),
                h.source,
                h.name
            );
        }
    }
    if let Some(c) = clarify {
        println!();
        println!("  🔎 澄清（不假定库无此信息）");
        if !c.missing_terms.is_empty() {
            println!("    缺失词（词法鸿沟→喂术语库）: {}", c.missing_terms.join("、"));
        }
        if !c.close_terms.is_empty() {
            println!("    相近的库内词（考虑换词）: {}", c.close_terms.join("、"));
        }
        if !c.candidates.is_empty() {
            println!("    部分匹配条目（请指认意图）:");
            for (id, name, dim) in &c.candidates {
                println!("      {} · {} · {}", id, dim.as_deref().unwrap_or("∅"), name);
            }
        }
    }
    Ok(())
}

fn run_build_cmd(args: &[String]) -> anyhow::Result<()> {
    let mut folder: Option<String> = None;
    let mut out: Option<String> = None;
    let mut min_level = 2u8;
    let mut chunk_tokens = 512usize;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--out" => {
                i += 1;
                out = args.get(i).cloned();
            }
            "--min-section-level" => {
                i += 1;
                min_level = args.get(i).and_then(|s| s.parse().ok()).unwrap_or(2);
            }
            "--chunk-tokens" => {
                i += 1;
                chunk_tokens = args.get(i).and_then(|s| s.parse().ok()).unwrap_or(512);
            }
            s if folder.is_none() => folder = Some(s.to_string()),
            _ => {}
        }
        i += 1;
    }
    let folder = folder.ok_or_else(|| anyhow::anyhow!("缺少输入文件夹"))?;
    let out_dir = out.unwrap_or_else(|| format!("{}_lib", folder.trim_end_matches(['/', '\\'])));

    let cfg = BuildConfig { min_section_level: min_level, chunk_tokens };
    let (hash, stats) = run_build(Path::new(&folder), &cfg, Path::new(&out_dir))?;

    println!("== 规约库建库完成 ==");
    println!("  文档 {} · 章节 {} · 节点 {} · 边 {}", stats.docs, stats.sections, stats.nodes, stats.edges);
    println!("  build_hash: {}", hash);
    println!("  维度分布: {}", dimension_summary(&stats));
    println!("  边类型: {}", edge_summary(&stats));
    println!("  输出: {}/library.db", out_dir);
    println!("  报告: {}/report.md", out_dir);
    println!("  归档: {}/specs/<维度>/（规范性）", out_dir);
    Ok(())
}
