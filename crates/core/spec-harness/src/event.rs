//! 事件 / 上下文 / 报告 + A2 事件序列化。
//! Agent 运行过程的事件模型：教/查询/核读/计划/拦/豁免/写/回答/完成。

use serde_json::json;

use spec_domain::codecheck::CodeViolation;

/// Agent 运行事件（A2 事件流：前端/终端消费）。
/// Clone：TUI 跨线程送事件需要。
#[derive(Debug, Clone)]
pub enum Event {
    Teach { query: String, specs: Vec<String> },
    Query { query: String, hits: usize, cards: Vec<String> },
    Read { id: String, body: String }, // 核查询：条目精确 body（模型选择性精读）
    PlanBlock { feedback: String }, // 知识门禁拦截（先研究后实现）
    Plan { content: String },
    Block { path: String, violations: Vec<CodeViolation>, feedback: String },
    Exempt { path: String, approved: bool, reason: String },
    Write { path: String, violations: Vec<CodeViolation> },
    Bash { command: String, output: String, exit_code: i32 }, // 受限 shell 执行（输出/exit code 喂回模型）
    Answer { content: String },     // 问答任务：直接回答（不进入 plan/write）
    Done { summary: String },
}

/// 上下文条目（会话 JSONL / 外部 token 工具）。
#[derive(Debug, Clone)]
pub struct ContextEntry {
    pub role: &'static str, // system | user | assistant
    pub content: String,
}

/// Agent 运行报告。
#[derive(Debug, Default)]
pub struct Report {
    pub events: Vec<Event>,
    pub turns: usize,
    pub blocked: usize,
    pub written: usize,
    pub teach_count: usize,
    pub plan_accepted: bool,
    pub plan_path: Option<String>, // 被接受的 plan 落盘路径（spec-kit 式，{project_root}/.speccode/tasks/<feature>/plan.md）
    pub knowledge_hits: usize, // 教命中 + query 工具命中
    pub research_calls: usize, // 主动检索计数（query/read 工具调用）——计划门禁"主动研究证据"
    pub bash_calls: usize,     // bash 工具调用计数
    pub exempt_count: usize,   // 批准的豁免数
    pub exemptions: Vec<(String, String)>, // 运行时豁免 (from_comp, to_comp)
    pub written_files: Vec<(String, String)>, // 写入的文件 (path, content)（A4 converge 用）
    pub elapsed_ms: u128,      // 任务完成耗时（含 LLM 往返，因模型而异）
    pub context: Vec<ContextEntry>, // 完整注入上下文（供外部 token 工具统一计算）
    pub token_usage: Vec<spec_llm::TokenUsage>, // 每步 LLM 调用的 token 用量（输入/输出，来自模型 API）
    pub token_total: spec_llm::TokenUsage,      // 累计 token 用量
    pub turn_context_chars: Vec<usize>, // 每轮发给 LLM 的历史纯文本字符数（= 单轮上下文窗口文本占用）
    pub turn_context_bytes: Vec<usize>, // 每轮历史 UTF-8 字节数（= 单轮真实负载，RAG 式 KB 指标）
}

/// 违规 → JSON（供事件序列化）。
pub(crate) fn viol_to_json(v: &CodeViolation) -> serde_json::Value {
    json!({
        "rule_id": v.rule_id, "from": v.from, "to": v.to,
        "from_comp": v.from_comp, "to_comp": v.to_comp,
        "from_file": v.from_file, "import": v.import, "message": v.message,
        "severity": v.severity,
    })
}

/// Event → JSON（A2 事件流，供 IDE/前端/终端消费）。
pub fn event_to_json(e: &Event) -> serde_json::Value {
    match e {
        Event::Teach { query, specs } => json!({"type": "teach", "query": query, "specs": specs}),
        Event::Query { query, hits, cards } => json!({"type": "query", "query": query, "hits": hits, "cards": cards}),
        Event::PlanBlock { feedback } => json!({"type": "plan_block", "feedback": feedback}),
        Event::Plan { content } => json!({"type": "plan", "content": content}),
        Event::Block { path, violations, feedback } => {
            let vs: Vec<serde_json::Value> = violations.iter().map(viol_to_json).collect();
            json!({"type": "block", "path": path, "violations": vs, "feedback": feedback})
        }
        Event::Exempt { path, approved, reason } => {
            json!({"type": "exempt", "path": path, "approved": approved, "reason": reason})
        }
        Event::Write { path, violations } => {
            let vs: Vec<serde_json::Value> = violations.iter().map(viol_to_json).collect();
            json!({"type": "write", "path": path, "violations": vs})
        }
        Event::Read { id, body } => json!({"type": "read", "id": id, "body": body}),
        Event::Bash { command, output, exit_code } => {
            json!({"type": "bash", "command": command, "output": output, "exit_code": exit_code})
        }
        Event::Answer { content } => json!({"type": "answer", "content": content}),
        Event::Done { summary } => json!({"type": "done", "summary": summary}),
    }
}

/// A2：事件流 JSONL（`--events <file>`）。
pub fn write_events(report: &Report, path: &str) -> anyhow::Result<()> {
    let mut lines = Vec::new();
    for e in &report.events {
        lines.push(serde_json::to_string(&event_to_json(e))?);
    }
    std::fs::write(path, lines.join("\n"))?;
    Ok(())
}
