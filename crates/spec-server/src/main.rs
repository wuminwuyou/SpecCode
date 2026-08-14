//! spec-server — 服务层 App Server（本地 Web 服务）
//!
//! 暴露结构逆向 / 增量检查 / 护栏查询 / 规约管理 API（技术设计 1.2 服务层）。
//! MVP 形态：本地 Web 服务，仅绑定 127.0.0.1，本机免认证，/healthz 健康检查
//! （无 Origin 200 / 有 Origin 403，技术设计 1.5 安全）。
//!
//! 骨架先行：先起服务 + /healthz，API 随 M1-M4 里程碑逐步挂载。

mod api;
mod health;

#[tokio::main]
async fn main() {
    let app = axum::Router::new()
        .route("/healthz", axum::routing::get(health::healthz))
        .route("/api/reverse", axum::routing::post(api::reverse::reverse))
        .route("/api/spec", axum::routing::get(api::spec::get_spec))
        .route("/api/spec", axum::routing::put(api::spec::save_spec))
        .route("/api/check", axum::routing::post(api::check::check))
        .route("/api/guard", axum::routing::get(api::guard::query));

    let addr = "127.0.0.1:7311";
    let listener = tokio::net::TcpListener::bind(addr).await.expect("bind 失败");
    println!("SpecCode 服务层已启动: http://{addr}");
    axum::serve(listener, app).await.expect("server 运行失败");
}
