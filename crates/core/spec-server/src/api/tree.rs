//! 项目文件树 API — GET /api/tree
//!
//! 资源管理器（VS Code 式左栏）：递归列项目根全部文件（目录树，排除无关目录），
//! 前端 FileTree 嵌套渲染 + 点击打开。

use axum::{extract::Query, Json};
use serde_json::{json, Value};

use crate::api;
use crate::api::SpecParams;

// 排除的目录（避免项目树爆炸）
const SKIP: &[&str] = &[
    ".git",
    ".gstack",
    "node_modules",
    "target",
    "dist",
    ".claude",
    ".vscode",
    ".idea",
    "__pycache__",
    ".next",
    "build",
];

fn should_skip(name: &str) -> bool {
    SKIP.contains(&name)
}

fn scan_dir(dir: &std::path::Path, out: &mut Vec<Value>, depth: usize, max_depth: usize) {
    if depth > max_depth {
        return;
    }
    let mut entries = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().to_string();
            if should_skip(&name) {
                continue;
            }
            if p.is_dir() {
                let mut children = Vec::new();
                scan_dir(&p, &mut children, depth + 1, max_depth);
                entries.push(json!({
                    "name": name,
                    "path": p.display().to_string(),
                    "dir": true,
                    "children": children
                }));
            } else {
                entries.push(json!({
                    "name": name,
                    "path": p.display().to_string(),
                    "dir": false
                }));
            }
        }
    }
    // 目录优先，按名排序（VS Code 风格）
    entries.sort_by(|a, b| {
        let ad = a["dir"].as_bool().unwrap_or(false);
        let bd = b["dir"].as_bool().unwrap_or(false);
        bd.cmp(&ad).then_with(|| {
            a["name"]
                .as_str()
                .unwrap_or("")
                .cmp(b["name"].as_str().unwrap_or(""))
        })
    });
    out.extend(entries);
}

pub async fn tree(Query(q): Query<SpecParams>) -> Json<Value> {
    // project 参数优先（无架构项目/智影随行）；否则 arch_path 推导
    let arch_path = api::resolve_arch_path(q.arch_path.clone());
    let project_dir = match api::project_dir_from(q.project.as_deref()) {
        Some(d) => d,
        None => api::project_dir_of(&arch_path),
    };
    let project = project_dir
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "project".into());
    let mut root = Vec::new();
    scan_dir(&project_dir, &mut root, 0, 4);
    Json(json!({
        "success": true,
        "data": {
            "project": project,
            "dir": project_dir.display().to_string(),
            "arch_path": arch_path.display().to_string(),
            "root": root
        }
    }))
}
