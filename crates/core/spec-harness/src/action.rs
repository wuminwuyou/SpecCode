//! LLM 动作协议：模型输出的 JSON action → 结构化 Action。
//! 对应系统提示词中的工具动作（query/read/plan/bash/write/exempt/answer/done）。

/// 模型输出的结构化动作。
#[derive(Debug)]
pub enum Action {
    Write { path: String, content: String },
    Query { query: String },
    Read { id: String },        // 核查询：按条目 id 精确取 body（模型按壳选择性精读）
    Plan { content: String },
    Bash { command: String },   // 受限 shell 执行（project_root 沙箱 + deny-list + 超时）
    Exempt { path: String, reason: String },
    Answer { content: String }, // 问答任务：直接综合回答（不进入 plan/write）
    Done { summary: String },
    None,
}

/// 解析模型输出为动作序列（CC 式单轮多 action）。
/// 支持三种形式：
/// - 单个对象 `{"tool":"read",...}` → 1 个
/// - 数组 `[{"tool":"read","id":"A"},{"tool":"read","id":"B"}]` → 多个
/// - 散文 + 多个分开对象 `prose\n{"tool":"read","id":"A"}\n{"tool":"read","id":"B"}` → 多个（全部提取）
pub(crate) fn parse_actions(text: &str) -> Vec<Action> {
    let trimmed = text.trim().trim_start_matches("```json").trim_start_matches("```").trim_end_matches("```").trim();
    // 整体就是合法 JSON（对象或数组）
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(trimmed) {
        if let Some(arr) = v.as_array() {
            let actions: Vec<Action> = arr.iter().map(parse_one_action).collect();
            return if actions.is_empty() { vec![Action::None] } else { actions };
        }
        // 单个对象：有效动作直接返回；非动作 JSON（无 tool 字段）→ 提取常见回答字段兜底
        let action = parse_one_action(&v);
        if !matches!(action, Action::None) {
            return vec![action];
        }
        if let Some(content) = json_answer_content(&v) {
            return vec![Action::Answer { content }];
        }
        return vec![Action::None];
    }
    // 散文 + JSON 容错：提取所有平衡 JSON 对象/数组，逐个解析（模型可能输出多个分开的 read）。
    // 只保留「有效」动作——散文里偶尔混入的 JSON 碎片（markdown 花括号等）解析成 None，
    // 不能挡住散文兜底。
    let valid: Vec<Action> = extract_all_json(trimmed)
        .iter()
        .filter_map(|s| serde_json::from_str::<serde_json::Value>(s).ok())
        .flat_map(|v| {
            if let Some(arr) = v.as_array() {
                arr.iter().map(parse_one_action).collect::<Vec<_>>()
            } else {
                vec![parse_one_action(&v)]
            }
        })
        .filter(|a| !matches!(a, Action::None))
        .collect();
    if !valid.is_empty() {
        return valid;
    }
    // 纯散文兜底：模型可能直接输出自然语言回答（不走 JSON 协议）。
    // 无任何有效动作且正文 ≥30 字符 → 视为 Answer（否则被拒绝会空转、run 不终止）。
    let content = trimmed.to_string();
    if content.chars().count() >= 30 {
        return vec![Action::Answer { content }];
    }
    vec![Action::None]
}

/// 兼容入口：取首个动作（单 action 场景/测试用）。
pub(crate) fn parse_action(text: &str) -> Action {
    parse_actions(text).into_iter().next().unwrap_or(Action::None)
}

/// 非动作 JSON 对象 → 提取常见回答字段（answer/content/summary/text/reply）。
/// json_object 模式下模型可能直接输出 `{"answer":"..."}` 等非 tool 结构。
fn json_answer_content(v: &serde_json::Value) -> Option<String> {
    if !v.is_object() {
        return None;
    }
    for key in ["answer", "content", "summary", "text", "reply"] {
        if let Some(s) = v.get(key).and_then(|x| x.as_str()) {
            let s = s.trim();
            if s.chars().count() >= 30 {
                return Some(s.to_string());
            }
        }
    }
    None
}

/// 单个 JSON 对象 → Action（按 tool 字段分发）。
fn parse_one_action(v: &serde_json::Value) -> Action {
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
        "read" => {
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string();
            if id.is_empty() { return Action::None; }
            Action::Read { id }
        }
        "plan" => {
            let content = v.get("content").and_then(|c| c.as_str()).unwrap_or("").to_string();
            Action::Plan { content }
        }
        "bash" => {
            let command = v.get("command").and_then(|c| c.as_str()).unwrap_or("").to_string();
            if command.is_empty() { return Action::None; }
            Action::Bash { command }
        }
        "exempt" => {
            let path = v.get("path").and_then(|p| p.as_str()).unwrap_or("").to_string();
            let reason = v.get("reason").and_then(|r| r.as_str()).unwrap_or("").to_string();
            if path.is_empty() { return Action::None; }
            Action::Exempt { path, reason }
        }
        "answer" => {
            let content = v.get("content").and_then(|c| c.as_str()).unwrap_or("").to_string();
            if content.is_empty() { return Action::None; }
            Action::Answer { content }
        }
        "done" => {
            let summary = v.get("summary").and_then(|s| s.as_str()).unwrap_or("").to_string();
            Action::Done { summary }
        }
        _ => Action::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prose_then_json_extracts_answer() {
        // 模型先写散文再输出 answer action——整体非 JSON，需提取 JSON 部分
        let resp = "好的，该项目的技术路线如下：客户端 React Native，端侧 TFLite。\n{\"tool\":\"answer\",\"content\":\"技术路线是...\"}";
        let actions = parse_actions(resp);
        assert_eq!(actions.len(), 1, "应提取出 1 个动作");
        match &actions[0] {
            Action::Answer { content } => assert_eq!(content, "技术路线是..."),
            other => panic!("应为 Answer，实际 {:?}", other),
        }
    }

    #[test]
    fn array_batch_parses_all() {
        let resp = r#"[{"tool":"read","id":"doc:A:s1"},{"tool":"read","id":"doc:B:s2"}]"#;
        let actions = parse_actions(resp);
        assert_eq!(actions.len(), 2);
        assert!(matches!(&actions[0], Action::Read { id } if id == "doc:A:s1"));
        assert!(matches!(&actions[1], Action::Read { id } if id == "doc:B:s2"));
    }

    #[test]
    fn prose_with_multiple_separate_jsons_executes_all() {
        // 模型写散文后附 3 个【分开的】read 对象（非数组）——之前只取第一个，其余静默丢失
        let resp = "我需要这些内容。\n{\"tool\":\"read\",\"id\":\"doc:A:s1\"}\n{\"tool\":\"read\",\"id\":\"doc:B:s2\"}\n{\"tool\":\"read\",\"id\":\"doc:C:s3\"}";
        let actions = parse_actions(resp);
        assert_eq!(actions.len(), 3, "应执行全部 3 个 read，实际 {:?}", actions.len());
        assert!(matches!(&actions[0], Action::Read { id } if id == "doc:A:s1"));
        assert!(matches!(&actions[1], Action::Read { id } if id == "doc:B:s2"));
        assert!(matches!(&actions[2], Action::Read { id } if id == "doc:C:s3"));
    }

    #[test]
    fn pure_prose_becomes_answer() {
        // 模型直接输出自然语言回答（非 JSON）→ 兜底为 Answer，避免被拒空转
        let resp = "这个项目是 **SmartPose**，一款基于端侧摄像头实时人体姿态识别的姿势指导应用，核心功能包括实时骨架跟踪与姿势纠正。";
        let actions = parse_actions(resp);
        assert_eq!(actions.len(), 1);
        match &actions[0] {
            Action::Answer { content } => assert!(content.contains("SmartPose")),
            other => panic!("应为 Answer，实际 {:?}", other),
        }
    }

    #[test]
    fn prose_with_json_fragment_still_falls_back_to_answer() {
        // 散文答案里混入 JSON 碎片（markdown 花括号/无效 JSON）→ 不能挡住散文兜底
        let resp = "这是答案：接口返回 {\\\"code\\\":200} 这样的 JSON，但这不是动作。完整回答内容。";
        let actions = parse_actions(resp);
        assert_eq!(actions.len(), 1);
        match &actions[0] {
            Action::Answer { content } => assert!(content.contains("这是答案")),
            other => panic!("应为 Answer，实际 {:?}", other),
        }
    }

    #[test]
    fn non_action_json_answer_extracts_content() {
        // json_object 下模型可能输出非 tool 结构 {"answer":"..."} → 提取 answer 字段
        let resp = r#"{"answer":"这个项目是 SmartPose，一款基于端侧摄像头实时人体姿态识别的姿势指导应用。"}"#;
        let actions = parse_actions(resp);
        assert_eq!(actions.len(), 1);
        match &actions[0] {
            Action::Answer { content } => assert!(content.contains("SmartPose")),
            other => panic!("应为 Answer，实际 {:?}", other),
        }
    }

    #[test]
    fn short_prose_returns_none() {
        // 不足 30 字符的散文（如模型输出 "ok"）→ None（可能不是答案）
        let actions = parse_actions("ok");
        assert_eq!(actions.len(), 1);
        assert!(matches!(&actions[0], Action::None));
    }
}

/// 从文本中提取所有平衡的 JSON 对象 `{...}` / 数组 `[...]`（跳过字符串/转义）。
/// 用于「散文 + 多个分开 JSON」响应：模型可能先写自然语言，再附多个 read action。
fn extract_all_json(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'{' || bytes[i] == b'[' {
            let mut depth = 0i32;
            let mut in_str = false;
            let mut esc = false;
            let mut j = i;
            while j < bytes.len() {
                let ch = bytes[j];
                if in_str {
                    if esc {
                        esc = false;
                    } else if ch == b'\\' {
                        esc = true;
                    } else if ch == b'"' {
                        in_str = false;
                    }
                } else {
                    match ch {
                        b'"' => in_str = true,
                        b'{' | b'[' => depth += 1,
                        b'}' | b']' => {
                            depth -= 1;
                            if depth == 0 {
                                out.push(text[i..=j].to_string());
                                i = j; // 从闭合处继续找下一个
                                break;
                            }
                        }
                        _ => {}
                    }
                }
                j += 1;
            }
        }
        i += 1;
    }
    out
}
