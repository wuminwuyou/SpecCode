//! DeepSeek/OpenAI 兼容 SSE 流式解析（按行，data: 单行 JSON）。
//!
//! DeepSeek Chat Completions 流式响应：每个事件一行 `data: {json}` + 空行，
//! 末尾 `data: [DONE]`。`stream_options.include_usage` 时终包带 usage 对象。
//! 纯函数、无 IO，可独立单测。

use crate::TokenUsage;

/// 单行 SSE 数据的解析结果。
#[derive(Debug, Clone, PartialEq)]
pub enum SseData {
    /// choices[0].delta.content 的增量文本（非空）
    Delta(String),
    /// 终包 usage（include_usage 时）
    Usage(TokenUsage),
    /// `data: [DONE]` —— 流结束
    Done,
    /// 空行 / `:注释` / event: / retry: / 未知 / 解析失败——跳过
    Ignored,
}

/// 解析 usage 对象（缺失字段按 0 兜底，与同步路径一致；缓存命中=prompt_cache_hit_tokens）。
fn parse_usage(v: &serde_json::Value) -> TokenUsage {
    TokenUsage {
        prompt_tokens: v.get("prompt_tokens").and_then(|x| x.as_u64()).unwrap_or(0),
        completion_tokens: v.get("completion_tokens").and_then(|x| x.as_u64()).unwrap_or(0),
        total_tokens: v.get("total_tokens").and_then(|x| x.as_u64()).unwrap_or(0),
        cache_hit_tokens: v.get("prompt_cache_hit_tokens").and_then(|x| x.as_u64()).unwrap_or(0),
        cache_miss_tokens: v.get("prompt_cache_miss_tokens").and_then(|x| x.as_u64()).unwrap_or(0),
    }
}

/// 解析一行 SSE 数据。空行/注释/未知行 → Ignored。
pub fn parse_sse_line(line: &str) -> Option<SseData> {
    let line = line.trim();
    if line.is_empty() || line.starts_with(':') {
        return Some(SseData::Ignored);
    }
    let data = line.strip_prefix("data:")?.trim();
    if data == "[DONE]" {
        return Some(SseData::Done);
    }
    let v: serde_json::Value = match serde_json::from_str(data) {
        Ok(v) => v,
        Err(_) => return Some(SseData::Ignored),
    };
    // 终包 usage（优先：带 usage 的行通常 delta 为空）
    if let Some(u) = v.get("usage") {
        if u.is_object() {
            return Some(SseData::Usage(parse_usage(u)));
        }
    }
    // delta 增量
    if let Some(content) = v.pointer("/choices/0/delta/content").and_then(|x| x.as_str()) {
        if !content.is_empty() {
            return Some(SseData::Delta(content.to_string()));
        }
    }
    // 非数据事件（如 role 起始 delta）——跳过
    Some(SseData::Ignored)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_delta() {
        let d = parse_sse_line("data: {\"choices\":[{\"delta\":{\"content\":\"你好\"}}]}").unwrap();
        assert_eq!(d, SseData::Delta("你好".to_string()));
    }

    #[test]
    fn parses_done() {
        assert_eq!(parse_sse_line("data: [DONE]"), Some(SseData::Done));
    }

    #[test]
    fn parses_usage() {
        let d = parse_sse_line(
            "data: {\"usage\":{\"prompt_tokens\":100,\"completion_tokens\":20,\"total_tokens\":120,\
             \"prompt_cache_hit_tokens\":90,\"prompt_cache_miss_tokens\":10}}",
        )
        .unwrap();
        assert_eq!(
            d,
            SseData::Usage(TokenUsage {
                prompt_tokens: 100,
                completion_tokens: 20,
                total_tokens: 120,
                cache_hit_tokens: 90,
                cache_miss_tokens: 10,
            })
        );
    }

    #[test]
    fn ignores_comment_and_empty() {
        assert_eq!(parse_sse_line(""), Some(SseData::Ignored));
        assert_eq!(parse_sse_line(": keep-alive"), Some(SseData::Ignored));
    }

    #[test]
    fn ignores_role_delta() {
        // 起始 delta 只有 role 无 content
        assert_eq!(
            parse_sse_line("data: {\"choices\":[{\"delta\":{\"role\":\"assistant\"}}]}"),
            Some(SseData::Ignored)
        );
    }

    #[test]
    fn crlf_handled_by_bufread() {
        // BufReader::lines() 已剥 \r\n；此处直接测不带 \r 的裸行
        assert_eq!(
            parse_sse_line("data: {\"choices\":[{\"delta\":{\"content\":\"x\"}}]}"),
            Some(SseData::Delta("x".to_string()))
        );
    }

    #[test]
    fn invalid_json_ignored() {
        assert_eq!(parse_sse_line("data: not json"), Some(SseData::Ignored));
    }
}
