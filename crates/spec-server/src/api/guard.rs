//! 护栏查询 API（技术设计 4.5）— GET /api/guard?file=<路径>
//!
//! retrieval::retrieve 暴露 HTTP（文件 → 模块/规则/豁免 YAML 切片）——
//! 与 CLI `guard-query` 同一内核，供前端/Agent 主动查询。

use axum::{extract::Query, Json};
use serde::Deserialize;
use serde_json::json;

use spec_domain::arch::load_arch_with_exemptions;
use spec_domain::retrieval;

use crate::api;

#[derive(Deserialize)]
pub struct GuardParams {
    pub file: String,
    #[serde(default)]
    pub arch_path: Option<String>,
}

pub async fn query(Query(q): Query<GuardParams>) -> Json<serde_json::Value> {
    let arch_path = api::resolve_arch_path(q.arch_path);
    let model = match load_arch_with_exemptions(&arch_path) {
        Ok(m) => m,
        Err(e) => return Json(json!({ "success": false, "error": e.to_string() })),
    };
    let result = retrieval::retrieve(&model, &q.file);
    let yaml = retrieval::serialize_slice(&result);
    Json(json!({ "success": true, "data": { "yaml": yaml } }))
}
