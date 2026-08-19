//! SQLite 薄索引（rusqlite + FTS5）——《规约库设计》§5.3
//! 索引可重建：`rebuild` 是纯函数（文件系统 → snapshot.db），git 是唯一真源。

use std::path::Path;

use anyhow::{Context, Result};
use rusqlite::{params, Connection};

use crate::model::{IndexStats, SpecEdge, SpecNode};
use crate::parser;

/// 规约库根目录下的子目录
const DIMENSIONS: &[&str] = &[
    "architecture",
    "operations",
    "product",
    "quality",
    "engineering",
    "nonfunctional",
];

pub struct SpecIndex {
    conn: Connection,
    root: std::path::PathBuf,
}

impl SpecIndex {
    /// 打开（不存在则建表）
    pub fn open(root: &Path, db_path: &Path) -> Result<Self> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent).ok();
        }
        let conn = Connection::open(db_path)?;
        conn.execute_batch(
            r#"
            PRAGMA journal_mode = WAL;
            CREATE TABLE IF NOT EXISTS nodes (
              id        TEXT PRIMARY KEY,
              kind      TEXT NOT NULL,
              dimension TEXT NOT NULL,
              spec_type TEXT,
              name      TEXT NOT NULL,
              path      TEXT NOT NULL,
              status    TEXT,
              strength  TEXT,
              priority  TEXT,
              parent    TEXT,
              summary   TEXT
            );
            CREATE TABLE IF NOT EXISTS edges (
              id      INTEGER PRIMARY KEY AUTOINCREMENT,
              from_id TEXT NOT NULL,
              to_id   TEXT NOT NULL,
              type    TEXT NOT NULL,
              source  TEXT,
              UNIQUE(from_id, to_id, type)
            );
            CREATE TABLE IF NOT EXISTS versions (
              doc_id    TEXT NOT NULL,
              version   TEXT NOT NULL,
              snapshot  TEXT NOT NULL,
              updated_at TEXT NOT NULL,
              PRIMARY KEY(doc_id, version)
            );
            CREATE TABLE IF NOT EXISTS deltas (
              id           INTEGER PRIMARY KEY AUTOINCREMENT,
              node_id      TEXT NOT NULL,
              op           TEXT NOT NULL,
              at           TEXT NOT NULL,
              reason       TEXT,
              content_hash TEXT
            );
            CREATE TABLE IF NOT EXISTS aliases (
              entry_id   TEXT NOT NULL,
              alias_of   TEXT NOT NULL,
              confidence REAL,
              reason     TEXT,
              PRIMARY KEY(entry_id, alias_of)
            );
            CREATE TABLE IF NOT EXISTS conflicts (
              id        INTEGER PRIMARY KEY AUTOINCREMENT,
              entry_a   TEXT NOT NULL,
              entry_b   TEXT NOT NULL,
              status    TEXT DEFAULT 'pending',
              signal    TEXT,
              rationale TEXT
            );
            CREATE VIRTUAL TABLE IF NOT EXISTS nodes_fts USING fts5(id, name, summary);
            "#,
        )?;
        Ok(Self { conn, root: root.to_path_buf() })
    }

    /// 重建索引（纯函数：文件系统 → snapshot.db）
    pub fn rebuild(&mut self) -> Result<IndexStats> {
        self.conn.execute_batch("DELETE FROM nodes; DELETE FROM edges; DELETE FROM nodes_fts;")?;
        let mut stats = IndexStats::default();

        let specs_dir = self.root.join("specs");
        for dim in DIMENSIONS {
            let dim_dir = specs_dir.join(dim);
            if !dim_dir.is_dir() {
                continue;
            }
            let entries = match std::fs::read_dir(&dim_dir) {
                Ok(e) => e,
                Err(_) => continue,
            };
            for entry in entries.flatten() {
                let p = entry.path();
                if !p.is_file() {
                    continue;
                }
                let rel = p
                    .strip_prefix(&self.root)
                    .unwrap_or(&p)
                    .display()
                    .to_string();
                let content = match std::fs::read_to_string(&p) {
                    Ok(c) => c,
                    Err(_) => {
                        stats.errors += 1;
                        continue;
                    }
                };
                match parser::parse_file(dim, &rel, &content) {
                    Ok((doc, children)) => {
                        self.insert_node(&doc)?;
                        stats.nodes += 1;
                        stats.documents += 1;
                        for child in children {
                            self.insert_node(&child)?;
                            stats.nodes += 1;
                        }
                    }
                    Err(_) => stats.errors += 1,
                }
            }
        }
        Ok(stats)
    }

    fn insert_node(&self, n: &SpecNode) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO nodes (id, kind, dimension, spec_type, name, path, status, strength, priority, parent, summary)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                n.id,
                n.kind,
                n.dimension,
                n.spec_type,
                n.name,
                n.path,
                n.status,
                n.strength,
                n.priority,
                n.parent,
                n.summary
            ],
        )?;
        // FTS5 索引（独立表，直接按 id 维护）
        self.conn.execute(
            "INSERT INTO nodes_fts (id, name, summary) VALUES (?1, ?2, ?3)",
            params![n.id, n.name, n.summary],
        )?;
        Ok(())
    }

    /// 查询节点（维度/类型过滤 + 名称/摘要 FTS 词法）
    pub fn query_nodes(
        &self,
        dimension: Option<&str>,
        kind: Option<&str>,
        q: Option<&str>,
    ) -> Result<Vec<SpecNode>> {
        let mut sql = String::from(
            "SELECT id, kind, dimension, spec_type, name, path, status, strength, priority, parent, summary FROM nodes",
        );
        let mut conds: Vec<String> = Vec::new();
        let mut args: Vec<Box<dyn rusqlite::types::ToSql>> = Vec::new();
        if let Some(d) = dimension {
            conds.push("dimension = ?".into());
            args.push(Box::new(d.to_string()));
        }
        if let Some(k) = kind {
            conds.push("kind = ?".into());
            args.push(Box::new(k.to_string()));
        }
        if let Some(q) = q {
            if !q.is_empty() {
                sql = format!(
                    "SELECT n.id, n.kind, n.dimension, n.name, n.path, n.status, n.strength, n.priority, n.parent, n.summary \
                     FROM nodes_fts f JOIN nodes n ON n.id = f.id WHERE nodes_fts MATCH ?"
                );
                conds.clear();
                args.clear();
                args.push(Box::new(q.to_string()));
            }
        }
        if !conds.is_empty() {
            sql.push_str(" WHERE ");
            sql.push_str(&conds.join(" AND "));
        }
        sql.push_str(" LIMIT 200");

        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(args.iter().map(|a| a as &dyn rusqlite::types::ToSql)), |r| {
            Ok(SpecNode {
                id: r.get(0)?,
                kind: r.get(1)?,
                dimension: r.get(2)?,
                spec_type: r.get(3)?,
                name: r.get(4)?,
                path: r.get(5)?,
                status: r.get(6)?,
                strength: r.get(7)?,
                priority: r.get(8)?,
                parent: r.get(9)?,
                summary: r.get(10)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    /// 文档层节点（两级图：只返回 document 节点 + 各自的子条目数）
    pub fn query_documents(&self) -> Result<Vec<(SpecNode, usize)>> {
        let mut stmt = self.conn.prepare(
            "SELECT n.id, n.kind, n.dimension, n.spec_type, n.name, n.path, n.status, n.strength, n.priority, n.parent, n.summary,
                    (SELECT COUNT(*) FROM nodes c WHERE c.parent = n.id) AS child_count
             FROM nodes n WHERE n.kind = 'document'",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                SpecNode {
                    id: r.get(0)?,
                    kind: r.get(1)?,
                    dimension: r.get(2)?,
                    spec_type: r.get(3)?,
                    name: r.get(4)?,
                    path: r.get(5)?,
                    status: r.get(6)?,
                    strength: r.get(7)?,
                    priority: r.get(8)?,
                    parent: r.get(9)?,
                    summary: r.get(10)?,
                },
                r.get::<_, usize>(11)?,
            ))
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    /// 自动推导引用边：文档 A 引用文档 B ⟺ A 的正文包含 B 的名称（显式引用检测，确定性）
    /// 在 rebuild + load_graph 之后调用，避免覆盖人工 graph.yaml 边
    pub fn derive_edges(&self) -> Result<usize> {
        let docs = self.query_documents()?;
        // 预读每个文档正文（避免 O(n²) 文件读）
        let mut contents: Vec<(String, String)> = Vec::new(); // (id, content)
        for (n, _) in &docs {
            let full = self.root.join(&n.path);
            let content = std::fs::read_to_string(&full).unwrap_or_default();
            contents.push((n.id.clone(), content));
        }
        let mut count = 0;
        for (a_id, a_content) in &contents {
            for (n_b, _) in &docs {
                if a_id == &n_b.id {
                    continue;
                }
                // B 名称足够长（≥4 字符）才当引用键，防误报
                if n_b.name.chars().count() < 4 {
                    continue;
                }
                if a_content.contains(&n_b.name) {
                    self.insert_edge(&SpecEdge {
                        from: a_id.clone(),
                        to: n_b.id.clone(),
                        r#type: "references".into(),
                        source: Some("auto-derive".into()),
                    })?;
                    count += 1;
                }
            }
        }
        Ok(count)
    }

    /// 插入边（幂等）
    pub fn insert_edge(&self, e: &SpecEdge) -> Result<()> {
        self.conn.execute(
            "INSERT OR IGNORE INTO edges (from_id, to_id, type, source) VALUES (?1, ?2, ?3, ?4)",
            params![e.from, e.to, e.r#type, e.source],
        )?;
        Ok(())
    }

    /// 加载 relations/graph.yaml 中的边
    pub fn load_graph(&self) -> Result<usize> {
        let graph_path = self.root.join("relations/graph.yaml");
        if !graph_path.exists() {
            return Ok(0);
        }
        let content = std::fs::read_to_string(&graph_path)
            .with_context(|| "读取 relations/graph.yaml")?;
        let v: serde_yaml::Value = serde_yaml::from_str(&content)?;
        let mut count = 0;
        if let Some(edges) = v.get("edges").and_then(|e| e.as_sequence()) {
            for e in edges {
                let from = e.get("from").and_then(|x| x.as_str()).unwrap_or("");
                let to = e.get("to").and_then(|x| x.as_str()).unwrap_or("");
                let ty = e
                    .get("type")
                    .and_then(|x| x.as_str())
                    .unwrap_or("related");
                if !from.is_empty() && !to.is_empty() {
                    self.insert_edge(&SpecEdge {
                        from: from.into(),
                        to: to.into(),
                        r#type: ty.into(),
                        source: Some("graph.yaml".into()),
                    })?;
                    count += 1;
                }
            }
        }
        Ok(count)
    }

    /// 图数据（画布用）：文档层节点 + 边
    pub fn graph(&self) -> Result<(Vec<SpecNode>, Vec<SpecEdge>)> {
        let docs = self
            .query_documents()?
            .into_iter()
            .map(|(n, _)| n)
            .collect::<Vec<_>>();
        let mut stmt = self.conn.prepare(
            "SELECT from_id, to_id, type, source FROM edges WHERE from_id IN (SELECT id FROM nodes WHERE kind='document') OR to_id IN (SELECT id FROM nodes WHERE kind='document')",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(SpecEdge {
                from: r.get(0)?,
                to: r.get(1)?,
                r#type: r.get(2)?,
                source: r.get(3)?,
            })
        })?;
        let edges = rows.collect::<std::result::Result<Vec<_>, _>>()?;
        Ok((docs, edges))
    }

    /// 触及某节点的所有边（双向）
    pub fn edges_of(&self, id: &str) -> Result<Vec<SpecEdge>> {
        let mut stmt = self
            .conn
            .prepare("SELECT from_id, to_id, type, source FROM edges WHERE from_id = ?1 OR to_id = ?1")?;
        let rows = stmt.query_map(params![id], |r| {
            Ok(SpecEdge {
                from: r.get(0)?,
                to: r.get(1)?,
                r#type: r.get(2)?,
                source: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    /// 条目聚焦子图（Bug2 双击下钻）：某文档的条目 + 触及这些条目的边（去重）
    pub fn subgraph(&self, parent_id: &str) -> Result<(Vec<SpecNode>, Vec<SpecEdge>)> {
        let mut stmt = self.conn.prepare(
            "SELECT id, kind, dimension, spec_type, name, path, status, strength, priority, parent, summary FROM nodes WHERE parent = ?1",
        )?;
        let rows = stmt.query_map(params![parent_id], |r| {
            Ok(SpecNode {
                id: r.get(0)?,
                kind: r.get(1)?,
                dimension: r.get(2)?,
                spec_type: r.get(3)?,
                name: r.get(4)?,
                path: r.get(5)?,
                status: r.get(6)?,
                strength: r.get(7)?,
                priority: r.get(8)?,
                parent: r.get(9)?,
                summary: r.get(10)?,
            })
        })?;
        let nodes: Vec<SpecNode> = rows.collect::<std::result::Result<Vec<_>, _>>()?;

        let mut seen = std::collections::HashSet::new();
        let mut edges = Vec::new();
        for n in &nodes {
            for e in self.edges_of(&n.id)? {
                if seen.insert((e.from.clone(), e.to.clone(), e.r#type.clone())) {
                    edges.push(e);
                }
            }
        }
        Ok((nodes, edges))
    }

    /// 影响面（反向边：谁引用了该节点）
    pub fn refs(&self, id: &str) -> Result<Vec<SpecEdge>> {
        let mut stmt =
            self.conn
                .prepare("SELECT from_id, to_id, type, source FROM edges WHERE to_id = ?1")?;
        let rows = stmt.query_map(params![id], |r| {
            Ok(SpecEdge {
                from: r.get(0)?,
                to: r.get(1)?,
                r#type: r.get(2)?,
                source: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }
}
