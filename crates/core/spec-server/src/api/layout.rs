//! 布局 API（服务层）— 读/生成/保存 layout.yaml
//!
//! 布局引擎在服务层（Rust）：architecture.yaml → layout.yaml 的翻译；
//! 渲染由外壳（TS React Flow）消费 layout.yaml。

use std::path::{Path, PathBuf};

use axum::{extract::Query, Json};
use serde::{Deserialize, Serialize};

use crate::api;
use crate::layout::{Layout, LayoutEngine};

#[derive(Deserialize)]
pub struct RegenReq {
    #[serde(default)]
    pub arch_path: Option<String>,
    #[serde(default)]
    pub layout_path: Option<String>,
}

#[derive(Deserialize)]
pub struct LayoutParams {
    #[serde(default)]
    pub arch_path: Option<String>,
    #[serde(default)]
    pub layout_path: Option<String>,
    #[serde(default)]
    pub project: Option<String>,
}

#[derive(Deserialize)]
pub struct SaveReq {
    pub layout: Layout,
    #[serde(default)]
    pub layout_path: Option<String>,
}

#[derive(Serialize)]
pub struct ApiResp<T> {
    pub success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<T>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// GET /api/layout — 读取 layout.yaml（arch_path 项目切换：读对应项目 layout）
/// project 参数：无架构项目（智影随行）→ 无 layout，返回 success+空（画布显示"无架构规约"）
pub async fn get_layout(Query(q): Query<LayoutParams>) -> Json<serde_json::Value> {
    let path = if let Some(proj) = api::project_dir_from(q.project.as_deref()) {
        let arch = proj.join(".speccode/.architecture/architecture.yaml");
        if !arch.is_file() {
            // 无架构规约 → 空布局
            return Json(serde_json::json!({
                "success": true,
                "data": { "nodes": [], "edges": [], "architecture_type": null }
            }));
        }
        proj.join(".speccode/.architecture/layout.yaml")
    } else {
        match (&q.layout_path, &q.arch_path) {
            (Some(lp), _) => PathBuf::from(lp),
            (None, Some(arch)) => Path::new(arch)
                .parent()
                .map(|d| d.join("layout.yaml"))
                .unwrap_or_else(api::default_layout),
            (None, None) => api::default_layout(),
        }
    };
    match std::fs::read_to_string(&path) {
        Ok(yaml) => match serde_yaml::from_str::<Layout>(&yaml) {
            Ok(layout) => Json(serde_json::json!({ "success": true, "data": layout })),
            Err(e) => Json(serde_json::json!({ "success": false, "error": format!("layout 解析失败: {}", e) })),
        },
        Err(e) => Json(serde_json::json!({ "success": false, "error": format!("读取 {} 失败: {}", path.display(), e) })),
    }
}

/// POST /api/layout/regen — architecture.yaml → layout.yaml（服务层布局引擎）
pub async fn regen_layout(Json(req): Json<RegenReq>) -> Json<serde_json::Value> {
    let arch_path = req.arch_path.map(PathBuf::from).unwrap_or_else(api::default_arch);
    let layout_path = req.layout_path.map(PathBuf::from).unwrap_or_else(api::default_layout);

    let arch_yaml = match std::fs::read_to_string(&arch_path) {
        Ok(y) => y,
        Err(e) => return Json(serde_json::json!({ "success": false, "error": format!("读取 {} 失败: {}", arch_path.display(), e) })),
    };
    // 从零生成（不读旧 layout——旧版存绝对坐标，会与 React Flow extent:'parent' 冲突）

    match LayoutEngine::generate_from_yaml(&arch_yaml, None) {
        Ok(layout) => {
            if let Some(parent) = layout_path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            match serde_yaml::to_string(&layout) {
                Ok(yaml) => {
                    let _ = std::fs::write(&layout_path, yaml);
                    Json(serde_json::json!({ "success": true, "data": layout, "layoutPath": layout_path.display().to_string() }))
                }
                Err(e) => Json(serde_json::json!({ "success": false, "error": format!("layout 序列化失败: {}", e) })),
            }
        }
        Err(e) => Json(serde_json::json!({ "success": false, "error": format!("布局生成失败: {}", e) })),
    }
}

/// POST /api/layout/save — 保存外壳拖拽后的布局坐标
pub async fn save_layout(Json(req): Json<SaveReq>) -> Json<serde_json::Value> {
    let layout_path = req.layout_path.map(PathBuf::from).unwrap_or_else(api::default_layout);
    match serde_yaml::to_string(&req.layout) {
        Ok(yaml) => {
            if let Some(parent) = layout_path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            match std::fs::write(&layout_path, yaml) {
                Ok(_) => Json(serde_json::json!({ "success": true, "data": req.layout })),
                Err(e) => Json(serde_json::json!({ "success": false, "error": format!("保存失败: {}", e) })),
            }
        }
        Err(e) => Json(serde_json::json!({ "success": false, "error": format!("序列化失败: {}", e) })),
    }
}
