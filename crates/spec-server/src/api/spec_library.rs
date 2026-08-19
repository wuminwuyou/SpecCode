//! 规约库 API（阶段二，P1 骨架）——《规约库设计》§5.5
//! GET /api/spec-library/nodes|graph|documents|refs | POST index/rebuild
//! 规约库根默认 SpecCode/spec-library（测试数据），可 --lib 覆盖。

use axum::{extract::Query, Json};
use serde::Deserialize;
use serde_json::json;

use spec_library::SpecIndex;

use crate::api;

#[derive(Deserialize)]
pub struct LibParams {
    #[serde(default)]
    pub dimension: Option<String>,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub q: Option<String>,
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub lib: Option<String>,
    #[serde(default)]
    pub project: Option<String>,
    #[serde(default)]
    pub frozen: Option<String>,
}

fn lib_root(p: &LibParams) -> std::path::PathBuf {
    match &p.lib {
        Some(l) if !l.is_empty() => std::path::PathBuf::from(l),
        // 默认测试数据：SpecCode 项目内 spec-library（root() = ArchitectPilot 父目录）
        _ => api::root().join("SpecCode/spec-library"),
    }
}

fn db_path(root: &std::path::Path) -> std::path::PathBuf {
    root.join("index/snapshot.db")
}

fn open(p: &LibParams) -> Result<SpecIndex, String> {
    let root = lib_root(p);
    SpecIndex::open(&root, &db_path(&root)).map_err(|e| format!("打开规约库失败: {}", e))
}

/// GET /api/spec-library/nodes?dimension=&kind=&q=
pub async fn nodes(Query(p): Query<LibParams>) -> Json<serde_json::Value> {
    match open(&p) {
        Ok(idx) => match idx.query_nodes(p.dimension.as_deref(), p.kind.as_deref(), p.q.as_deref()) {
            Ok(list) => Json(json!({
                "success": true,
                "data": { "nodes": list, "root": lib_root(&p).display().to_string() }
            })),
            Err(e) => Json(json!({ "success": false, "error": e.to_string() })),
        },
        Err(e) => Json(json!({ "success": false, "error": e })),
    }
}

/// GET /api/spec-library/documents → 文档层节点（两级图）
pub async fn documents(Query(p): Query<LibParams>) -> Json<serde_json::Value> {
    match open(&p) {
        Ok(idx) => match idx.query_documents() {
            Ok(list) => {
                let docs: Vec<_> = list
                    .into_iter()
                    .map(|(n, count)| {
                        json!({ "node": n, "child_count": count })
                    })
                    .collect();
                Json(json!({ "success": true, "data": { "documents": docs } }))
            }
            Err(e) => Json(json!({ "success": false, "error": e.to_string() })),
        },
        Err(e) => Json(json!({ "success": false, "error": e })),
    }
}

/// GET /api/spec-library/graph → 文档层图（画布）
pub async fn graph(Query(p): Query<LibParams>) -> Json<serde_json::Value> {
    match open(&p) {
        Ok(idx) => match idx.graph() {
            Ok((docs, edges)) => Json(json!({
                "success": true,
                "data": { "nodes": docs, "edges": edges }
            })),
            Err(e) => Json(json!({ "success": false, "error": e.to_string() })),
        },
        Err(e) => Json(json!({ "success": false, "error": e })),
    }
}

/// GET /api/spec-library/subgraph?parent=<doc_id> → 条目聚焦子图（双击下钻）
pub async fn subgraph(Query(p): Query<LibParams>) -> Json<serde_json::Value> {
    let parent = match &p.id {
        Some(i) if !i.is_empty() => i.clone(),
        _ => return Json(json!({ "success": false, "error": "缺少 id 参数（父文档）" })),
    };
    match open(&p) {
        Ok(idx) => match idx.subgraph(&parent) {
            Ok((nodes, edges)) => Json(json!({
                "success": true,
                "data": { "parent": parent, "nodes": nodes, "edges": edges }
            })),
            Err(e) => Json(json!({ "success": false, "error": e.to_string() })),
        },
        Err(e) => Json(json!({ "success": false, "error": e })),
    }
}

/// GET /api/spec-library/refs?id= → 影响面（反向边）
pub async fn refs(Query(p): Query<LibParams>) -> Json<serde_json::Value> {
    let id = match &p.id {
        Some(i) if !i.is_empty() => i.clone(),
        _ => return Json(json!({ "success": false, "error": "缺少 id 参数" })),
    };
    match open(&p) {
        Ok(idx) => match idx.refs(&id) {
            Ok(list) => Json(json!({ "success": true, "data": { "edges": list } })),
            Err(e) => Json(json!({ "success": false, "error": e.to_string() })),
        },
        Err(e) => Json(json!({ "success": false, "error": e })),
    }
}

/// POST /api/spec-library/sync?project=<dir> → 项目同步规约副本（IDE 一键同步 = spec install）
pub async fn sync(Query(p): Query<LibParams>) -> Json<serde_json::Value> {
    let project = match &p.project {
        Some(x) if !x.is_empty() => std::path::PathBuf::from(x),
        _ => return Json(json!({ "success": false, "error": "缺少 project 参数" })),
    };
    let lib = lib_root(&p);
    let speccode = project.join(".speccode");
    let frozen = p.frozen.as_deref() == Some("1");
    match spec_library::install(&lib, &speccode, frozen) {
        Ok(res) => Json(json!({
            "success": true,
            "data": {
                "installed": res.installed,
                "locked": res.locked,
                "lockfile": speccode.join("spec.lock.json").display().to_string()
            }
        })),
        Err(e) => Json(json!({ "success": false, "error": e.to_string() })),
    }
}

/// POST /api/spec-library/index/rebuild → 重建索引（IDE 按钮）
pub async fn rebuild(Query(p): Query<LibParams>) -> Json<serde_json::Value> {
    let root = lib_root(&p);
    match SpecIndex::open(&root, &db_path(&root)) {
        Ok(mut idx) => {
            let stats = match idx.rebuild() {
                Ok(s) => s,
                Err(e) => return Json(json!({ "success": false, "error": e.to_string() })),
            };
            let edges = idx.load_graph().unwrap_or(0);
            let derived = idx.derive_edges().unwrap_or(0);
            Json(json!({
                "success": true,
                "data": {
                    "nodes": stats.nodes,
                    "documents": stats.documents,
                    "edges": edges,
                    "derived_edges": derived,
                    "errors": stats.errors
                }
            }))
        }
        Err(e) => Json(json!({ "success": false, "error": e.to_string() })),
    }
}
