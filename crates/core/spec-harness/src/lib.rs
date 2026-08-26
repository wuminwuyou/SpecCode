//! spec-harness — Agent 约束 Harness（分包模块化版）
//!
//! 最小 agent loop（Pi 骨架模式借鉴）：教（阶段2 规范库查询注入）→ 拦（阶段3/4
//! beforeToolCall 确定性校验）→ 写后校验（afterToolCall）→ 报告。
//! 复用：spec-llm（LLM，可注入 Mock 供测试）/ spec-library（教检索）/ spec-domain（拦/校验）/
//! spec-scan（依赖提取）。
//!
//! 确定性核心：拦 / 写后校验不依赖 LLM（spec-domain SpecEngine + tree-sitter 依赖提取），
//! 因此可用 MockLlmClient 确定性测试（见 tests/ 与 mock.rs）。
//!
//! 模块结构（2026-08-23 分包，lib.rs 纯门面）：
//! - config.rs：HarnessConfig + ExemptMode（含 Ask 交互审批回调）
//! - event.rs：Event / ContextEntry / Report + A2 序列化
//! - action.rs：Action + parse_action
//! - teach.rs：教（规范库查询注入）
//! - check.rs：拦 / 写后校验（确定性，零 LLM）
//! - runner.rs：主循环（事件流 / 令牌流式）
//! - session.rs：A3 会话 JSONL
//! - converge.rs：A4 写后 gap 分析

pub mod mock;

mod action;
mod check;
mod config;
mod converge;
mod event;
mod runner;
mod session;
mod teach;

// ---- re-export（保持向后兼容：外部消费方零改动） ----

pub use action::Action;
pub use check::check_write;
pub use config::{ExemptMode, HarnessConfig};
pub use converge::converge;
pub use event::{event_to_json, write_events, ContextEntry, Event, Report};
pub use runner::{run_harness, run_harness_stream_tokens, run_harness_stream_tokens_prior, run_harness_streaming, run_harness_with};
pub use session::{last_user_prompt, save_session};
