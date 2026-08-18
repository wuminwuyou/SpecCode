//! 项目列表 API（M3 D 决策，借鉴 IDE Open Recent）— GET /api/projects
//!
//! 扫描已知项目目录（SpecCode 自身 + test/*）下含 .speccode/.architecture/architecture.yaml 的，
//! 返回 [{ name, path, arch_path }]——前端"打开项目"式切换。

use axum::Json;
use serde_json::json;

use crate::api;

pub async fn projects() -> Json<serde_json::Value> {
    let root = api::root();
    let mut list = Vec::new();
    scan_project(&root.join("SpecCode"), &mut list);
    if let Ok(entries) = std::fs::read_dir(root.join("test")) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                scan_project(&p, &mut list);
            }
        }
    }
    Json(json!({ "success": true, "data": { "projects": list } }))
}

fn scan_project(dir: &std::path::Path, list: &mut Vec<serde_json::Value>) {
    let arch = dir.join(".speccode/.architecture/architecture.yaml");
    if arch.exists() {
        let name = dir
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "project".into());
        list.push(json!({
            "name": name,
            "path": dir.display().to_string(),
            "arch_path": arch.display().to_string()
        }));
    }
}
