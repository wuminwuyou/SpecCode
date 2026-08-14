//! 护栏查询 API（技术设计 4.5）— GET /api/guard
//!
//! agent 主动调用兜底：查询文件应归属的架构位置。双通道护栏中「查询接口主动调用」通道。
//! MVP 骨架：返回空提示，M4 里程碑落地。

use axum::Json;
use serde::Serialize;

#[derive(Serialize)]
pub struct GuardQueryResponse {
    /// 文件路径 → 建议的卡/层位置
    pub suggestions: Vec<String>,
}

pub async fn query() -> Json<GuardQueryResponse> {
    Json(GuardQueryResponse {
        suggestions: Vec::new(),
    })
}
