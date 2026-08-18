//! 规约文件树 API — GET /api/tree
//!
//! 资源管理器（VS Code 式左栏）数据源：列规约目录（.SpecCode/.architecture/）文件，
//! 前端 FileTree 展示 + 点击打开。

use axum::{extract::Query, Json};
use serde_json::json;

use crate::api;
use crate::api::spec::SpecParams;

pub async fn tree(Query(q): Query<SpecParams>) -> Json<serde_json::Value> {
    let arch_path = api::resolve_arch_path(q.arch_path);
    let dir = arch_path
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| arch_path.clone());
    let mut files = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for e in entries.flatten() {
            let p = e.path();
            files.push(json!({
                "name": e.file_name().to_string_lossy().to_string(),
                "path": p.display().to_string(),
                "dir": p.is_dir()
            }));
        }
    }
    let project = api::project_id_of(&arch_path);
    Json(json!({
        "success": true,
        "data": { "project": project, "dir": dir.display().to_string(), "files": files }
    }))
}
