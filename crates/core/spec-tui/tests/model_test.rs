//! SpecTuiModel 状态机测试（charmed-bubbletea ProgramSimulator 驱动，无真实终端）。

use bubbletea::simulator::ProgramSimulator;
use bubbletea::{KeyType, Message};
use spec_harness::Event;
use std::sync::mpsc;

use spec_tui::model::{Entry, SpecTuiModel, UiState};
use spec_tui::msg::{SpecAgentMsg, SpecTuiMsg, UiCommand};
use spec_tui::palette::FtuiPalette;

fn make_model(submit_tx: mpsc::Sender<UiCommand>) -> SpecTuiModel {
    SpecTuiModel::new()
        .with_submit_channel(submit_tx)
        .with_palette(FtuiPalette::default())
}

#[test]
fn streaming_deltas_accumulate() {
    let (submit_tx, _submit_rx) = mpsc::channel();
    let model = make_model(submit_tx);
    let mut sim = ProgramSimulator::new(model);
    sim.init();
    sim.send(Message::new(SpecTuiMsg::Agent(SpecAgentMsg::Delta("你好".into()))));
    sim.send(Message::new(SpecTuiMsg::Agent(SpecAgentMsg::Delta("世界".into()))));
    sim.run_until_empty();
    assert_eq!(sim.model().streaming, "你好世界");
}

#[test]
fn answer_event_flushes_streaming_and_renders() {
    let (submit_tx, _submit_rx) = mpsc::channel();
    let model = make_model(submit_tx);
    let mut sim = ProgramSimulator::new(model);
    sim.init();
    sim.send(Message::new(SpecTuiMsg::Agent(SpecAgentMsg::Delta(
        "产品愿景：".into(),
    ))));
    sim.send(Message::new(SpecTuiMsg::Agent(SpecAgentMsg::Event(
        Event::Answer {
            content: "智能姿势指导".into(),
        },
    ))));
    sim.run_until_empty();
    assert!(sim.model().streaming.is_empty(), "streaming 应被 flush");
    let last = sim.model().entries.last().unwrap();
    match last {
        Entry::Assistant(t) => assert!(t.contains("智能姿势指导")),
        _ => panic!("应渲染 Assistant 条目"),
    }
}

#[test]
fn prose_answer_does_not_double_render() {
    // 散文直出回答（去掉 json_object 后 Agent 可能的输出形态）：流式散文 + 同内容 answer 事件
    // （prose fallback）→ 只渲染一次，不重复推第二次（防双重显示）
    let (submit_tx, _submit_rx) = mpsc::channel();
    let model = make_model(submit_tx);
    let mut sim = ProgramSimulator::new(model);
    sim.init();
    let answer = "SmartPose 的 AI 核心是端侧轻量级姿态估计模型（MobileNetV3 + Lite-HRNet），不是大模型 LLM。";
    sim.send(Message::new(SpecTuiMsg::Agent(SpecAgentMsg::Delta(answer.into()))));
    sim.send(Message::new(SpecTuiMsg::Agent(SpecAgentMsg::Event(Event::Answer {
        content: answer.into(),
    }))));
    sim.run_until_empty();
    assert!(sim.model().streaming.is_empty(), "streaming 应被 flush");
    let assistants: Vec<&Entry> = sim
        .model()
        .entries
        .iter()
        .filter(|e| matches!(e, Entry::Assistant(_)))
        .collect();
    assert_eq!(assistants.len(), 1, "散文回答不应双渲染，实际 {} 条", assistants.len());
    match assistants[0] {
        Entry::Assistant(t) => assert!(t.contains("姿态估计模型")),
        _ => panic!("应渲染 Assistant 条目"),
    }
}

#[test]
fn block_event_renders_red_card() {
    let (submit_tx, _submit_rx) = mpsc::channel();
    let model = make_model(submit_tx);
    let mut sim = ProgramSimulator::new(model);
    sim.init();
    sim.send(Message::new(SpecTuiMsg::Agent(SpecAgentMsg::Event(
        Event::Block {
            path: "src/a.rs".into(),
            violations: vec![],
            feedback: "GLOBAL DENY".into(),
        },
    ))));
    sim.run_until_empty();
    let last = sim.model().entries.last().unwrap();
    match last {
        Entry::Block { path, .. } => assert_eq!(path, "src/a.rs"),
        _ => panic!("应渲染 Block 红卡"),
    }
}

#[test]
fn approval_modal_blocks_until_y() {
    let (submit_tx, _submit_rx) = mpsc::channel();
    let (answer_tx, answer_rx) = mpsc::channel();
    let model = SpecTuiModel::new()
        .with_approval_answer_tx(answer_tx)
        .with_submit_channel(submit_tx)
        .with_palette(FtuiPalette::default());
    let mut sim = ProgramSimulator::new(model);
    sim.init();
    // 触发审批请求
    sim.send(Message::new(SpecTuiMsg::Agent(SpecAgentMsg::ApprovalRequest {
        path: "src/a.rs".into(),
        reason: "domain→infra".into(),
    })));
    sim.run_until_empty();
    assert_eq!(
        sim.model().state,
        UiState::AskApproval {
            path: "src/a.rs".into(),
            reason: "domain→infra".into()
        }
    );
    // 按 y → 发 answer_tx
    sim.sim_key('y');
    sim.run_until_empty();
    assert_eq!(sim.model().state, UiState::Working);
    assert_eq!(answer_rx.try_recv(), Ok(true));
}

#[test]
fn approval_n_rejects() {
    let (submit_tx, _submit_rx) = mpsc::channel();
    let (answer_tx, answer_rx) = mpsc::channel();
    let model = SpecTuiModel::new()
        .with_approval_answer_tx(answer_tx)
        .with_submit_channel(submit_tx)
        .with_palette(FtuiPalette::default());
    let mut sim = ProgramSimulator::new(model);
    sim.init();
    sim.send(Message::new(SpecTuiMsg::Agent(SpecAgentMsg::ApprovalRequest {
        path: "x".into(),
        reason: "r".into(),
    })));
    sim.run_until_empty();
    sim.sim_key('n');
    sim.run_until_empty();
    assert_eq!(answer_rx.try_recv(), Ok(false));
}

#[test]
fn typing_and_enter_submits() {
    let (submit_tx, submit_rx) = mpsc::channel();
    let model = make_model(submit_tx);
    let mut sim = ProgramSimulator::new(model);
    sim.init();
    // 输入字符
    for c in "任务".chars() {
        sim.sim_key(c);
    }
    sim.sim_key_type(KeyType::Enter);
    sim.run_until_empty();
    let cmd = submit_rx.try_recv().expect("应收到 Prompt");
    match cmd {
        UiCommand::Prompt(t) => assert_eq!(t, "任务"),
        _ => panic!("应收到 Prompt"),
    }
    assert_eq!(sim.model().state, UiState::Working);
}

#[test]
fn ctrl_c_quits() {
    let (submit_tx, _submit_rx) = mpsc::channel();
    let model = make_model(submit_tx);
    let mut sim = ProgramSimulator::new(model);
    sim.init();
    sim.sim_key_type(KeyType::CtrlC);
    sim.run_until_empty();
    assert!(sim.model().pending_quit, "ctrl+c 应标记退出");
}

#[test]
fn json_action_delta_not_shown_as_text() {
    let (submit_tx, _submit_rx) = mpsc::channel();
    let model = make_model(submit_tx);
    let mut sim = ProgramSimulator::new(model);
    sim.init();
    // 模型输出 JSON 动作 delta
    sim.send(Message::new(SpecTuiMsg::Agent(SpecAgentMsg::Delta(
        "{\"tool\":\"query\",\"query\":\"x\"}".into(),
    ))));
    sim.run_until_empty();
    assert!(sim.model().streaming.is_empty(), "JSON 动作不应进入 streaming");
    // 非动作正文正常累积
    sim.send(Message::new(SpecTuiMsg::Agent(SpecAgentMsg::Delta(
        "回答文本".into(),
    ))));
    sim.run_until_empty();
    assert_eq!(sim.model().streaming, "回答文本");
}

#[test]
fn scroll_moves_view_with_wrapped_content() {
    let (submit_tx, _submit_rx) = mpsc::channel();
    let model = make_model(submit_tx);
    let mut sim = ProgramSimulator::new(model);
    sim.init();
    // 长回答：多行超宽 → 触发自动换行 + 内容超一屏需要滚动
    let long: String = (0..30)
        .map(|i| {
            format!(
                "技术路线第{}条：React Native + TypeScript 客户端，端侧 TFLite 推理，云端 Java Spring Boot。",
                i
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    sim.send(Message::new(SpecTuiMsg::Agent(SpecAgentMsg::Event(
        Event::Answer { content: long },
    ))));
    sim.run_until_empty();
    let bottom = sim.last_view().unwrap().to_string();
    // PgUp 应滚动内容（scroll_from_tail 增加）
    sim.sim_key_type(KeyType::PgUp);
    sim.run_until_empty();
    assert!(sim.model().scroll_from_tail > 0, "scroll_from_tail 应增加");
    let scrolled = sim.last_view().unwrap().to_string();
    assert_ne!(bottom, scrolled, "滚动后视图应变化（内容上移）");
}

#[test]
fn read_event_renders_read_card() {
    let (submit_tx, _submit_rx) = mpsc::channel();
    let model = make_model(submit_tx);
    let mut sim = ProgramSimulator::new(model);
    sim.init();
    sim.send(Message::new(SpecTuiMsg::Agent(SpecAgentMsg::Event(
        Event::Read {
            id: "doc:X:s1".into(),
            body: "这是规约正文内容".into(),
        },
    ))));
    sim.run_until_empty();
    let last = sim.model().entries.last().unwrap();
    match last {
        Entry::Read { id, body } => {
            assert_eq!(id, "doc:X:s1");
            assert!(body.contains("规约正文"));
        }
        _ => panic!("应渲染 Read 卡片"),
    }
}

#[test]
fn large_message_burst_all_processed() {
    // 高负载回归：批量读产生大批 Event，charmed 消息队列必须全部处理不丢
    // （旧 ftui immediate-mode 正是这种高负载下 tick 停、消息排队不处理的冻结场景）
    let (submit_tx, _submit_rx) = mpsc::channel();
    let model = make_model(submit_tx);
    let mut sim = ProgramSimulator::new(model);
    sim.init();
    for i in 0..300 {
        sim.send(Message::new(SpecTuiMsg::Agent(SpecAgentMsg::Event(
            Event::Read {
                id: format!("doc:X:s{i}"),
                body: format!("正文{i}"),
            },
        ))));
    }
    let processed = sim.run_until_empty();
    assert_eq!(processed, 300, "300 条消息应全部被处理");
    assert_eq!(sim.model().entries.len(), 300, "每条 Read 事件都应生成转录条目");
}

#[test]
fn report_updates_stats() {
    let (submit_tx, _submit_rx) = mpsc::channel();
    let model = make_model(submit_tx);
    let mut sim = ProgramSimulator::new(model);
    sim.init();
    let mut report = spec_harness::Report::default();
    report.turns = 3;
    report.blocked = 1;
    report.written = 2;
    report.token_total = spec_llm::TokenUsage {
        prompt_tokens: 100,
        completion_tokens: 50,
        total_tokens: 150,
        cache_hit_tokens: 60,
        cache_miss_tokens: 40,
    };
    sim.send(Message::new(SpecTuiMsg::Agent(SpecAgentMsg::Report(
        Box::new(report),
    ))));
    sim.run_until_empty();
    assert_eq!(sim.model().turns, 3);
    assert_eq!(sim.model().blocked, 1);
    assert_eq!(sim.model().written, 2);
    assert_eq!(sim.model().token_usage.total_tokens, 150);
    assert_eq!(sim.model().state, UiState::Idle);
    assert!(sim.model().input_active);
}
