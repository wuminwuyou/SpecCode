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
use std::cell::RefCell;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::model::SpecTuiModel;
use crate::msg::{SpecAgentMsg, UiCommand};

/// 流式 Delta 批处理器：把高频逐 token 增量合并成 ~BATCH 一包的块再送模型。
///
/// 动机：charmed 0.2 的渲染器是 `MoveTo(0,0) + Clear(All) + write(view)` 朴素全屏重写，
/// 且事件循环里每条消息都触发重渲染——LLM 逐 token 流式时每 token 一次整屏清屏+重画，
/// 表现为"反复渲染回答 + 高频闪烁"。合并成 ~80ms 一包后渲染次数从"每 token"降到
/// "每 80ms 一次"（~12/s），视觉仍逐字但不再闪。
struct DeltaBatcher {
    buf: String,
    last: Instant,
    tx: mpsc::Sender<bubbletea::Message>,
}

impl DeltaBatcher {
    const BATCH: Duration = Duration::from_millis(80);

    fn new(tx: mpsc::Sender<bubbletea::Message>) -> Self {
        Self {
            buf: String::new(),
            last: Instant::now(),
            tx,
        }
    }

    /// 追加增量；距上次发送 ≥ BATCH 时立即整包送出。
    fn push(&mut self, s: &str) {
        self.buf.push_str(s);
        if Instant::now().duration_since(self.last) >= Self::BATCH {
            self.flush();
            self.last = Instant::now();
        }
    }

    /// 立即送出积压（事件前/收尾时调用，保证顺序：delta 先于其后的 Event）。
    fn flush(&mut self) {
        if !self.buf.is_empty() {
            let _ = self.tx.send(bubbletea::Message::new(
                crate::msg::SpecTuiMsg::Agent(SpecAgentMsg::Delta(std::mem::take(
                    &mut self.buf,
                ))),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delta_batcher_buffers_then_flushes_on_event_boundary() {
        let (tx, rx) = mpsc::channel::<bubbletea::Message>();
        let mut b = DeltaBatcher::new(tx);
        // 重置计时起点，确保两次 push 一定在 80ms 批间隔内（防慢机器误触发自动 flush）
        b.last = Instant::now();
        // 未到 80ms：push 只进缓冲，不发送
        b.push("你");
        b.push("好");
        assert!(rx.try_recv().is_err(), "未到批间隔不应发送");
        // 事件边界 flush：一次整包送出（顺序保证 delta 先于 Event）
        b.flush();
        let msg = rx.try_recv().expect("flush 应发出积压 delta");
        let agent = msg.downcast_ref::<crate::msg::SpecTuiMsg>().expect("应为 SpecTuiMsg");
        match agent {
            crate::msg::SpecTuiMsg::Agent(SpecAgentMsg::Delta(d)) => assert_eq!(d, "你好"),
            other => panic!("应为 Delta，实际 {other:?}"),
        }
        // 空缓冲 flush：不发送
        b.flush();
        assert!(rx.try_recv().is_err(), "空缓冲 flush 不应发送");
    }

    #[test]
    fn diff_ops_only_rewrites_changed_rows() {
        use bubbletea::program::DiffOp;
        // 帧间相同 → 无重绘操作（charmed 渲染跳过的依据是 view==last_view，这里纯逻辑校验）
        assert_eq!(bubbletea::program::diff_ops("a\nb", "a\nb"), vec![]);
        // 仅一行变化 → 只重写该行
        assert_eq!(
            bubbletea::program::diff_ops("a\nb\nc", "a\nB\nc"),
            vec![DiffOp::Write { row: 1, content: "B".into() }]
        );
        // 内容增长 → 只 Write 新增行（流式追加场景）
        assert_eq!(
            bubbletea::program::diff_ops("a\nb", "a\nb\nc\nd"),
            vec![
                DiffOp::Write { row: 2, content: "c".into() },
                DiffOp::Write { row: 3, content: "d".into() },
            ]
        );
        // 内容减少 → Clear 残留行
        assert_eq!(
            bubbletea::program::diff_ops("a\nb\nc\nd", "a\nb"),
            vec![
                DiffOp::Clear { row: 2 },
                DiffOp::Clear { row: 3 },
            ]
        );
        // 首帧（旧为空）→ 全行 Write
        assert_eq!(
            bubbletea::program::diff_ops("", "x\ny"),
            vec![
                DiffOp::Write { row: 0, content: "x".into() },
                DiffOp::Write { row: 1, content: "y".into() },
            ]
        );
    }
}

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
            // 流式增量批处理：合并高频逐 token delta，降渲染频率（防整屏反复重绘闪烁）
            let batcher = RefCell::new(DeltaBatcher::new(driver_input_tx.clone()));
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
                                // 事件前先清积压 delta（顺序：流式尾巴 → 事件）
                                batcher.borrow_mut().flush();
                                let _ = driver_input_tx.send(bubbletea::Message::new(
                                    crate::msg::SpecTuiMsg::Agent(SpecAgentMsg::Event(ev.clone())),
                                ));
                            },
                            &mut |delta: &str| {
                                batcher.borrow_mut().push(delta);
                            },
                            Some(std::mem::take(&mut history)),
                        );
                        // 收尾：清掉最后一次积压的流式尾巴
                        batcher.borrow_mut().flush();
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
