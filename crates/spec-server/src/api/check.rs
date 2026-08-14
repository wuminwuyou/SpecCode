//! 增量检查 API（技术设计 4.4）— POST /api/check
//!
//! 基于基线（Git 边界）做增量合规检查。MVP 骨架：返回空结果，M4 里程碑落地。

use axum::Json;
use serde::Serialize;

#[derive(Serialize)]
pub struct CheckResponse {
    pub new_violations: Vec<String>,
    pub known_violations: Vec<String>,
}

pub async fn check() -> Json<CheckResponse> {
    Json(CheckResponse {
        new_violations: Vec::new(),
        known_violations: Vec::new(),
    })
}
