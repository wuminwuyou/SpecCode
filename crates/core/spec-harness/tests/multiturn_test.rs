//! 多轮对话上下文：prior 播种验证。

use spec_harness::mock::MockLlmClient;
use spec_harness::{run_harness_stream_tokens_prior, HarnessConfig};

#[test]
fn prior_context_is_injected() {
    let mock = MockLlmClient::new(vec![
        r#"{"tool":"answer","content":"第一轮回答"}"#.to_string(),
        r#"{"tool":"answer","content":"第二轮回答"}"#.to_string(),
    ]);
    let cfg = HarnessConfig::default();
    // 第一轮（无 prior）
    let r1 = run_harness_stream_tokens_prior(&mock, &cfg, "任务1", &mut |_| {}, &mut |_| {}, None);
    assert!(r1.context.iter().any(|c| c.role == "user" && c.content.contains("任务1")));
    // 第二轮（带 r1.context 作 prior）
    let prior = Some(r1.context.clone());
    let r2 = run_harness_stream_tokens_prior(&mock, &cfg, "任务2", &mut |_| {}, &mut |_| {}, prior);
    // 第二轮 context 应包含第一轮的 user/assistant 历史
    let user1 = r2.context.iter().any(|c| c.role == "user" && c.content.contains("任务1"));
    let agent1 = r2.context.iter().any(|c| c.role == "assistant" && c.content.contains("第一轮回答"));
    assert!(user1, "第二轮应含第一轮 user（任务1）");
    assert!(agent1, "第二轮应含第一轮 assistant（第一轮回答）");
    // system 不应重复（prior 过滤了 system）
    let sys_count = r2.context.iter().filter(|c| c.role == "system").count();
    assert_eq!(sys_count, 1, "system 应只有本轮一条");
}
