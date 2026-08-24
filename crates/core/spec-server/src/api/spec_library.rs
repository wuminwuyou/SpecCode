//! 规约库 API（2026-08-23 重实现，读新 library.db，替代旧 spec-library crate API）
//! 读活跃项目自动检测的 library.db → 文档层图 / 文档列表 / 子图 / 节点检索。
//! 原 P3 规约图前端（SpecLibraryView）复用同格式。

use axum::{extract::Query, Json};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::path::PathBuf;

use crate::api;

/// 规约库查询参数：project=项目文件夹（相对 ArchitectPilot 根或绝对）；arch=架构规约（回退）
#[derive(serde::Deserialize)]
pub struct LibParams {
    #[serde(default)]
    pub project: Option<String>,
    #[serde(default)]
    pub arch: Option<String>,
}

/// 从 arch_path 推导项目 → library.db 检测（旧路径，保留给 /api/project/open 用）
pub fn library_path_of(arch_path: &str) -> Option<PathBuf> {
    let p = std::path::Path::new(arch_path);
    let project = p.parent()?.parent()?.parent()?; // <project>/.speccode/.architecture → <project>
    library_in(&project)
}

/// 项目文件夹内找 library.db：<project>/.speccode/library.db | <project>/library.db
pub fn library_in(project: &std::path::Path) -> Option<PathBuf> {
    for cand in [project.join(".speccode/library.db"), project.join("library.db")] {
        if cand.is_file() {
            return Some(cand);
        }
    }
    None
}

/// 解析项目文件夹（project 参数优先，arch_path 回退）
pub fn resolve_project_dir(params: &LibParams) -> Option<PathBuf> {
    let root = api::root();
    if let Some(proj) = params.project.as_ref().filter(|s| !s.is_empty()) {
        let dir = std::path::Path::new(proj);
        return Some(if dir.is_absolute() { dir.to_path_buf() } else { root.join(proj) });
    }
    // 回退：arch_path 推导项目
    let arch = api::resolve_arch_path(params.arch.clone());
    let arch = arch.to_string_lossy().into_owned();
    library_path_of(&arch).and_then(|p| p.parent().map(|d| d.to_path_buf()))
}

/// 项目文件夹 → library.db
fn resolve_library(params: &LibParams) -> Option<Connection> {
    resolve_project_dir(params).and_then(|d| library_in(&d).and_then(|p| Connection::open(p).ok()))
}

/// 规约库图源：graph.yaml 优先（.speccode/graph.yaml | .speccode/graph/relations.graph.yaml |
/// .speccode/graph/graph.yaml），否则从 library.db（建库结果）推导。
fn graph_yaml_path(project: &std::path::Path) -> Option<PathBuf> {
    for cand in [
        project.join(".speccode/graph.yaml"),
        project.join(".speccode/graph/relations.graph.yaml"),
        project.join(".speccode/graph/graph.yaml"),
    ] {
        if cand.is_file() {
            return Some(cand);
        }
    }
    None
}

/// 自动计算输出 graph.yaml（单一源持久化）：library.db 推导结果 → .speccode/graph.yaml。
/// 幂等：仅当 graph.yaml 不存在时写出（人工 graph.yaml 优先，避免覆盖）。
fn persist_graph_yaml(project: &std::path::Path, nodes: &[Value], edges: &[Value]) {
    let out = project.join(".speccode/graph.yaml");
    if out.is_file() {
        return;
    }
    let doc = json!({ "nodes": nodes, "edges": edges });
    if let Ok(yaml) = serde_yaml::to_string(&doc) {
        let _ = std::fs::write(&out, yaml);
    }
}

fn graph_from_yaml(path: &std::path::Path) -> Option<(Vec<Value>, Vec<Value>)> {
    let raw = std::fs::read_to_string(path).ok()?;
    let v: serde_yaml::Value = serde_yaml::from_str(&raw).ok()?;
    let nodes = v
        .get("nodes")
        .and_then(|n| n.as_sequence())
        .map(|arr| {
            arr.iter()
                .map(|n| {
                    json!({
                        "id": n.get("id").and_then(|x| x.as_str()).unwrap_or(""),
                        "name": n.get("name").and_then(|x| x.as_str()).unwrap_or(""),
                        "dimension": n.get("dimension").and_then(|x| x.as_str()),
                        "kind": n.get("kind").and_then(|x| x.as_str()).unwrap_or("document"),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let edges = v
        .get("edges")
        .and_then(|e| e.as_sequence())
        .map(|arr| {
            arr.iter()
                .map(|e| {
                    json!({
                        "from": e.get("from").and_then(|x| x.as_str()).unwrap_or(""),
                        "to": e.get("to").and_then(|x| x.as_str()).unwrap_or(""),
                        "type": e.get("type").and_then(|x| x.as_str()).unwrap_or("references"),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Some((nodes, edges))
}

fn doc_of(id: &str) -> String {
    if let Some(i) = id.find(":s") {
        id[..i].to_string()
    } else {
        id.to_string()
    }
}

fn doc_nodes(conn: &Connection) -> Vec<Value> {
    let mut nodes = Vec::new();
    if let Ok(mut st) = conn.prepare(
        "SELECT id,kind,dimension,name,path,summary FROM nodes WHERE kind='document'",
    ) {
        if let Ok(rows) = st.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<String>>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, Option<String>>(5)?,
            ))
        }) {
            for r in rows.flatten() {
                nodes.push(json!({
                    "id": r.0, "kind": r.1, "dimension": r.2, "name": r.3,
                    "path": r.4, "summary": r.5, "spec_type": null, "status": null,
                }));
            }
        }
    }
    nodes
}

fn doc_edges(conn: &Connection) -> Vec<Value> {
    let mut edges = Vec::new();
    if let Ok(mut st) = conn.prepare("SELECT from_id,to_id,type,source FROM edges WHERE type='references'") {
        if let Ok(rows) = st.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, Option<String>>(3)?,
            ))
        }) {
            let mut seen = std::collections::HashSet::new();
            for r in rows.flatten() {
                let (f, t, ty, src) = r;
                let f = doc_of(&f);
                let t = doc_of(&t);
                if f != t && seen.insert((f.clone(), t.clone())) {
                    edges.push(json!({"from": f, "to": t, "type": ty, "source": src}));
                }
            }
        }
    }
    edges
}

/// 文档层规约图 — GET /api/spec-library/graph?project=...&arch=...
/// 自动生成：graph.yaml 优先（.speccode/graph.*）；否则从 library.db（建库结果）推导。
pub async fn graph(Query(p): Query<LibParams>) -> Json<Value> {
    if let Some(project) = resolve_project_dir(&p) {
        if let Some(g) = graph_yaml_path(&project) {
            if let Some((nodes, edges)) = graph_from_yaml(&g) {
                return Json(json!({"success": true, "data": {"library_found": true, "graph_source": "graph.yaml", "nodes": nodes, "edges": edges}}));
            }
        }
        match library_in(&project).and_then(|x| Connection::open(x).ok()) {
            Some(conn) => {
                let (nodes, edges) = (doc_nodes(&conn), doc_edges(&conn));
                // 自动计算输出 graph.yaml（单一源持久化；存在则跳过）
                persist_graph_yaml(&project, &nodes, &edges);
                return Json(json!({"success": true, "data": {"library_found": true, "graph_source": "library.db", "nodes": nodes, "edges": edges}}));
            }
            None => {
                return Json(json!({"success": true, "data": {"library_found": false, "graph_source": null, "nodes": [], "edges": []}}));
            }
        }
    }
    Json(json!({"success": true, "data": {"library_found": false, "graph_source": null, "nodes": [], "edges": []}}))
}

/// 文档层节点 + 子条目数 — GET /api/spec-library/documents?arch=...
pub async fn documents(Query(p): Query<LibParams>) -> Json<Value> {
    match resolve_library(&p) {
        Some(conn) => {
            let mut docs = Vec::new();
            if let Ok(mut st) = conn.prepare(
                "SELECT id,kind,dimension,name,path,summary FROM nodes WHERE kind='document'",
            ) {
                if let Ok(rows) = st.query_map([], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, Option<String>>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, Option<String>>(5)?,
                    ))
                }) {
                    for r in rows.flatten() {
                        let id = r.0.clone();
                        let child: i64 = conn
                            .query_row("SELECT COUNT(*) FROM nodes WHERE kind='section' AND parent=?1", [&id], |c| c.get(0))
                            .unwrap_or(0);
                        docs.push(json!({"node": {"id": r.0, "kind": r.1, "dimension": r.2, "name": r.3, "path": r.4, "summary": r.5}, "child_count": child}));
                    }
                }
            }
            Json(json!({"success": true, "data": {"library_found": true, "documents": docs}}))
        }
        None => Json(json!({"success": true, "data": {"library_found": false, "documents": []}})),
    }
}

#[derive(serde::Deserialize)]
pub struct SubgraphParams {
    pub id: String,
    #[serde(default)]
    pub project: Option<String>,
    #[serde(default)]
    pub arch: Option<String>,
}

#[derive(serde::Deserialize)]
pub struct NodeParams {
    #[serde(default)]
    pub dimension: Option<String>,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub q: Option<String>,
    #[serde(default)]
    pub project: Option<String>,
    #[serde(default)]
    pub arch: Option<String>,
}

/// 条目聚焦子图 — GET /api/spec-library/subgraph?id=...&arch=...
pub async fn subgraph(Query(p): Query<SubgraphParams>) -> Json<Value> {
    let lib = LibParams { project: p.project.clone(), arch: p.arch.clone() };
    match resolve_library(&lib) {
        Some(conn) => {
            let target = doc_of(&p.id);
            // 收集该 doc 的一跳邻居 + 边
            let mut node_ids = std::collections::HashSet::new();
            node_ids.insert(target.clone());
            let mut edges = Vec::new();
            let mut seen = std::collections::HashSet::new();
            if let Ok(mut st) = conn.prepare("SELECT from_id,to_id,type FROM edges WHERE type='references'") {
                if let Ok(rows) = st.query_map([], |r| {
                    Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))
                }) {
                    for r in rows.flatten() {
                        let (f, t, ty) = r;
                        let (f, t) = (doc_of(&f), doc_of(&t));
                        if f == t {
                            continue;
                        }
                        if f == target || t == target {
                            node_ids.insert(f.clone());
                            node_ids.insert(t.clone());
                            if seen.insert((f.clone(), t.clone())) {
                                edges.push(json!({"from": f, "to": t, "type": ty}));
                            }
                        }
                    }
                }
            }
            let mut nodes = Vec::new();
            if let Ok(mut st) = conn.prepare("SELECT id,kind,dimension,name,path,summary FROM nodes WHERE kind='document'") {
                if let Ok(rows) = st.query_map([], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, Option<String>>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, Option<String>>(5)?,
                    ))
                }) {
                    for r in rows.flatten() {
                        if node_ids.contains(&r.0) {
                            nodes.push(json!({"id": r.0, "kind": r.1, "dimension": r.2, "name": r.3, "path": r.4, "summary": r.5}));
                        }
                    }
                }
            }
            Json(json!({"success": true, "data": {"nodes": nodes, "edges": edges}}))
        }
        None => Json(json!({"success": true, "data": {"nodes": [], "edges": []}})),
    }
}

/// 节点检索 — GET /api/spec-library/nodes?dimension=...&kind=...&q=...&arch=...
pub async fn nodes(Query(p): Query<NodeParams>) -> Json<Value> {
    let lib = LibParams { project: p.project.clone(), arch: p.arch.clone() };
    match resolve_library(&lib) {
        Some(conn) => {
            let mut out = Vec::new();
            for n in doc_nodes(&conn) {
                if let Some(d) = &p.dimension {
                    if n.get("dimension").and_then(|v| v.as_str()) != Some(d.as_str()) {
                        continue;
                    }
                }
                if let Some(k) = &p.kind {
                    if n.get("kind").and_then(|v| v.as_str()) != Some(k.as_str()) {
                        continue;
                    }
                }
                out.push(n);
            }
            Json(json!({"success": true, "data": out}))
        }
        None => Json(json!({"success": true, "data": []})),
    }
}
