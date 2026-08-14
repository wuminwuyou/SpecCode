//! 结构逆向 API（技术设计 4.1）— POST /api/reverse
//!
//! 输入源码根 → 调用 spec-algo 结构逆向 → 返回 ArchitectureIR。
//! 骨架先行：先返回空规约，M1 里程碑接入真实实现。

use axum::Json;
use serde::Serialize;
use spec_domain::ir::{Component, Module, Relation, Rule};

#[derive(Serialize)]
pub struct ReverseResponse {
    pub modules: Vec<Module>,
    pub components: Vec<Component>,
    pub relations: Vec<Relation>,
    pub rules: Vec<Rule>,
    pub uncertainties: Vec<String>,
}

pub async fn reverse(Json(_req): Json<serde_json::Value>) -> Json<ReverseResponse> {
    Json(ReverseResponse {
        modules: Vec::new(),
        components: Vec::new(),
        relations: Vec::new(),
        rules: Vec::new(),
        uncertainties: Vec::new(),
    })
}
