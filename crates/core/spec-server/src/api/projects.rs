//! 项目列表 API（M3 D 决策，借鉴 IDE Open Recent）— GET /api/projects
//!
//! 扫描已知项目目录（SpecCode 自身 + test/*）下含 .speccode/.architecture/architecture.yaml 的，
//! 返回 [{ name, path, arch_path }]——前端"打开项目"式切换。

use axum::Json;
use serde::Deserialize;
use serde_json::json;

use crate::api;
use crate::api::spec_library::library_path_of;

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

#[derive(Deserialize)]
pub struct OpenProjectReq {
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub name: String,
}

/// 按文件夹名在已知位置查找（ArchitectPilot 顶层 + test/* + SpecCode）
fn find_by_name(root: &std::path::Path, name: &str) -> Option<std::path::PathBuf> {
    let candidates = vec![
        root.to_path_buf(),
        root.join("test"),
        root.join("SpecCode"),
    ];
    for base in candidates {
        if let Ok(entries) = std::fs::read_dir(&base) {
            for e in entries.flatten() {
                let p = e.path();
                if p.is_dir() && p.file_name().map(|s| s.to_string_lossy().eq(name)).unwrap_or(false) {
                    return Some(p);
                }
            }
        }
    }
    None
}

/// 打开文件夹 — POST /api/project/open {path 或 name}
/// 以文件夹为 IDE 根目录，自动检测 架构规约 + 规约库（.speccode 或 library.db）。
/// 前端用 webkitdirectory 文件夹对话框 → 传文件夹名（name），后端在已知位置查找。
pub async fn open(Json(req): Json<OpenProjectReq>) -> Json<serde_json::Value> {
    let root = api::root();
    let raw = req.path.trim().to_string();
    let dir = if !raw.is_empty() {
        let p = std::path::Path::new(&raw);
        if p.is_absolute() { p.to_path_buf() } else { root.join(&raw) }
    } else if !req.name.trim().is_empty() {
        match find_by_name(&root, req.name.trim()) {
            Some(d) => d,
            None => {
                return Json(json!({
                    "success": false,
                    "error": format!("在 ArchitectPilot 已知位置未找到文件夹: {}", req.name.trim())
                }));
            }
        }
    } else {
        return Json(json!({ "success": false, "error": "路径为空" }));
    };
    if !dir.is_dir() {
        return Json(json!({
            "success": false,
            "error": format!("目录不存在（相对 ArchitectPilot 根解析）: {}", dir.display())
        }));
    }
    let name = dir
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| raw.clone());
    let arch = dir.join(".speccode/.architecture/architecture.yaml");
    let arch_path = if arch.is_file() {
        arch.to_string_lossy().into_owned()
    } else {
        String::new()
    };
    // 规约库自动检测（有 arch 用 arch 推导；无 arch 直接查项目目录）
    let library_found = if !arch_path.is_empty() {
        library_path_of(&arch_path).is_some()
    } else {
        dir.join(".speccode/library.db").is_file() || dir.join("library.db").is_file()
    };
    Json(json!({
        "success": true,
        "data": { "name": name, "path": dir.display().to_string(), "arch_path": arch_path, "library_found": library_found }
    }))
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
