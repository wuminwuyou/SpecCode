//! run_tui 端到端冒烟：MockLlmClient 驱动，验证整链路（事件/流式/报告）不崩。
//! 注意：run_tui 会进入真实终端循环，这里不真正 run——只验证架构可组装。
//! （ftui App::fullscreen 在无终端时无法运行，故本测试仅编译期冒烟 + 通道联通性验证。）

use spec_harness::{HarnessConfig, run_harness_stream_tokens};
use spec_harness::mock::MockLlmClient;
use std::sync::mpsc;

#[test]
fn harness_stream_tokens_pipes_events_and_deltas() {
    // Mock 走 stream_complete_messages 默认回退（一次性 on_delta）
    let mock = MockLlmClient::new(vec![
        r#"{"tool":"query","query":"任务"}"#.to_string(),
        r#"{"tool":"answer","content":"回答内容"}"#.to_string(),
    ]);
    let cfg = HarnessConfig {
        dry_run: true,
        ..HarnessConfig::default()
    };
    let (agent_tx, agent_rx) = mpsc::channel();
    let report = run_harness_stream_tokens(
        &mock,
        &cfg,
        "测试任务",
        &mut |ev| {
            let _ = agent_tx.send(format!("event:{:?}", ev));
        },
        &mut |delta| {
            let _ = agent_tx.send(format!("delta:{}", delta));
        },
    );
    // 报告应有 Answer 事件（mock 第二个响应）
    assert!(
        report.events.iter().any(|e| matches!(e, spec_harness::Event::Answer { .. })),
        "mock answer 应产生 Answer 事件"
    );
    // 通道收到事件 + 令牌
    let mut got_event = false;
    let mut got_delta = false;
    while let Ok(msg) = agent_rx.try_recv() {
        if msg.starts_with("event:") {
            got_event = true;
        }
        if msg.starts_with("delta:") {
            got_delta = true;
        }
    }
    assert!(got_event, "应收到事件");
    assert!(got_delta, "应收到令牌增量");
}
