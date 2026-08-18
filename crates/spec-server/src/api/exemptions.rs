//! 豁免管理 API（M3 规则编辑侧边栏）— GET/PUT /api/exemptions
//!
//! - GET：读 exemptions.yaml（arch 内嵌 + 文件合并，与 guard-validate 一致）
//! - PUT：写 exemptions.yaml（顶层数组，`speccode guard exempt` 的 HTTP 形态）

use axum::{extract::Query, Json};
use serde::Deserialize;
use serde_json::json;

use spec_domain::arch::load_arch_with_exemptions;
use spec_domain::ir::Exemption;

use crate::api;
use crate::api::spec::SpecParams;

/// GET /api/exemptions → { exemptions: [...] }
pub async fn get_exemptions(Query(p): Query<SpecParams>) -> Json<serde_json::Value> {
    let arch_path = api::resolve_arch_path(p.arch_path);
    let exemptions = match load_arch_with_exemptions(&arch_path) {
        Ok(m) => m.exemptions,
        Err(e) => return Json(json!({ "success": false, "error": e.to_string() })),
    };
    let ex_path = arch_path
        .parent()
        .map(|d| d.join("exemptions.yaml"))
        .unwrap_or_else(|| arch_path.clone());
    Json(json!({
        "success": true,
        "data": { "exemptions": exemptions, "path": ex_path.display().to_string() }
    }))
}

#[derive(Deserialize)]
pub struct SaveExemptionsRequest {
    pub exemptions: Vec<Exemption>,
}

/// PUT /api/exemptions → 写 exemptions.yaml（顶层数组）
pub async fn save_exemptions(
    Query(p): Query<SpecParams>,
    Json(req): Json<SaveExemptionsRequest>,
) -> Json<serde_json::Value> {
    let arch_path = api::resolve_arch_path(p.arch_path);
    let ex_path = arch_path
        .parent()
        .map(|d| d.join("exemptions.yaml"))
        .unwrap_or_else(|| arch_path.clone());
    let yaml = match serde_yaml::to_string(&req.exemptions) {
        Ok(s) => s,
        Err(e) => return Json(json!({ "success": false, "error": format!("序列化失败: {}", e) })),
    };
    if let Some(parent) = ex_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    match std::fs::write(&ex_path, &yaml) {
        Ok(_) => Json(json!({
            "success": true,
            "data": { "count": req.exemptions.len(), "path": ex_path.display().to_string() }
        })),
        Err(e) => Json(json!({ "success": false, "error": format!("保存失败: {}", e) })),
    }
}
