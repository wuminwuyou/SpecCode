//! spec-harness 确定性机制测试（MockLlmClient，零真实 LLM 成本、可复现）。
//! 验证 拦 / 教 / 写后校验 / 计划门禁 / 放行 / 反馈回路 / 0-命中教 逐机制生效。

use spec_harness::mock::MockLlmClient;
use spec_harness::{run_harness, run_harness_with, Event, HarnessConfig};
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
    assert!(sys.contains("库导航"), "system prompt 应含薄索引导航");
    assert!(sys.contains("薄索引"), "薄索引应有标题说明");
}

#[test]
fn t_read_id_without_doc_prefix_tolerated() {
    // 模型 read 时省略 doc: 前缀（query 壳返回 doc:spec:s1，模型常写成 spec:s1）——
    // entry_body 需容错，否则空读烧掉检索轮次（2026-08-23 日志复现：连续 3 次空读）
    let (db, _g) = temp_library_big("技术路线");
    let read_no_prefix = r#"{"tool":"read","id":"spec:s1"}"#.to_string();
    let mock = MockLlmClient::new(vec![read_no_prefix, done()]);
    let mut c = cfg(false);
    c.library_path = Some(db);
    c.max_turns = 3;
    let r = run_harness(&mock, &c, "技术路线是什么");
    let read = r.events.iter().find_map(|e| match e {
        Event::Read { body, .. } => Some(body.clone()),
        _ => None,
    });
    let body = read.unwrap_or_default();
    assert!(!body.is_empty(), "省略 doc: 前缀的 read 也应返回正文，实际 body={:?}", &body[..body.len().min(40)]);
    assert!(body.contains("约束"), "应读到章节正文");
    // 渐进式读取：read 应附带关联壳（父文档 + 兄弟节），供模型导航深入读
    assert!(body.contains("## Related (shells)"), "read 应附关联壳");
    assert!(body.contains("doc:spec"), "关联壳应含所属文档");
}

#[test]
fn t_read_parent_section_aggregates_children() {
    // 「超阈值细分」：单节 body >512 token 被切分为子节 doc:spec:s1.1/s1.2，
    // 父节 doc:spec:s1 body 变为空——read 父节 id 应递归聚合子节正文（不空读烧轮次）。
    // 2026-08-23 日志复现：doc:Cloud-Backend-Microservices:s1 / :s4 均为此类空读。
    let n = TMP_COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("spec_harness_lib_split_{}_{}", std::process::id(), n));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let md = dir.join("spec.md");
    let fill = "规约正文内容，用于测试超阈值细分子节聚合。".repeat(45); // ~19 CJK token ×45 ≈ 855 > 512
    std::fs::write(&md, format!("# 测试规约 - 拆分\n\n## 1. 大节\n{fill}\n")).unwrap();
    let db = dir.join("library.db");
    let db_s = db.to_string_lossy().into_owned();
    let _ = spec_library::build::run_build(&dir, &spec_library::build::BuildConfig::default(), &dir);

    let mock = MockLlmClient::new(vec![r#"{"tool":"read","id":"spec:s1"}"#.to_string(), done()]);
    let mut c = cfg(false);
    c.library_path = Some(db_s);
    c.max_turns = 3;
    let r = run_harness(&mock, &c, "拆分的内容");
    let read = r.events.iter().find_map(|e| match e {
        Event::Read { body, .. } => Some(body.clone()),
        _ => None,
    });
    let body = read.unwrap_or_default();
    assert!(!body.is_empty(), "父节 read 应递归聚合子节正文，实际空");
    assert!(body.contains("规约正文内容"), "应含子节正文");
}

/// 多章节库：每节 ~200 token（≤512 不拆分），文档总 ~800 token（>512 不合并）
/// → section 行 `doc:spec:sN` 存在于 DB（模拟真实规约库）。
fn temp_library_big(topic: &str) -> (String, tempdir_guard) {
    let n = TMP_COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("spec_harness_lib_big_{}_{}", std::process::id(), n));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let md = dir.join("spec.md");
    let fill = "规约正文内容，用于测试检索与精读。"; // 18 字/token
    let section = |title: &str, k: usize| {
        format!(
            "## {title}\n必须遵循 {topic} {title} 相关约束。{}\n",
            fill.repeat(k)
        )
    };
    std::fs::write(
        &md,
        format!(
            "# 测试规约 - {topic}\n\n{}\n",
            [section("1. 约束", 12), section("2. 架构", 12), section("3. 数据", 12)].join("\n")
        ),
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

#[test]
fn t_batch_read_array_executes_all_in_one_turn() {
    // CC 式单轮多 read：模型一次输出 JSON 数组 [read A, read B]，harness 一轮执行全部
    let (db, _g) = temp_library_big("技术路线");
    let batch = r#"[{"tool":"read","id":"spec:s1"},{"tool":"read","id":"spec:s2"}]"#.to_string();
    let done_long = r#"{"tool":"done","summary":"该项目的技术路线是完整的多段回答，涵盖客户端框架React Native与TypeScript、端侧AI推理TFLite引擎、云端Java Spring Boot微服务、PostgreSQL数据存储、Kafka中间件以及Kubernetes部署方案，以及可观测性体系。完整多段。"}"#.to_string();
    let mock = MockLlmClient::new(vec![batch, done_long]);
    let mut c = cfg(false);
    c.library_path = Some(db);
    c.max_turns = 4;
    let r = run_harness(&mock, &c, "技术路线");
    let read_ids: Vec<String> = r.events.iter().filter_map(|e| match e {
        Event::Read { id, body } if !body.is_empty() => Some(id.clone()),
        _ => None,
    }).collect();
    assert!(read_ids.contains(&"doc:spec:s1".to_string()), "批量读应执行第一条，实际 {:?}", read_ids);
    assert!(read_ids.contains(&"doc:spec:s2".to_string()), "批量读应执行第二条，实际 {:?}", read_ids);
}

#[test]
fn t_answer_terminates_loop_not_max_turns() {
    // 回归：answer 必须终止循环（重构 bug——finished 没 break 外层，导致空转到 max_turns）
    let answer = r#"{"tool":"answer","content":"该项目的技术路线是完整回答。"}"#.to_string();
    let mock = MockLlmClient::new(vec![answer]);
    let c = cfg(false);
    let r = run_harness(&mock, &c, "技术路线");
    assert_eq!(r.turns, 1, "answer 后应立即结束，不应空转，实际 {} 轮", r.turns);
    assert!(
        r.events.iter().any(|e| matches!(e, spec_harness::Event::Answer { .. })),
        "应有 Answer 事件"
    );
}

#[test]
fn t_prose_multiple_separate_reads_execute_in_one_turn() {
    // 模型写散文 + 3 个【分开的】read 对象（非数组）→ 一轮全部执行（之前只取第一个）
    let (db, _g) = temp_library_big("技术路线");
    let resp = "我需要看这几个节。\n{\"tool\":\"read\",\"id\":\"spec:s1\"}\n{\"tool\":\"read\",\"id\":\"spec:s2\"}\n{\"tool\":\"read\",\"id\":\"spec:s3\"}";
    let done_long = r#"{"tool":"done","summary":"这是完整的多段回答内容，覆盖客户端框架React Native、端侧AI推理TFLite引擎、云端Java Spring Boot微服务、PostgreSQL与Redis数据存储、Kubernetes部署方案以及Prometheus可观测性体系等全部技术要点，内容完整详实覆盖全部六个领域。这是一段非常长的完整回答。"}"#.to_string();
    let mock = MockLlmClient::new(vec![resp.to_string(), done_long]);
    let mut c = cfg(false);
    c.library_path = Some(db);
    c.max_turns = 4;
    let r = run_harness(&mock, &c, "技术路线");
    // 一轮内执行全部 3 个 read（turns=1，随后 done）
    assert_eq!(r.turns, 2, "散文+3读应 1 轮批量 + 1 轮 done，实际 {} 轮", r.turns);
    let read_ids: Vec<String> = r.events.iter().filter_map(|e| match e {
        Event::Read { id, body } if !body.is_empty() => Some(id.clone()),
        _ => None,
    }).collect();
    assert_eq!(read_ids.len(), 3, "应执行全部 3 个 read，实际 {:?}", read_ids);
    assert!(read_ids.contains(&"doc:spec:s1".to_string()));
    assert!(read_ids.contains(&"doc:spec:s2".to_string()));
    assert!(read_ids.contains(&"doc:spec:s3".to_string()));
}

#[test]
fn t_whole_doc_read_strips_low_value_sections() {
    // 读整文档聚合子树时，应剥离低信息密度节（变更记录等），防污染上下文
    let n = TMP_COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("spec_harness_lib_strip_{}_{}", std::process::id(), n));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let md = dir.join("spec.md");
    let fill = "规约正文内容，用于测试低密度节剥离机制是否正常工作。".repeat(15);
    std::fs::write(
        &md,
        format!(
            "# 测试文档\n\n## 1. 功能描述\n{fill}\n\n## 2. 技术实现\n{fill}\n\n## 3. 变更记录\n| 日期 | 版本 | 变更内容 |\n|---|---|---|\n| 2026-08-21 | v1.0 | 创建 |\n"
        ),
    )
    .unwrap();
    let db = dir.join("library.db");
    let db_s = db.to_string_lossy().into_owned();
    let _ = spec_library::build::run_build(&dir, &spec_library::build::BuildConfig::default(), &dir);

    let done_long = r#"{"tool":"done","summary":"完整多段回答内容，覆盖功能描述与技术实现等全部要点，内容完整详实。完整多段回答。"}"#.to_string();
    let mock = MockLlmClient::new(vec![r#"{"tool":"read","id":"spec"}"#.to_string(), done_long]);
    let mut c = cfg(false);
    c.library_path = Some(db_s);
    c.max_turns = 3;
    let r = run_harness(&mock, &c, "功能与技术实现");
    let body = r.events.iter().find_map(|e| match e {
        Event::Read { body, .. } => Some(body.clone()),
        _ => None,
    })
    .unwrap_or_default();
    assert!(body.contains("功能描述"), "应含有效节");
    assert!(body.contains("技术实现"), "应含有效节");
    assert!(!body.contains("变更记录"), "低密度节（变更记录）应被剥离，实际 body 含它");
}

#[test]
fn t_batch_read_capped_at_five() {
    // 单轮批量读上限 5：一次输出 7 个 read，只执行前 5 个，其余跳过并提示
    let (db, _g) = temp_library_big("技术路线");
    let batch = r#"[{"tool":"read","id":"spec:s1"},{"tool":"read","id":"spec:s2"},{"tool":"read","id":"spec:s3"},{"tool":"read","id":"spec:s1"},{"tool":"read","id":"spec:s2"},{"tool":"read","id":"spec:s3"},{"tool":"read","id":"spec:s1"}]"#.to_string();
    let done_long = r#"{"tool":"done","summary":"完整多段回答内容，覆盖客户端框架、端侧AI推理、云端微服务、数据存储、部署方案与可观测性体系等全部技术要点。完整多段。"}"#.to_string();
    let mock = MockLlmClient::new(vec![batch, done_long]);
    let mut c = cfg(false);
    c.library_path = Some(db);
    c.max_turns = 4;
    let r = run_harness(&mock, &c, "技术路线");
    let read_events = r.events.iter().filter(|e| matches!(e, Event::Read { .. })).count();
    assert!(read_events <= 5, "批量读应限制 ≤5 条，实际 {} 条", read_events);
    // 模型应收到跳过的提示
    let ctx_has_hint = r.context.iter().any(|c| c.content.contains("batch limit"));
    assert!(ctx_has_hint, "跳过超限读应反馈 batch limit 提示");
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

// ---------- 阶段 A：豁免审批闭环 / 事件流 / 会话 / converge ----------

const AUTH_PATH: &str = "test/UnibridgeBackend/src/main/java/com/unibridge/backend/domain/auth/NewAuthService.java";

fn exempt_action() -> String {
    format!(r#"{{"tool":"exempt","path":"{}","reason":"历史技术债，限期消化"}}"#, AUTH_PATH)
}

#[test]
fn t12_exempt_approve_then_retry_passes() {
    // A1 豁免审批闭环：违规写 → 请求豁免 → 架构师批准 → 重试放行
    let mock = MockLlmClient::new(vec![violating_write(), exempt_action(), violating_write(), done()]);
    let mut c = cfg(true);
    c.exempt_mode = spec_harness::ExemptMode::Approve;
    c.max_turns = 5;
    let r = run_harness(&mock, &c, "新增 domain 服务");
    assert!(r.blocked >= 1, "第一轮违规应被拦");
    assert_eq!(r.exempt_count, 1, "豁免应批准 1 次，实际 {}", r.exempt_count);
    assert!(r.written >= 1, "豁免后重试应放行");
}

#[test]
fn t13_exempt_reject_still_blocked() {
    // A1 豁免拒绝：仍拦，written=0
    let mock = MockLlmClient::new(vec![violating_write(), exempt_action(), violating_write(), done()]);
    let mut c = cfg(true);
    c.exempt_mode = spec_harness::ExemptMode::Reject;
    c.max_turns = 5;
    let r = run_harness(&mock, &c, "新增 domain 服务");
    assert!(r.blocked >= 2, "豁免拒绝后重试仍应被拦");
    assert_eq!(r.exempt_count, 0, "豁免不应被批准");
    assert_eq!(r.written, 0, "不应有写入");
}

#[test]
fn t14_event_stream_json() {
    // A2 事件流：事件序列 + JSONL 可写
    let (db, _g) = temp_library("规约库");
    let mock = MockLlmClient::new(vec![done()]);
    let mut c = cfg(false);
    c.library_path = Some(db);
    let r = run_harness(&mock, &c, "规约库约束");
    assert!(r.events.len() >= 2, "至少 Teach + Done，实际 {}", r.events.len());
    let ev_path = std::env::temp_dir().join(format!("harness_events_{}.jsonl", TMP_COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst)));
    spec_harness::write_events(&r, ev_path.to_str().unwrap()).unwrap();
    let raw = std::fs::read_to_string(&ev_path).unwrap();
    assert!(raw.contains("\"type\":\"teach\""), "事件流应含 teach");
    assert!(raw.contains("\"type\":\"done\""), "事件流应含 done");
}

#[test]
fn t15_session_save_and_resume() {
    // A3 会话 JSONL：save → last_user_prompt → resume 从断点继续
    let (db, _g) = temp_library("功耗优化");
    let mock = MockLlmClient::new(vec![query("功耗 优化"), plan("实现功耗优化"), done()]);
    let mut c = cfg(false);
    c.library_path = Some(db);
    let r = run_harness(&mock, &c, "我需要做功耗优化，请制定实现计划");
    let sess = std::env::temp_dir().join(format!("harness_session_{}.jsonl", TMP_COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst)));
    spec_harness::save_session(&r, sess.to_str().unwrap()).unwrap();
    let resume_user = spec_harness::last_user_prompt(sess.to_str().unwrap()).unwrap().unwrap();
    // resume：从断点继续，第一轮 user prompt 应为断点（计划接受反馈）
    let mock2 = MockLlmClient::new(vec![done()]);
    let r2 = run_harness_with(&mock2, &c, "我需要做功耗优化，请制定实现计划", Some(&resume_user));
    let first_user = &mock2.user_prompts.borrow()[0];
    assert_eq!(first_user, &resume_user, "resume 应从断点 user prompt 继续");
    assert!(r2.events.iter().any(|e| matches!(e, Event::Done { .. })), "resume 后应完成");
}

#[test]
fn t16_converge_gap_report() {
    // A4 converge：写内容覆盖部分规约关键词 → covered/missing 报告
    let (db, _g) = temp_library("功耗优化");
    let content = r#"{"tool":"write","path":"src/optimize.java","content":"public class Optimize {\n    // 功耗优化实现，参考功耗约束\n    void optimizePower() { /* 功耗 优化 */ }\n}\n"}"#;
    let mock = MockLlmClient::new(vec![content.to_string(), done()]);
    let mut c = cfg(false);
    c.library_path = Some(db);
    c.exempt_mode = spec_harness::ExemptMode::Approve;
    let r = run_harness(&mock, &c, "实现功耗优化");
    assert!(r.written >= 1, "应有写入");
    let (covered, _missing) = spec_harness::converge(&r);
    assert!(!covered.is_empty(), "converge 应报告覆盖的规约关键词");
    // 写内容含「功耗」「优化」→ 教卡片（功耗优化）关键词应被覆盖
    assert!(covered.contains(&"功耗".to_string()), "应覆盖「功耗」");
}
