//! Agent Harness 运行 API（Agent 面板集成验证 V1/V2）
//! - POST /api/harness/run      一次性：跑完返回全部事件 + 摘要（V1，旧兼容）
//! - POST /api/harness/stream   A2 事件流：SSE 实时推送每个事件（Cursor/CC 式可视化，V2）
//! 输入 {task, project, arch?, library?} → spec-harness（单一源 .speccode/library.db + DeepSeek）。
//! 阻塞（真实 LLM ~30-60s）→ spawn_blocking 不卡异步运行时。

use axum::response::sse::{Event as SseEvent, KeepAlive, Sse};
use axum::Json;
use futures::Stream;
use futures::StreamExt;
use serde::Deserialize;
use serde_json::json;
use spec_harness::{event_to_json, run_harness, run_harness_streaming, ExemptMode, Event, HarnessConfig};
use spec_llm::{DeepSeekClient, LlmConfig};
use tokio_stream::wrappers::ReceiverStream;

use crate::api;
use crate::api::spec_library;

#[derive(Deserialize)]
pub struct RunHarnessReq {
    pub task: String,
    /// 项目文件夹（单一源）：Agent 用与中间栏同一份 .speccode/library.db 规约库
    #[serde(default)]
    pub project: Option<String>,
    #[serde(default)]
    pub arch: Option<String>,
    #[serde(default)]
    pub library: Option<String>,
}

/// 项目文件夹 → (arch_path, library_path)：与中间栏规约库同一源（.speccode/）
fn resolve_from_project(project: Option<&str>) -> Option<(String, String)> {
    let dir = api::project_dir_from(project)?;
    let lib = spec_library::library_in(&dir)?.to_string_lossy().into_owned();
    let arch = dir
        .join(".speccode/.architecture/architecture.yaml")
        .to_string_lossy()
        .into_owned();
    Some((arch, lib))
}

/// 解析 (task, arch, library, client)：单一源优先项目，否则回退旧默认
fn resolve(req: RunHarnessReq) -> (String, String, String, DeepSeekClient) {
    let task = req.task;
    let (arch, library) = match resolve_from_project(req.project.as_deref()) {
        Some((a, l)) => (a, l),
        None => (
            req.arch.unwrap_or_else(|| {
                "test/UnibridgeBackend/.speccode/.architecture/architecture.yaml".to_string()
            }),
            req.library
                .unwrap_or_else(|| "C:/Temp/harness_teach/library.db".to_string()),
        ),
    };
    let client = DeepSeekClient::new(LlmConfig::default());
    (task, arch, library, client)
}

/// V1 一次性：跑完返回全部事件 + 摘要（旧前端/CLI 兼容）
pub async fn run(Json(req): Json<RunHarnessReq>) -> Json<serde_json::Value> {
    let (task, arch, library, client) = resolve(req);
    let res = tokio::task::spawn_blocking(move || {
        let mut cfg = HarnessConfig::default();
        cfg.arch_path = Some(arch);
        cfg.library_path = Some(library);
        cfg.exempt_mode = ExemptMode::Approve; // V1 自动批准（面板交互审批为 V3）
        cfg.dry_run = true; // 不实际写 Unibridge 源码
        let report = run_harness(&client, &cfg, &task);
        let events: Vec<serde_json::Value> = report.events.iter().map(event_to_json).collect();
        (events, report)
    })
    .await;

    match res {
        Ok((events, report)) => Json(json!({
            "success": true,
            "events": events,
            "summary": {
                "turns": report.turns, "blocked": report.blocked, "written": report.written,
                "teach_count": report.teach_count, "plan_accepted": report.plan_accepted,
                "exempt_count": report.exempt_count, "elapsed_ms": report.elapsed_ms,
                "token_in": report.token_total.prompt_tokens,
                "token_out": report.token_total.completion_tokens,
                "token_total": report.token_total.total_tokens,
                "token_steps": report.token_usage.len(),
            }
        })),
        Err(e) => Json(json!({ "success": false, "error": e.to_string() })),
    }
}

/// V2 A2 事件流（SSE）：每个事件生成即推送，前端实时渲染；末尾推 done + summary。
pub async fn stream(
    Json(req): Json<RunHarnessReq>,
) -> Sse<impl Stream<Item = Result<SseEvent, std::io::Error>>> {
    let (task, arch, library, client) = resolve(req);
    let (tx, rx) = tokio::sync::mpsc::channel::<serde_json::Value>(32);

    // 后台跑 harness：事件经 tx 实时推给 SSE 流
    tokio::task::spawn_blocking(move || {
        let mut cfg = HarnessConfig::default();
        cfg.arch_path = Some(arch);
        cfg.library_path = Some(library);
        cfg.exempt_mode = ExemptMode::Approve;
        cfg.dry_run = true;
        // 壳→核两步检索：Q&A 需 query + 多次 read + answer，默认 6 轮不足，放宽
        cfg.max_turns = 12;
        // read 核查询返回完整 body（不截断；空容器递归聚合子树）
        let mut sink = |e: &Event| {
            let _ = tx.blocking_send(event_to_json(e));
        };
        let report = run_harness_streaming(&client, &cfg, &task, &mut sink);
        // 末尾 summary 事件（前端据此结束流；含 token 统计）
        let _ = tx.blocking_send(json!({
            "type": "summary",
            "summary": {
                "turns": report.turns, "blocked": report.blocked, "written": report.written,
                "teach_count": report.teach_count, "plan_accepted": report.plan_accepted,
                "exempt_count": report.exempt_count, "elapsed_ms": report.elapsed_ms,
                "token_in": report.token_total.prompt_tokens,
                "token_out": report.token_total.completion_tokens,
                "token_total": report.token_total.total_tokens,
                "token_steps": report.token_usage.len(),
            }
        }));
    });

    // 转 SSE 流（ReceiverStream → Sse，实时推送）
    Sse::new(ReceiverStream::new(rx).map(|v| {
        Ok::<_, std::io::Error>(SseEvent::default().json_data(v).unwrap_or_default())
    }))
    .keep_alive(KeepAlive::default())
}
