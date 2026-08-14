//! 规约管理 API（技术设计 4.2/4.6）— GET/PUT /api/spec
//!
//! 读取/保存 .SpecCode/.architecture/architecture.yaml。MVP 骨架：读当前文件返回，保存写回。
//! 冲突交互（编辑 hash vs 当前 hash → 覆盖/重新加载）随 M3 落地。

use axum::Json;
use serde::{Deserialize, Serialize};

#[derive(Serialize)]
pub struct GetSpecResponse {
    pub yaml: String,
}

pub async fn get_spec() -> Json<GetSpecResponse> {
    Json(GetSpecResponse {
        yaml: String::new(),
    })
}

#[derive(Deserialize)]
pub struct SaveSpecRequest {
    pub yaml: String,
}

pub async fn save_spec(Json(_req): Json<SaveSpecRequest>) -> axum::http::StatusCode {
    axum::http::StatusCode::OK
}
