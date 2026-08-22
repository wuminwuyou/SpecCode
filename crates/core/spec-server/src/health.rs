//! 健康检查 /healthz
//!
//! 无 Origin → 200；有 Origin → 403（防浏览器跨站请求，技术设计 1.5 安全）。

use axum::http::{header::ORIGIN, StatusCode};

pub async fn healthz(
    headers: axum::http::HeaderMap,
) -> (StatusCode, &'static str) {
    match headers.get(ORIGIN) {
        Some(_) => (StatusCode::FORBIDDEN, "forbidden"),
        None => (StatusCode::OK, "ok"),
    }
}
