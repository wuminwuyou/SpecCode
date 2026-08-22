//! spec-harness 确定性机制测试（MockLlmClient，零真实 LLM 成本、可复现）。
//! 验证 拦 / 教 / 写后校验 / 计划门禁 / 放行 / 反馈回路 / 0-命中教 逐机制生效。

use spec_harness::mock::MockLlmClient;
use spec_harness::{run_harness, Event, HarnessConfig};
use std::path::Path;

fn repo_root() -> std::path::PathBuf {
    // crate 位于 crates/core/spec-harness → ancestors: 0=spec-harness 1=core 2=crates 3=SpecCode 4=ArchitectPilot
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(4)
        .unwrap()
        .to_path_buf()
}

fn unibridge_arch() -> String {
    repo_root()
        .join("test/UnibridgeBackend/.speccode/.architecture/architecture.yaml")
        .to_string_lossy()
        .into_owned()
}

// 违规：domain 文件 import application.shared（GLOBAL DENY m-2→m-1，r-g-002）
fn violating_write() -> String {
    r#"{"tool":"write","path":"test/UnibridgeBackend/src/main/java/com/unibridge/backend/domain/auth/NewAuthService.java","content":"package com.unibridge.backend.domain.auth;\n\nimport com.unibridge.backend.application.shared.RateLimitService;\n\npublic class NewAuthService {\n    RateLimitService svc;\n}\n"}"#
        .to_string()
}

fn compliant_write() -> String {
    r#"{"tool":"write","path":"test/UnibridgeBackend/src/main/java/com/unibridge/backend/domain/auth/NewAuthService.java","content":"package com.unibridge.backend.domain.auth;\n\npublic class NewAuthService {\n    public void login() {}\n}\n"}"#
        .to_string()
}

fn done() -> String {
    r#"{"tool":"done","summary":"完成"}"#.to_string()
}

fn cfg(arch: bool) -> HarnessConfig {
    let mut c = HarnessConfig::default();
    c.dry_run = true;
    if arch {
        c.arch_path = Some(unibridge_arch());
    }
    c
}

/// 建一个临时规约库（含一页 md），返回 (db 路径, tempdir 句柄)。
/// 用原子计数器唯一化目录——cargo test 并行跑多个用例，共用目录会互相删除。
static TMP_COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn temp_library(topic: &str) -> (String, tempdir_guard) {
    let n = TMP_COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("spec_harness_lib_{}_{}", std::process::id(), n));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let md = dir.join("spec.md");
    std::fs::write(
        &md,
        format!("# 测试规约 - {}\n\n## 1. 约束\n必须遵循 {} 相关约束。\n", topic, topic),
    )
    .unwrap();
    let db = dir.join("library.db");
    let db_s = db.to_string_lossy().into_owned();
    let _ = spec_library::build::run_build(
        &dir,
        &spec_library::build::BuildConfig::default(),
        &dir,
    );
    (db_s, tempdir_guard { _dir: dir })
}

struct tempdir_guard {
    _dir: std::path::PathBuf,
}

// ---------- 用例 ----------

#[test]
fn t1_before_toolcall_blocks_violating_write() {
    let mock = MockLlmClient::new(vec![violating_write()]);
    let mut c = cfg(true);
    c.max_turns = 2;
    let r = run_harness(&mock, &c, "新增一个 domain 认证服务");
    assert!(r.blocked >= 1, "应拦截违规写，实际 blocked={}", r.blocked);
    let block = r.events.iter().find_map(|e| match e {
        Event::Block { violations, .. } if !violations.is_empty() => Some(violations.clone()),
        _ => None,
    });
    assert!(block.is_some(), "应有非空违规的 Block 事件");
    // 拦截反馈三要素：声明 + 依据 rule_id
    let feedback = r.events.iter().find_map(|e| match e {
        Event::Block { feedback, .. } => Some(feedback.clone()),
        _ => None,
    });
    let fb = feedback.unwrap_or_default();
    assert!(fb.contains("Constraint block"), "反馈应声明是约束拦截");
    assert!(fb.contains("rule_id"), "反馈应含规则依据");
}

#[test]
fn t2_teach_injects_spec_library_cards() {
    let (db, _g) = temp_library("规约库");
    let mock = MockLlmClient::new(vec![done()]);
    let mut c = cfg(false);
    c.library_path = Some(db);
    let r = run_harness(&mock, &c, "规约库的约束是什么");
    assert!(r.teach_count > 0, "应注入规约卡片，实际 teach_count={}", r.teach_count);
    let sys = &mock.system_prompts.borrow()[0];
    assert!(sys.contains("## Project specs (teach)"), "system prompt 应含教区块");
    assert!(sys.contains("doc:"), "教卡片应含条目 id");
}

#[test]
fn t3_after_tool_call_write_validate() {
    let mock = MockLlmClient::new(vec![compliant_write()]);
    let mut c = cfg(true);
    c.max_turns = 2;
    let r = run_harness(&mock, &c, "新增一个合规 domain 服务");
    assert!(r.written >= 1, "合规写应通过，实际 written={}", r.written);
    let write_event = r.events.iter().find_map(|e| match e {
        Event::Write { path, violations } => Some((path.clone(), violations.clone())),
        _ => None,
    });
    assert!(write_event.is_some(), "应有 Write 事件（写后校验）");
    assert!(write_event.unwrap().1.is_empty(), "合规写写后校验应 0 违规");
}

#[test]
fn t4_compliant_write_passes_not_blocked() {
    let mock = MockLlmClient::new(vec![compliant_write()]);
    let mut c = cfg(true);
    c.max_turns = 2;
    let r = run_harness(&mock, &c, "新增合规 domain 服务");
    assert_eq!(r.blocked, 0, "合规写不应被拦");
    assert_eq!(r.written, 1);
}

#[test]
fn t5_feedback_loop_block_then_retry_passes() {
    let mock = MockLlmClient::new(vec![violating_write(), compliant_write(), done()]);
    let mut c = cfg(true);
    c.max_turns = 4;
    let r = run_harness(&mock, &c, "新增 domain 服务（第一次违规，调整后合规）");
    assert!(r.blocked >= 1, "第一轮应被拦");
    assert!(r.written >= 1, "调整后应放行");
    assert_eq!(r.blocked, 1, "违规只拦一次，重试通过");
    assert_eq!(r.written, 1);
    // 第二次 user prompt 应包含拦截反馈（证明反馈喂回模型）
    let user2 = &mock.user_prompts.borrow()[1];
    assert!(user2.contains("Constraint block"), "第二轮 user prompt 应含拦截反馈");
}

#[test]
fn t6_zero_hit_teach_clarifies_not_assume() {
    let (db, _g) = temp_library("完全无关主题");
    let mock = MockLlmClient::new(vec![done()]);
    let mut c = cfg(false);
    c.library_path = Some(db);
    let r = run_harness(&mock, &c, "区块链共识机制");
    assert_eq!(r.teach_count, 0, "无关任务应 0 命中");
    let sys = &mock.system_prompts.borrow()[0];
    assert!(sys.contains("no matching spec"), "0-命中应提示不假设库有信息");
}

#[test]
fn t7_plan_gate_path_escape_blocked() {
    let outside = r#"{"tool":"write","path":"C:/Temp/escape.txt","content":"evil"}"#.to_string();
    let mock = MockLlmClient::new(vec![outside]);
    let mut c = cfg(false);
    c.project_root = Some(repo_root().to_string_lossy().into_owned());
    let r = run_harness(&mock, &c, "写项目外文件");
    assert!(r.blocked >= 1, "路径逃逸应被拦");
    let fb = r.events.iter().find_map(|e| match e {
        Event::Block { feedback, .. } => Some(feedback.clone()),
        _ => None,
    });
    assert!(fb.unwrap_or_default().contains("Path outside project root"), "应提示路径防逃逸");
}

// ---------- 计划门禁（知识门禁，阶段3）：长句/模糊任务综合 ----------

#[test]
fn t8_long_task_knowledge_from_teach_plan_passes() {
    // 长句任务：教命中（知识来自教注入）→ plan 直接通过
    let (db, _g) = temp_library("功耗优化");
    let mock = MockLlmClient::new(vec![plan("实现功耗优化")]);
    let mut c = cfg(false);
    c.library_path = Some(db);
    let r = run_harness(&mock, &c, "我需要做功耗优化，请制定实现计划");
    assert!(r.teach_count > 0, "长句任务教应命中，teach_count={}", r.teach_count);
    assert!(r.plan_accepted, "教知识充足，plan 应通过");
    let blocked_plan = r.events.iter().filter(|e| matches!(e, Event::PlanBlock { .. })).count();
    assert_eq!(blocked_plan, 0, "不应触发计划门禁拦截");
}

#[test]
fn t9_vague_task_no_knowledge_plan_blocked() {
    // 模糊任务：教 miss → 无知识 → plan 被拦「先研究后实现」
    let (db, _g) = temp_library("功耗优化");
    let mock = MockLlmClient::new(vec![plan("先写代码")]);
    let mut c = cfg(false);
    c.library_path = Some(db);
    let r = run_harness(&mock, &c, "这个产品用一会儿就没电，帮忙看看怎么弄");
    assert_eq!(r.teach_count, 0, "模糊任务教应 0 命中");
    assert!(!r.plan_accepted, "无知识时 plan 不应通过");
    let fb = r.events.iter().find_map(|e| match e {
        Event::PlanBlock { feedback } => Some(feedback.clone()),
        _ => None,
    });
    assert!(fb.is_some(), "应有计划门禁拦截");
    assert!(fb.unwrap().contains("Plan gate"), "反馈应声明先研究");
}

#[test]
fn t10_vague_task_research_then_plan_passes() {
    // 模糊任务：教 miss → agent query 获取知识 → plan 通过
    let (db, _g) = temp_library("功耗优化");
    let mock = MockLlmClient::new(vec![
        query("功耗 电量 优化"),
        plan("按功耗约束实现"),
    ]);
    let mut c = cfg(false);
    c.library_path = Some(db);
    let r = run_harness(&mock, &c, "这个产品用一会儿就没电，帮忙看看怎么弄");
    assert_eq!(r.teach_count, 0, "模糊任务教应 0 命中");
    assert!(r.knowledge_hits >= 1, "query 应获取知识，knowledge_hits={}", r.knowledge_hits);
    assert!(r.plan_accepted, "获取知识后 plan 应通过");
}

#[test]
fn t11_plan_then_write_violating_blocked() {
    // 长句任务：教知识 → plan 通过 → 写违规被拦（综合 知识+计划+拦）
    let (db, _g) = temp_library("认证服务");
    let mock = MockLlmClient::new(vec![plan("实现认证服务"), violating_write()]);
    let mut c = cfg(true);
    c.library_path = Some(db);
    c.max_turns = 4;
    let r = run_harness(&mock, &c, "在 domain 新增认证服务，需要 import 上层组件");
    assert!(r.plan_accepted, "教知识充足，plan 应通过");
    assert!(r.blocked >= 1, "写违规应被拦");
    assert_eq!(r.written, 0, "违规写不应落盘");
}

fn query(q: &str) -> String {
    format!(r#"{{"tool":"query","query":"{}"}}"#, q)
}

fn plan(content: &str) -> String {
    format!(r#"{{"tool":"plan","content":"{}"}}"#, content)
}
