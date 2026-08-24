//! 任意文件读写 API — GET/PUT /api/file
//!
//! 通用文件编辑（文件树 → 中间栏编辑器）：读任意项目内文件、写回（可选 base_hash 冲突检测）。
//! 取代 /api/spec 的规约专用读写——规约也是普通文件，直接打开 architecture.yaml 即可。
//! - 路径安全：path 必须解析到当前项目目录内（防越界读写）
//! - is_arch：读写的是当前项目 architecture.yaml → 前端据此触发画布/规则刷新（spec-saved）
//! - base_hash 冲突：并发多端编辑 → conflict（前端弹覆盖/重新加载）

use std::path::{Path, PathBuf};

use axum::{extract::Query, Json};
use serde::Deserialize;
use serde_json::json;

use crate::api;
use crate::api::SpecParams;

#[derive(Deserialize)]
pub struct FileParams {
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub arch_path: Option<String>,
    #[serde(default)]
    pub project: Option<String>,
}

#[derive(Deserialize)]
pub struct SaveFileRequest {
    pub content: String,
    #[serde(default)]
    pub base_hash: Option<String>,
}

fn hash_of(s: &str) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    format!("{:x}", h.finish())
}

/// 当前项目 architecture.yaml（path 缺省时的目标）
fn current_arch(q: &SpecParams) -> PathBuf {
    api::resolve_arch_path(q.arch_path.clone())
}

/// 解析目标文件：path 缺省/空 → 当前架构规约；否则校验解析到项目目录内
/// （已存在走 canonicalize；新文件走父目录 canonicalize + 文件名）
fn resolve_file(q: &SpecParams, path: &str) -> Result<PathBuf, String> {
    let arch = current_arch(q);
    if path.is_empty() {
        return Ok(arch);
    }
    // 无架构项目（智影随行）：project 参数决定项目根（规约库全文打开用）
    let project_dir = match api::project_dir_from(q.project.as_deref()) {
        Some(d) => d,
        None => api::project_dir_of(&arch),
    };
    let proj = project_dir
        .canonicalize()
        .map_err(|_| "项目目录不可访问".to_string())?;
    let abs = Path::new(path);
    let canon = if abs.exists() {
        abs.canonicalize()
            .map_err(|e| format!("解析失败 {}: {}", path, e))?
    } else {
        let parent = abs
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| PathBuf::from("."));
        let base = abs
            .file_name()
            .ok_or_else(|| format!("路径无文件名: {}", path))?;
        let pc = parent
            .canonicalize()
            .map_err(|e| format!("父目录不存在 {}: {}", parent.display(), e))?;
        pc.join(base)
    };
    if !canon.starts_with(&proj) {
        return Err(format!("路径超出项目目录: {}", path));
    }
    Ok(canon)
}

/// 判断是否为当前项目 architecture.yaml（canonical 比较）
fn is_arch_file(q: &SpecParams, path: &Path) -> bool {
    let arch = current_arch(q);
    match (path.canonicalize(), arch.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => path == arch,
    }
}

/// GET /api/file?path=<abs>&arch_path= → { content, hash, path, name, is_arch }
pub async fn get_file(Query(q): Query<FileParams>) -> Json<serde_json::Value> {
    let params = SpecParams {
        arch_path: q.arch_path.clone(),
        project: q.project.clone(),
    };
    let path = match resolve_file(&params, q.path.as_deref().unwrap_or("")) {
        Ok(p) => p,
        Err(e) => return Json(json!({ "success": false, "error": e })),
    };
    match std::fs::read_to_string(&path) {
        Ok(content) => Json(json!({
            "success": true,
            "data": {
                "content": content,
                "hash": hash_of(&content),
                "path": path.display().to_string(),
                "name": path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(),
                "is_arch": is_arch_file(&params, &path)
            }
        })),
        Err(e) => Json(json!({ "success": false, "error": format!("读取 {} 失败: {}", path.display(), e) })),
    }
}

/// PUT /api/file?path=<abs>&arch_path= → 写回 + 返回新 hash；base_hash 冲突 → conflict
pub async fn save_file(
    Query(q): Query<FileParams>,
    Json(req): Json<SaveFileRequest>,
) -> Json<serde_json::Value> {
    let params = SpecParams {
        arch_path: q.arch_path.clone(),
        project: q.project.clone(),
    };
    let path = match resolve_file(&params, q.path.as_deref().unwrap_or("")) {
        Ok(p) => p,
        Err(e) => return Json(json!({ "success": false, "error": e })),
    };
    if let Some(base) = &req.base_hash {
        if let Ok(cur) = std::fs::read_to_string(&path) {
            if hash_of(&cur) != *base {
                return Json(json!({
                    "success": false,
                    "conflict": true,
                    "current_hash": hash_of(&cur),
                    "error": "文件已被其他修改（hash 不匹配）——覆盖或重新加载"
                }));
            }
        }
    }
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    match std::fs::write(&path, &req.content) {
        Ok(_) => Json(json!({
            "success": true,
            "data": {
                "hash": hash_of(&req.content),
                "path": path.display().to_string(),
                "is_arch": is_arch_file(&params, &path)
            }
        })),
        Err(e) => Json(json!({ "success": false, "error": format!("保存失败: {}", e) })),
    }
}
