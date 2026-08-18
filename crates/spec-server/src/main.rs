//! spec-server — 服务层 App Server（本地 Web 服务）
//!
//! 暴露结构逆向 / 增量检查 / 护栏查询 / 规约管理 API（技术设计 1.2 服务层）。
//! MVP 形态：本地 Web 服务，仅绑定 127.0.0.1，本机免认证，/healthz 健康检查
//! （无 Origin 200 / 有 Origin 403，技术设计 1.5 安全）。
//!
//! 骨架先行：先起服务 + /healthz，API 随 M1-M4 里程碑逐步挂载。

mod api;
mod git;
mod health;
mod layout;

#[tokio::main]
async fn main() {
    // CORS：MVP 本地 Web 服务，允许浏览器外壳（任意来源）访问 API
    let cors = tower_http::cors::CorsLayer::new()
        .allow_origin(tower_http::cors::Any)
        .allow_methods(tower_http::cors::Any)
        .allow_headers(tower_http::cors::Any);

    let app = axum::Router::new()
        .route("/healthz", axum::routing::get(health::healthz))
        .route("/api/reverse", axum::routing::post(api::reverse::reverse))
        .route("/api/spec", axum::routing::get(api::spec::get_spec))
        .route("/api/spec", axum::routing::put(api::spec::save_spec))
        .route("/api/spec/edit", axum::routing::post(api::spec::edit_spec))
        .route("/api/exemptions", axum::routing::get(api::exemptions::get_exemptions))
        .route("/api/exemptions", axum::routing::put(api::exemptions::save_exemptions))
        .route("/api/projects", axum::routing::get(api::projects::projects))
        .route("/api/tree", axum::routing::get(api::tree::tree))
        .route("/api/check", axum::routing::post(api::check::check))
        .route("/api/baseline", axum::routing::post(api::baseline::create_baseline))
        .route("/api/rebase", axum::routing::post(api::baseline::rebase))
        .route("/api/guard", axum::routing::get(api::guard::query))
        .route("/api/layout", axum::routing::get(api::layout::get_layout))
        .route("/api/layout/regen", axum::routing::post(api::layout::regen_layout))
        .route("/api/layout/save", axum::routing::post(api::layout::save_layout))
        .layer(cors);

    let addr = "127.0.0.1:8080";
    let listener = tokio::net::TcpListener::bind(addr).await.expect("bind 失败");
    println!("SpecCode 服务层已启动: http://{addr}");
    axum::serve(listener, app).await.expect("server 运行失败");
}
