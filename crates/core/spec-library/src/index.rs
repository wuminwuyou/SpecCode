//! SQLite 索引 + FTS5 + build_hash（对应建库方案 §2 阶段⑥ / §10 输出契约）。
//! 规范库本体 = git 仓库文件（真源）；library.db 是派生索引（git 跟踪，可确定性重建）。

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
  strength TEXT, priority TEXT,
  parent TEXT, prev TEXT, next TEXT,
  parent_shell TEXT, prev_shell TEXT, next_shell TEXT,   -- 邻近壳（§2.1）
  anchor TEXT, keywords TEXT, summary TEXT,
  overview TEXT,                 -- L1 概述（JSON brief/key_points/when_to_use，微模型产物，P0）
  body TEXT, tokens INTEGER,     -- 核 + 正文 token 计数（§2.3，预算计算用）
  confidence REAL, classified_by TEXT DEFAULT 'deterministic',
  level INTEGER
);
CREATE VIEW thin_index AS        -- 薄索引 = 壳列子集（图书馆目录/登记表；阶段1 + 拦路径只吃这个）
  SELECT id, kind, dimension, name, path, strength, priority,
         parent, prev, next, parent_shell, prev_shell, next_shell,
         anchor, keywords, summary FROM nodes;
CREATE VIEW card AS              -- 卡片 = 壳 + 概述（阶段 3 决策面）
  SELECT ti.*, overview FROM thin_index ti JOIN nodes n USING(id);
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
CREATE TABLE core_vocab(           -- 核心词表（编目专用，P1）
  concept TEXT PRIMARY KEY,        -- 独立概念
  members TEXT,                    -- 词形变体（JSON 数组，存储/储存）
  df INTEGER                       -- 节级 df（筛选依据）
);
CREATE TABLE extension(            -- 拓展表（查询桥，P1）
  concept TEXT PRIMARY KEY,        -- 核心/查询概念
  syn TEXT,                        -- 真近义词（JSON 数组，双向）
  lower TEXT                       -- 下位子概念（JSON 数组，单向上→下）
);
CREATE VIRTUAL TABLE nodes_fts USING fts5(name, keywords, summary, overview, body);
CREATE VIRTUAL TABLE nodes_fts_vocab USING fts5vocab(nodes_fts, 'row');
CREATE TABLE node_ngrams(          -- 字符倒排索引（P4，§4.2 计算量优化：O(log N) 替代全库遍历）
  ngram TEXT NOT NULL,
  node_id TEXT NOT NULL,
  PRIMARY KEY(ngram, node_id)
);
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
    let mut conn = Connection::open(db_path)?;
    conn.execute_batch(SCHEMA)?;
    // 单事务包裹全部写入（node_ngrams 倒排量大，逐条自动提交会极慢）；
    // 预编译语句复用（逐条 prepare 也极慢）。tx/ng_st 生命周期限于 block，释放后 conn 供 gather_stats。
    let mut entries: Vec<&Entry> = docs.iter().chain(sections.iter()).collect();
    entries.sort_by(|a, b| a.id.cmp(&b.id));
    {
        let tx = conn.transaction()?;
        let mut ng_st = tx.prepare(
            "INSERT OR IGNORE INTO node_ngrams(ngram, node_id) VALUES(?1,?2)",
        )?;

        for e in &entries {
            let name = preprocess_for_fts(&e.name, true);
        let keywords = preprocess_for_fts(&e.keywords, true);
        let summary = preprocess_for_fts(&e.summary, true);
        let overview = preprocess_for_fts(e.overview.as_deref().unwrap_or(""), true);
        let body = preprocess_for_fts(&e.body, true);
        let tokens = crate::text::token_count(&e.body);
        tx.execute(
            "INSERT INTO nodes(id,kind,dimension,name,path,strength,priority,
             parent,prev,next,parent_shell,prev_shell,next_shell,anchor,keywords,summary,
             overview,body,tokens,confidence,classified_by,level)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22)",
            rusqlite::params![
                e.id, e.kind, e.dimension, e.name, e.path,
                e.strength, e.priority,
                e.parent, e.prev, e.next, e.parent_shell, e.prev_shell, e.next_shell,
                e.anchor, e.keywords, e.summary, e.overview, e.body, tokens,
                e.confidence, e.classified_by, e.level,
            ],
        )?;
        tx.execute(
            "INSERT INTO nodes_fts(rowid,name,keywords,summary,overview,body) VALUES(?1,?2,?3,?4,?5,?6)",
            rusqlite::params![
                tx.last_insert_rowid(), name, keywords, summary, overview, body
            ],
        )?;
        // 字符倒排索引（P4）：节点文本 n-gram → node_id（查询加速，保等价）
        let node_text = format!("{} {} {}", e.name, e.overview.as_deref().unwrap_or(""), e.body);
        for ng in crate::text::ngrams_of(&node_text) {
            ng_st.execute(rusqlite::params![ng, e.id])?;
        }
    }

        for e in edges {
            tx.execute(
                "INSERT OR IGNORE INTO edges(from_id,to_id,type,source,granularity,hint)
                 VALUES(?1,?2,?3,?4,?5,?6)",
                rusqlite::params![e.from, e.to, e.ty, e.source, e.granularity, e.hint],
            )?;
        }

        drop(ng_st); // 释放对 tx 的借用，允许 commit move
        tx.commit()?;
    } // tx drop，释放 conn
    let build_hash = compute_build_hash(&entries, edges);
    let stats = gather_stats(&conn, docs, sections, edges);
    Ok((build_hash, stats))
}

/// build_hash：sha256(排序序列化(nodes, edges, aliases))[:16]（§3.5：nodes+edges+aliases）。
/// 确定性方案两次建库必须一致。aliases 当前 Rust 建库不产（契约占位空集），保留在 hash 中。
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
    let alias_rows: Vec<String> = Vec::new(); // 占位：Rust 当前无别名产物，保持契约包含 aliases
    let blob = format!("{:?}{:?}{:?}", node_rows, edge_rows, alias_rows);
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
        "# 规范库建库报告".to_string(),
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
