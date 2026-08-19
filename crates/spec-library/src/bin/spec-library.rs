//! 规约库 CLI（P1 骨架）——`spec-library <command>`
//! 命令：init / index rebuild / list / graph / refs
//! 后续收编为 `speccode spec ...` 子命令（转发）。

use std::path::PathBuf;

use anyhow::Result;
use spec_library::SpecIndex;

const USAGE: &str = r#"SpecCode 规约库 CLI
用法:
  spec-library init <root>                    初始化规约库骨架（幂等）
  spec-library index rebuild <root>           重建 SQLite 索引
  spec-library list <root> [--dimension D]    列节点（壳）
  spec-library graph <root>                   文档层图数据
  spec-library refs <root> <id>               影响面（反向边）

规约库结构:
  <root>/specs/<dimension>/*.md|.yaml
  <root>/relations/graph.yaml
  <root>/index/snapshot.db  (gitignore)"#;

fn db_path(root: &PathBuf) -> PathBuf {
    root.join("index/snapshot.db")
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        println!("{USAGE}");
        std::process::exit(1);
    }
    if let Err(e) = run(&args) {
        eprintln!("错误: {:#}", e);
        std::process::exit(1);
    }
}

fn run(args: &[String]) -> Result<()> {
    let cmd = &args[1];
    match cmd.as_str() {
        "init" => {
            let root = PathBuf::from(args.get(2).map(String::as_str).unwrap_or("."));
            init(&root)?;
        }
        "index" => {
            if args.get(2).map(String::as_str) == Some("rebuild") {
                let root = PathBuf::from(args.get(3).map(String::as_str).unwrap_or("."));
                let mut idx = SpecIndex::open(&root, &db_path(&root))?;
                let stats = idx.rebuild()?;
                let edges = idx.load_graph()?;
                let derived = idx.derive_edges()?;
                println!(
                    "索引重建完成: {} 节点 ({} 文档) / {} 边 (graph.yaml) + {} 自动推导 / {} 错误",
                    stats.nodes, stats.documents, edges, derived, stats.errors
                );
            } else {
                println!("用法: spec-library index rebuild <root>");
            }
        }
        "list" => {
            let root = PathBuf::from(args.get(2).map(String::as_str).unwrap_or("."));
            let dimension = arg_value(args, "--dimension");
            let idx = SpecIndex::open(&root, &db_path(&root))?;
            let nodes = idx.query_nodes(dimension.as_deref(), None, None)?;
            for n in &nodes {
                println!(
                    "{} [{}:{}] {}  ({} 条){}",
                    n.id,
                    n.dimension,
                    n.kind,
                    n.name,
                    n.summary.as_deref().unwrap_or("").chars().take(30).collect::<String>(),
                    n.parent.as_deref().map(|_| "").unwrap_or("")
                );
            }
            println!("共 {} 节点", nodes.len());
        }
        "graph" => {
            let root = PathBuf::from(args.get(2).map(String::as_str).unwrap_or("."));
            let idx = SpecIndex::open(&root, &db_path(&root))?;
            let (docs, edges) = idx.graph()?;
            for d in &docs {
                println!("文档节点: {} [{}] {}", d.id, d.dimension, d.name);
            }
            for e in &edges {
                println!("边: {} -{}-> {}", e.from, e.r#type, e.to);
            }
        }
        "refs" => {
            let root = PathBuf::from(args.get(2).map(String::as_str).unwrap_or("."));
            let id = args.get(3).map(String::as_str).unwrap_or("");
            let idx = SpecIndex::open(&root, &db_path(&root))?;
            for e in idx.refs(id)? {
                println!("{} -{}-> {}", e.from, e.r#type, e.to);
            }
        }
        _ => println!("{USAGE}"),
    }
    Ok(())
}

fn arg_value(args: &[String], flag: &str) -> Option<String> {
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == flag {
            return it.next().cloned();
        }
    }
    None
}

/// 初始化规约库骨架（幂等，不覆盖已有文件）
fn init(root: &std::path::Path) -> Result<()> {
    for dim in [
        "architecture",
        "operations",
        "product",
        "quality",
        "engineering",
        "nonfunctional",
    ] {
        std::fs::create_dir_all(root.join("specs").join(dim))?;
    }
    std::fs::create_dir_all(root.join("relations"))?;
    std::fs::create_dir_all(root.join("index"))?;
    let graph = root.join("relations/graph.yaml");
    if !graph.exists() {
        std::fs::write(&graph, "# 规约关系边（自动推导 + 人工修正，git 权限控制）\nedges:\n")?;
    }
    println!("规约库初始化完成: {}", root.display());
    Ok(())
}
