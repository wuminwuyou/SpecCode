//! 布局 API（服务层）— 读/生成/保存 layout.yaml
//!
//! 布局引擎在服务层（Rust）：architecture.yaml → layout.yaml 的翻译；
//! 渲染由外壳（TS React Flow）消费 layout.yaml。

use std::path::PathBuf;

use axum::Json;
use serde::{Deserialize, Serialize};

use crate::layout::{Layout, LayoutEngine};

/// ArchitectPilot 根（crate 位于 ArchitectPilot/SpecCode/crates/spec-server）
fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .unwrap()
        .to_path_buf()
}

fn default_arch() -> PathBuf {
    root().join("test/UnibridgeBackend/.SpecCode/.architecture/architecture.yaml")
}

fn default_layout() -> PathBuf {
    root().join("test/UnibridgeBackend/.SpecCode/.architecture/layout.yaml")
}

#[derive(Deserialize)]
pub struct RegenReq {
    #[serde(default)]
    pub arch_path: Option<String>,
    #[serde(default)]
    pub layout_path: Option<String>,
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

/// GET /api/layout — 读取当前 layout.yaml
pub async fn get_layout() -> Json<serde_json::Value> {
    let path = default_layout();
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
    let arch_path = req.arch_path.map(PathBuf::from).unwrap_or_else(default_arch);
    let layout_path = req.layout_path.map(PathBuf::from).unwrap_or_else(default_layout);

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
    let layout_path = req.layout_path.map(PathBuf::from).unwrap_or_else(default_layout);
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
