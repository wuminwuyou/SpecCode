//! SQLite 索引 + FTS5 + build_hash（对应建库方案 §2 阶段⑥ / §10 输出契约）。
//! 规约库本体 = git 仓库文件（真源）；library.db 是派生索引（git 跟踪，可确定性重建）。

use crate::edges::Edge;
use crate::model::Entry;
use crate::text::preprocess_for_fts;
use anyhow::Result;
use rusqlite::Connection;
use sha2::{Digest, Sha256};
use std::collections::HashMap;

pub const SCHEMA: &str = "
CREATE TABLE nodes(
  id TEXT PRIMARY KEY,
  kind TEXT, dimension TEXT, name TEXT, path TEXT,
  strength TEXT, priority TEXT, summary TEXT, keywords TEXT,
  body TEXT,                     -- raw body（查询层 multi_signal 打分用，§2.7.2）
  parent TEXT, confidence REAL,
  classified_by TEXT DEFAULT 'deterministic',
  level INTEGER, prev TEXT, next TEXT, anchor TEXT
);
CREATE TABLE edges(
  from_id TEXT NOT NULL,
  to_id   TEXT NOT NULL,
  type    TEXT NOT NULL,
  source  TEXT NOT NULL,
  granularity TEXT DEFAULT 'doc',
  hint    TEXT DEFAULT NULL,
  UNIQUE(from_id, to_id, type, granularity)
);
CREATE TABLE aliases(
  entry_id TEXT NOT NULL, alias_of TEXT NOT NULL, confidence REAL, reason TEXT,
  PRIMARY KEY(entry_id, alias_of)
);
CREATE VIRTUAL TABLE nodes_fts USING fts5(name, keywords, summary, body);
CREATE VIRTUAL TABLE nodes_fts_vocab USING fts5vocab(nodes_fts, 'row');
";

#[derive(Debug, Clone)]
pub struct Stats {
    pub docs: usize,
    pub sections: usize,
    pub nodes: usize,
    pub edges: usize,
    pub edges_by_type: HashMap<String, usize>,
    pub docs_by_dimension: HashMap<String, usize>,
    pub size_bytes: u64,
}

pub fn build_index(
    db_path: &str,
    docs: &[Entry],
    sections: &[Entry],
    edges: &[Edge],
) -> Result<(String, Stats)> {
    if std::path::Path::new(db_path).exists() {
        std::fs::remove_file(db_path).ok();
    }
    let conn = Connection::open(db_path)?;
    conn.execute_batch(SCHEMA)?;

    let mut entries: Vec<&Entry> = docs.iter().chain(sections.iter()).collect();
    entries.sort_by(|a, b| a.id.cmp(&b.id));

    for e in &entries {
        let name = preprocess_for_fts(&e.name, true);
        let keywords = preprocess_for_fts(&e.keywords, true);
        let summary = preprocess_for_fts(&e.summary, true);
        let body = preprocess_for_fts(&e.body, true);
        conn.execute(
            "INSERT INTO nodes(id,kind,dimension,name,path,strength,priority,summary,keywords,body,
             parent,confidence,classified_by,level,prev,next,anchor)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17)",
            rusqlite::params![
                e.id, e.kind, e.dimension, e.name, e.path,
                e.strength, e.priority, e.summary, e.keywords, e.body,
                e.parent, e.confidence, e.classified_by, e.level, e.prev, e.next, e.anchor,
            ],
        )?;
        conn.execute(
            "INSERT INTO nodes_fts(rowid,name,keywords,summary,body) VALUES(?1,?2,?3,?4,?5)",
            rusqlite::params![
                conn.last_insert_rowid(), name, keywords, summary, body
            ],
        )?;
    }

    for e in edges {
        conn.execute(
            "INSERT OR IGNORE INTO edges(from_id,to_id,type,source,granularity,hint)
             VALUES(?1,?2,?3,?4,?5,?6)",
            rusqlite::params![e.from, e.to, e.ty, e.source, e.granularity, e.hint],
        )?;
    }

    let build_hash = compute_build_hash(&entries, edges);
    let stats = gather_stats(&conn, docs, sections, edges);
    Ok((build_hash, stats))
}

/// build_hash：sha256(排序序列化(nodes, edges))[:16] —— 确定性方案两次建库必须一致。
pub fn compute_build_hash(entries: &[&Entry], edges: &[Edge]) -> String {
    let mut node_rows: Vec<String> = entries
        .iter()
        .map(|e| format!("{}|{}|{}|{}|{}", e.id, e.kind, e.dimension.as_deref().unwrap_or(""), e.name, e.parent.as_deref().unwrap_or("")))
        .collect();
    node_rows.sort();
    let mut edge_rows: Vec<String> = edges
        .iter()
        .map(|e| format!("{}|{}|{}|{}|{}|{}", e.from, e.to, e.ty, e.source, e.granularity, e.hint.as_deref().unwrap_or("")))
        .collect();
    edge_rows.sort();
    let blob = format!("{:?}{:?}", node_rows, edge_rows);
    let mut hasher = Sha256::new();
    hasher.update(blob.as_bytes());
    let digest = hasher.finalize();
    hex::encode(&digest[..8])
}

fn gather_stats(conn: &Connection, docs: &[Entry], sections: &[Entry], edges: &[Edge]) -> Stats {
    let mut edges_by_type: HashMap<String, usize> = HashMap::new();
    let mut docs_by_dimension: HashMap<String, usize> = HashMap::new();
    for e in edges {
        *edges_by_type.entry(e.ty.clone()).or_default() += 1;
    }
    for d in docs {
        if let Some(dim) = &d.dimension {
            *docs_by_dimension.entry(dim.clone()).or_default() += 1;
        } else {
            *docs_by_dimension.entry("∅".into()).or_default() += 1;
        }
    }
    let _ = conn;
    Stats {
        docs: docs.len(),
        sections: sections.len(),
        nodes: docs.len() + sections.len(),
        edges: edges.len(),
        edges_by_type,
        docs_by_dimension,
        size_bytes: 0,
    }
}

/// 报告：维度分布 / 边分布 / 文档清单（report.md，对应建库方案 §10.4）。
pub fn render_report(stats: &Stats, docs: &[Entry], sections: &[Entry], _edges: &[Edge]) -> Result<String> {
    let mut sec_count: HashMap<String, usize> = HashMap::new();
    for s in sections {
        if let Some(p) = &s.parent {
            *sec_count.entry(p.clone()).or_default() += 1;
        }
    }
    let mut l = vec![
        "# 规约库建库报告".to_string(),
        String::new(),
        format!("- 文档 {} · 章节 {} · 节点 {} · 边 {}", stats.docs, stats.sections, stats.nodes, stats.edges),
        String::new(),
        "## 1. 维度分布（文档级）".into(),
        String::new(),
        "| 维度 | 文档数 |".into(),
        "|---|---|".into(),
    ];
    let mut dims: Vec<(&String, &usize)> = stats.docs_by_dimension.iter().collect();
    dims.sort();
    for (d, c) in dims {
        l.push(format!("| {} | {} |", d, c));
    }
    l.push(String::new());
    l.push("## 2. 边分布".into());
    l.push(String::new());
    l.push("| 类型 | 数量 |".into());
    l.push("|---|---|".into());
    let mut et: Vec<(&String, &usize)> = stats.edges_by_type.iter().collect();
    et.sort();
    for (t, c) in et {
        l.push(format!("| {} | {} |", t, c));
    }
    l.push(String::new());
    l.push("## 3. 文档清单".into());
    l.push(String::new());
    l.push("| id | 维度 | 章节 | 名 |".into());
    l.push("|---|---|---|---|".into());
    let mut sorted_docs: Vec<&Entry> = docs.iter().collect();
    sorted_docs.sort_by(|a, b| a.id.cmp(&b.id));
    for d in sorted_docs {
        let n = sec_count.get(&d.id).copied().unwrap_or(0);
        l.push(format!("| {} | {} | {} | {} |", d.id, d.dimension.as_deref().unwrap_or("∅"), n, d.name));
    }
    Ok(l.join("\n"))
}
