//! A3 会话 JSONL（--session / --resume）。

use crate::event::Report;

/// 保存会话：上下文（system + 每轮 user/assistant）为 JSONL。
pub fn save_session(report: &Report, path: &str) -> anyhow::Result<()> {
    let mut lines = Vec::new();
    for c in &report.context {
        lines.push(serde_json::json!({"role": c.role, "content": c.content}).to_string());
    }
    std::fs::write(path, lines.join("\n"))?;
    Ok(())
}

/// 读取会话最后一个 user prompt（resume 断点）。
pub fn last_user_prompt(path: &str) -> anyhow::Result<Option<String>> {
    let raw = std::fs::read_to_string(path)?;
    let mut last = None;
    for line in raw.lines() {
        if line.trim().is_empty() { continue; }
        let v: serde_json::Value = serde_json::from_str(line)?;
        if v.get("role").and_then(|r| r.as_str()) == Some("user") {
            last = v.get("content").and_then(|c| c.as_str()).map(|s| s.to_string());
        }
    }
    Ok(last)
}
