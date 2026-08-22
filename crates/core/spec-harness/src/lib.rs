//! spec-harness — Agent 约束 Harness（基础版）
//!
//! 最小 agent loop（Pi 骨架模式借鉴）：教（阶段2 规约库查询注入）→ 拦（阶段3/4
//! beforeToolCall 确定性校验）→ 写后校验（afterToolCall）→ 报告。
//! 复用：spec-llm（LLM，可注入 Mock 供测试）/ spec-library（教检索）/ spec-domain（拦/校验）/
//! spec-scan（依赖提取）。
//!
//! 确定性核心：拦 / 写后校验不依赖 LLM（spec-domain SpecEngine + tree-sitter 依赖提取），
//! 因此可用 MockLlmClient 确定性测试（见 tests/ 与 mock.rs）。

pub mod mock;

use regex::Regex;
use rusqlite::Connection;
use spec_domain::arch::{load_arch_with_exemptions, ArchModel};
use spec_domain::codecheck::{check_imports, CodeViolation};
use spec_llm::LlmClient;
use spec_library::config::QueryConfig;
use spec_library::retrieve::retrieve as lib_retrieve;
use spec_scan::scan::extract_deps;
use std::path::Path;

// ---------- 配置 / 事件 / 报告 ----------

#[derive(Debug, Clone)]
pub struct HarnessConfig {
    pub max_turns: usize,
    pub library_path: Option<String>,
    pub arch_path: Option<String>,
    pub max_teach: usize,
    pub dry_run: bool,          // true = 不实际写磁盘（测试用）
    pub project_root: Option<String>, // 写路径防逃逸（工具自约束）
    pub knowledge_threshold: usize,  // 计划门禁：制定 plan 前累计知识命中阈值（教 + query 工具）
}

impl Default for HarnessConfig {
    fn default() -> Self {
        HarnessConfig {
            max_turns: 6,
            library_path: None,
            arch_path: None,
            max_teach: 5,
            dry_run: false,
            project_root: None,
            knowledge_threshold: 1,
        }
    }
}

#[derive(Debug)]
pub enum Event {
    Teach { query: String, specs: Vec<String> },
    Query { query: String, hits: usize, cards: Vec<String> },
    PlanBlock { feedback: String }, // 知识门禁拦截（先研究后实现）
    Plan { content: String },
    Block { path: String, violations: Vec<CodeViolation>, feedback: String },
    Write { path: String, violations: Vec<CodeViolation> },
    Done { summary: String },
}

#[derive(Debug, Clone)]
pub struct ContextEntry {
    pub role: &'static str, // system | user | assistant
    pub content: String,
}

#[derive(Debug, Default)]
pub struct Report {
    pub events: Vec<Event>,
    pub turns: usize,
    pub blocked: usize,
    pub written: usize,
    pub teach_count: usize,
    pub plan_accepted: bool,
    pub knowledge_hits: usize, // 教命中 + query 工具命中
    pub elapsed_ms: u128,      // 任务完成耗时（含 LLM 往返，因模型而异）
    pub context: Vec<ContextEntry>, // 完整注入上下文（供外部 token 工具统一计算）
}

// ---------- LLM 动作协议 ----------

#[derive(Debug)]
pub enum Action {
    Write { path: String, content: String },
    Query { query: String },
    Plan { content: String },
    Done { summary: String },
    None,
}

fn parse_action(text: &str) -> Action {
    let trimmed = text.trim().trim_start_matches("```json").trim_start_matches("```").trim_end_matches("```").trim();
    let v: serde_json::Value = match serde_json::from_str(trimmed) {
        Ok(v) => v,
        Err(_) => return Action::None,
    };
    let tool = v.get("tool").and_then(|t| t.as_str()).unwrap_or("");
    match tool {
        "write" => {
            let path = v.get("path").and_then(|p| p.as_str()).unwrap_or("").to_string();
            let content = v.get("content").and_then(|c| c.as_str()).unwrap_or("").to_string();
            if path.is_empty() { return Action::None; }
            Action::Write { path, content }
        }
        "query" => {
            let query = v.get("query").and_then(|q| q.as_str()).unwrap_or("").to_string();
            if query.is_empty() { return Action::None; }
            Action::Query { query }
        }
        "plan" => {
            let content = v.get("content").and_then(|c| c.as_str()).unwrap_or("").to_string();
            Action::Plan { content }
        }
        "done" => {
            let summary = v.get("summary").and_then(|s| s.as_str()).unwrap_or("").to_string();
            Action::Done { summary }
        }
        _ => Action::None,
    }
}

// ---------- 教（阶段2：规约库查询注入） ----------

fn teach(conn: &Connection, task: &str, max_teach: usize) -> (Vec<String>, String) {
    let (hits, _missing, _clarify) = lib_retrieve(conn, task, &QueryConfig::default()).unwrap_or_default();
    let cards: Vec<String> = hits
        .iter()
        .take(max_teach)
        .map(|h| {
            format!(
                "- [{}] {} · {}",
                h.id,
                h.dimension.as_deref().unwrap_or("∅"),
                h.name
            )
        })
        .collect();
    let block = if cards.is_empty() {
        "(no matching spec in library - if constraints unclear, ask the user; do not assume)".to_string()
    } else {
        cards.join("\n")
    };
    (cards, block)
}

// ---------- 拦 / 写后校验（阶段3/4：确定性，零 LLM） ----------

fn lang_of(path: &str) -> &str {
    let ext = Path::new(path).extension().and_then(|e| e.to_str()).unwrap_or("");
    match ext {
        "java" => "java",
        "rs" => "rust",
        "ts" | "tsx" => "ts",
        "py" => "py",
        "go" => "go",
        "cs" => "cs",
        _ => "java",
    }
}

fn extract_package(content: &str, lang: &str) -> Option<String> {
    if lang != "java" {
        return None;
    }
    let re = Regex::new(r"(?m)^package\s+([\w.]+)\s*;").unwrap();
    re.captures(content)
        .and_then(|c| c.get(1).map(|m| m.as_str().to_string()))
}

/// 计划门禁 / 工具自约束：写路径是否在项目根内（防逃逸）。
fn path_in_root(project_root: &Option<String>, path: &str) -> bool {
    let Some(root) = project_root else { return true };
    let root_p = Path::new(root);
    let path_p = Path::new(path);
    path_p.starts_with(root_p)
}

/// beforeToolCall / afterToolCall 共用判定：拟写内容的依赖 → 跨模块 → GLOBAL DENY。
pub fn check_write(arch: &Option<ArchModel>, path: &str, content: &str) -> Vec<CodeViolation> {
    let Some(arch) = arch else { return vec![]; };
    let lang = lang_of(path);
    let imports = extract_deps(content, lang);
    let package_hint = extract_package(content, lang);
    check_imports(arch, path, package_hint.as_deref(), &imports)
}

/// 拦截反馈三要素（Pi beforeToolCall 启示，2026-08-20）：
/// ① 声明是约束拦截（重试相同写不放行）② 依据 rule_ref ③ remedy 允许的下一步。
fn block_feedback(path: &str, violations: &[CodeViolation]) -> String {
    let mut s = String::from(
        "🚫 Constraint block (not a tool error; retrying the same write will not pass)\nRules:\n",
    );
    for v in violations {
        s.push_str(&format!(
            "  - rule_id: {} · from {} → to {} · {}\n",
            v.rule_id, v.from, v.to, v.message
        ));
    }
    s.push_str(&format!(
        "Allowed next: adjust the write to {} to comply, or request an architect exemption (agent cannot self-exempt).\n",
        path
    ));
    s
}

// ---------- 主循环 ----------

pub fn run_harness(client: &dyn LlmClient, cfg: &HarnessConfig, task: &str) -> Report {
    let mut report = Report::default();
    let t0 = std::time::Instant::now();

    let arch: Option<ArchModel> = cfg
        .arch_path
        .as_ref()
        .and_then(|p| load_arch_with_exemptions(Path::new(p)).ok());
    let lib: Option<Connection> = cfg
        .library_path
        .as_ref()
        .and_then(|p| Connection::open(p).ok());

    // 阶段2 教：规约库查询注入（英文提示词压缩 token）
    let mut system = String::from(
        "You are the SpecCode constraint agent. Follow project specs; every write is validated deterministically.\n\
         Output JSON actions:\n\
         {\"tool\":\"query\",\"query\":\"...\"}  query spec library (acquire enough knowledge before planning)\n\
         {\"tool\":\"plan\",\"content\":\"...\"}  make a plan (knowledge gate: blocked if insufficient)\n\
         {\"tool\":\"write\",\"path\":\"...\",\"content\":\"...\"}  write a file\n\
         {\"tool\":\"done\",\"summary\":\"...\"}  finish\n",
    );
    if let Some(conn) = &lib {
        let (cards, block) = teach(conn, task, cfg.max_teach);
        report.teach_count = cards.len();
        report.knowledge_hits = cards.len(); // 教命中计入知识
        report.events.push(Event::Teach { query: task.to_string(), specs: cards });
        system.push_str("\n## Project specs (teach)\n");
        system.push_str(&block);
        system.push('\n');
    }
    report.context.push(ContextEntry { role: "system", content: system.clone() });
    let mut user = task.to_string();

    loop {
        if report.turns >= cfg.max_turns {
            break;
        }
        report.turns += 1;
        report.context.push(ContextEntry { role: "user", content: user.clone() });
        let resp = match client.complete(&system, &user) {
            Ok(r) => r,
            Err(e) => {
                user = format!("LLM call failed, retry: {}", e);
                continue;
            }
        };
        report.context.push(ContextEntry { role: "assistant", content: resp.clone() });
        match parse_action(&resp) {
            Action::Write { path, content } => {
                // 计划门禁 / 工具自约束：写路径必须在项目根内（防逃逸）
                if !path_in_root(&cfg.project_root, &path) {
                    report.blocked += 1;
                    let feedback = format!(
                        "🚫 Path outside project root (tool self-constraint, not a tool error): {} not under project root.\nAllowed next: write within the project.",
                        path
                    );
                    report.events.push(Event::Block {
                        path,
                        violations: Vec::new(),
                        feedback: feedback.clone(),
                    });
                    user = feedback;
                    continue;
                }
                let violations = check_write(&arch, &path, &content);
                if !violations.is_empty() {
                    report.blocked += 1;
                    let feedback = block_feedback(&path, &violations);
                    report.events.push(Event::Block { path, violations, feedback: feedback.clone() });
                    user = feedback;
                } else {
                    report.written += 1;
                    if !cfg.dry_run {
                        if let Some(parent) = Path::new(&path).parent() {
                            let _ = std::fs::create_dir_all(parent);
                        }
                        let _ = std::fs::write(&path, &content);
                    }
                    // afterToolCall 写后校验：写后重跑（结果重校验防绕过）
                    let after = check_write(&arch, &path, &content);
                    report.events.push(Event::Write { path: path.clone(), violations: after.clone() });
                    user = if after.is_empty() {
                        format!("File {} written, post-write validation passed. Continue or {{\"tool\":\"done\"}}.", path)
                    } else {
                        format!("File {} written but post-write validation found {} violations; fix:\n{}", path, after.len(), block_feedback(&path, &after))
                    };
                }
            }
            Action::Query { query } => {
                // 查规约库（agentic 按需检索，(a) 方向）→ 卡片喂回 + 计入知识
                let mut cards: Vec<String> = Vec::new();
                let mut feedback = String::new();
                if let Some(conn) = &lib {
                    let (hits, _missing, _clarify) =
                        lib_retrieve(conn, &query, &QueryConfig::default()).unwrap_or_default();
                    let hit_count = hits.len();
                    cards = hits
                        .iter()
                        .take(cfg.max_teach)
                        .map(|h| {
                            format!(
                                "- [{}] {} · {}",
                                h.id,
                                h.dimension.as_deref().unwrap_or("∅"),
                                h.name
                            )
                        })
                        .collect();
                    report.knowledge_hits += hit_count;
                    if cards.is_empty() {
                        feedback = format!(
                            "Query '{}' returned no specs - try more precise domain terms (don't assume; explore first).",
                            query
                        );
                    } else {
                        feedback = format!(
                            "Query '{}' returned {} specs:\n{}\nKnowledge acquired; you may now make a plan.",
                            query,
                            hit_count,
                            cards.join("\n")
                        );
                    }
                } else {
                    feedback = "Spec library not configured (--library); cannot query. Plan directly or finish.".to_string();
                }
                report.events.push(Event::Query { query, hits: cards.len(), cards: cards.clone() });
                user = feedback;
            }
            Action::Plan { content } => {
                // 计划门禁（知识门禁，阶段3）：制定 plan 前必须获取足够知识（教 + query 命中）
                if report.knowledge_hits < cfg.knowledge_threshold {
                    report.blocked += 1;
                    let feedback = format!(
                        "🚫 Plan gate (research before implement, not a tool error): must acquire enough knowledge before planning.\n\
                         Current knowledge hits {} < threshold {}.\nAllowed next: call {{\"tool\":\"query\",\"query\":\"...\"}} first, then plan.",
                        report.knowledge_hits, cfg.knowledge_threshold
                    );
                    report.events.push(Event::PlanBlock { feedback: feedback.clone() });
                    user = feedback;
                } else {
                    report.plan_accepted = true;
                    report.events.push(Event::Plan { content: content.clone() });
                    user = format!(
                        "Plan accepted (knowledge gate passed, {} hits). Now implement per plan (write).",
                        report.knowledge_hits
                    );
                }
            }
            Action::Done { summary } => {
                report.events.push(Event::Done { summary });
                break;
            }
            Action::None => {
                user = "Cannot parse action; output one of the JSON actions above.".to_string();
            }
        }
    }
    report.elapsed_ms = t0.elapsed().as_millis();
    report
}
