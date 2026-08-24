//! spec-tui — SpecCode 终端外壳（类 Claude Code 形态，charmed-bubbletea Elm 架构）。
//!
//! 架构：harness 跑在独立 driver 线程（同步阻塞不变），事件/令牌/审批经
//! `Message::new(SpecTuiMsg::Agent(..))` 送进 charmed Program 的 input channel
//! （`with_input_receiver`），模型 update 逐个处理，view 渲染整屏文本。
//! 根治 ftui immediate-mode 高负载冻结（tick 停、消息不处理）。
//!
//! 模块：
//! - msg.rs：消息枚举
//! - model.rs：SpecTuiModel（charmed Model：init/update/view）
//! - view.rs：渲染（ANSI 文本字符串：header/body/status/input/footer + 审批横幅）
//! - palette.rs：调色板（ANSI 24-bit）
//! - log.rs：会话日志（TUI 所有输出同时落盘，取日志复制完整输出）
//! - tty.rs：Windows console mode 修复（QuickEdit 恢复鼠标选中复制）

pub mod log;
pub mod model;
pub mod msg;
pub mod palette;
pub mod tty;
pub mod view;

use spec_harness::{run_harness_stream_tokens_prior, ContextEntry, Event, ExemptMode, HarnessConfig};
use spec_llm::LlmClient;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};

use crate::model::SpecTuiModel;
use crate::msg::{SpecAgentMsg, UiCommand};

/// 运行 TUI（可被集成测试用 MockLlmClient 驱动）。
/// `log`：会话日志（None = 不落盘）；所有 TUI 输出会同时写入该日志。
pub fn run_tui(
    client: Box<dyn LlmClient + Send>,
    cfg: HarnessConfig,
    initial_task: Option<String>,
    log: Option<crate::log::TuiLog>,
) -> anyhow::Result<()> {
    // 修复经典 conhost 下 raw-mode 无法鼠标选中复制（强制 QuickEdit）。
    // 在 charmed 会话启动（enable_raw_mode）之前设置——raw mode 只清 3 个输入位，
    // QuickEdit/扩展标志会被保留。
    crate::tty::restore_quick_edit();
    if let Some(l) = &log {
        l.session_separator();
    }
    let (submit_tx, submit_rx) = mpsc::channel::<UiCommand>();
    let (answer_tx, answer_rx) = mpsc::channel::<bool>();
    // Receiver 非 Sync：Arc<Mutex<..>> 包一层让 Ask 闭包可跨线程共享
    let answer_rx = Arc::new(Mutex::new(answer_rx));
    // 向 charmed 事件循环注入消息的通道：driver/审批回调用它发 Agent 消息
    let (input_tx, input_rx) = mpsc::channel::<bubbletea::Message>();

    // 审批回调：harness 线程发 ApprovalRequest 进 charmed 事件循环后阻塞等 y/n
    let ask_tx = input_tx.clone();
    let ask = ExemptMode::Ask(Arc::new(move |path: &str, reason: &str| -> bool {
        let _ = ask_tx.send(bubbletea::Message::new(
            crate::msg::SpecTuiMsg::Agent(SpecAgentMsg::ApprovalRequest {
                path: path.into(),
                reason: reason.into(),
            }),
        ));
        answer_rx
            .lock()
            .ok()
            .and_then(|rx| rx.recv().ok())
            .unwrap_or(false)
    }));

    // driver 线程：阻塞跑 harness，事件/令牌/报告经 input_tx 送 model。
    // 多轮对话：history 累积每轮 report.context，跨任务传给下一轮（Agent 记住之前对话）。
    let driver_input_tx = input_tx.clone();
    let driver = std::thread::Builder::new()
        .name("spec-tui-driver".into())
        .spawn(move || {
            let mut history: Vec<ContextEntry> = Vec::new();
            loop {
                match submit_rx.try_recv() {
                    Ok(UiCommand::Prompt(task)) => {
                        let mut cfg = cfg.clone();
                        cfg.exempt_mode = ask.clone();
                        let report = run_harness_stream_tokens_prior(
                            client.as_ref(),
                            &cfg,
                            &task,
                            &mut |ev: &Event| {
                                let _ = driver_input_tx.send(bubbletea::Message::new(
                                    crate::msg::SpecTuiMsg::Agent(SpecAgentMsg::Event(ev.clone())),
                                ));
                            },
                            &mut |delta: &str| {
                                let _ = driver_input_tx.send(bubbletea::Message::new(
                                    crate::msg::SpecTuiMsg::Agent(SpecAgentMsg::Delta(
                                        delta.to_string(),
                                    )),
                                ));
                            },
                            Some(std::mem::take(&mut history)),
                        );
                        // 累积本轮上下文供下一轮（保留 user/assistant 历史）
                        history = report.context.clone();
                        let _ = driver_input_tx.send(bubbletea::Message::new(
                            crate::msg::SpecTuiMsg::Agent(SpecAgentMsg::Report(Box::new(report))),
                        ));
                    }
                    Ok(UiCommand::Quit) => break,
                    Err(mpsc::TryRecvError::Empty) => {
                        std::thread::sleep(std::time::Duration::from_millis(50))
                    }
                    Err(mpsc::TryRecvError::Disconnected) => break,
                }
            }
        })?;

    let model = SpecTuiModel::new()
        .with_approval_answer_tx(answer_tx)
        .with_submit_channel(submit_tx.clone())
        .with_palette(palette::FtuiPalette::default())
        .with_log_maybe(log)
        .with_initial_task(initial_task);

    // charmed Program：不用 alt-screen（无 ?1049h）、不开 mouse capture
    // → 终端原生处理 scrollback / 鼠标选中复制 / 滚轮。
    // with_input_receiver 把 driver/审批消息转发进事件循环（std mpsc）。
    let program = bubbletea::Program::new(model).with_input_receiver(input_rx);
    let model = program.run()?;
    // 退出兜底：未 flush 的流式尾巴（Ctrl+C 中断时）也写进日志，避免丢输出
    if let Some(log) = &model.log {
        if !model.streaming.is_empty() {
            log.write_line(&format!("Agent:(中断) {}", model.streaming));
        }
    }
    // 通知 driver 退出（submit_tx 模型还持有一份，channel 不会自动断）
    let _ = submit_tx.send(UiCommand::Quit);
    let _ = driver.join();
    Ok(())
}
