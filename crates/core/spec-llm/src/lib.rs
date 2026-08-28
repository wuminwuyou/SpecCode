//! spec-llm — 内核·基础设施：LLM 接入（可配置适配器）
//!
//! 分层校验中纯语义规则（SEMANTIC）按需触发 LLM；结构逆向（LLM 反映实际架构，§9）也经此适配器。
//! 模型可配置（自定义 URL + Key / 内网开源）。DeepSeek 兼容 OpenAI Chat Completions API。
//!
//! 对应技术设计 1.2「LLM API」+ 2.3 LLM 接入。

pub mod sse;

use std::io::BufRead;

/// LLM 配置（用户付费、可自定义端点）
#[derive(Debug, Clone)]
pub struct LlmConfig {
    /// Chat Completions 端点（含 /chat/completions）
    pub endpoint: String,
    pub api_key: Option<String>,
    pub model: String,
    pub max_tokens: u32,
    pub temperature: f64,
    /// 是否强制 `response_format: json_object`。建库/严格结构化场景用；
    /// **Agent 问答循环关掉**——长回答/原样引用多行规范正文（代码块/流程图）塞进 JSON 字符串
    /// 会被 DeepSeek 的 json_object 流式路径截断（字符串中途断、空白填充，正文丢失）。
    /// 默认 false（宽松）：工具调用靠 prompt 约束 JSON，最终回答允许散文直出。
    pub force_json: bool,
}

impl Default for LlmConfig {
    /// 从 spec-config.yaml `agent` 节构造（**Agent 强模型**，如 deepseek-v4-flash；key 从 key_env 环境变量读）。
    /// 规范库建库微模型（glm-4-flash）走 spec-config `llm` 节，两者分离。
    /// 配置文件缺失/非法 → 内建默认（仍读环境变量 key）。
    fn default() -> Self {
        let sc = spec_config::SpecConfig::load().unwrap_or_default();
        let agent = &sc.agent;
        Self {
            endpoint: agent.endpoint.clone(),
            api_key: agent.api_key(),
            model: agent.model.clone(),
            max_tokens: agent.max_tokens,
            temperature: agent.temperature,
            force_json: false, // Agent 循环默认宽松（防 json_object 截断长回答）
        }
    }
}

/// 一条对话消息（role: system | user | assistant）
#[derive(Debug, Clone)]
pub struct ChatMsg {
    pub role: String,
    pub content: String,
}

/// 单次 LLM 调用的 token 用量（来自模型 API 的 usage 字段；未知为 0）
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TokenUsage {
    pub prompt_tokens: u64,     // 输入（含完整历史上下文）
    pub completion_tokens: u64, // 输出
    pub total_tokens: u64,
    /// 输入中**命中前缀缓存**的部分（DeepSeek prompt_cache_hit_tokens，价 ~1/10）
    pub cache_hit_tokens: u64,
    /// 输入中未命中缓存（全价）的部分（prompt_cache_miss_tokens）
    pub cache_miss_tokens: u64,
}

impl TokenUsage {
    pub fn accumulate(&mut self, o: &TokenUsage) {
        self.prompt_tokens += o.prompt_tokens;
        self.completion_tokens += o.completion_tokens;
        self.total_tokens += o.total_tokens;
        self.cache_hit_tokens += o.cache_hit_tokens;
        self.cache_miss_tokens += o.cache_miss_tokens;
    }

    /// 缓存命中率 = hit/(hit+miss)；无命中/未解析（都为 0）→ 0.0
    pub fn hit_rate(&self) -> f64 {
        let total = self.cache_hit_tokens + self.cache_miss_tokens;
        if total == 0 {
            0.0
        } else {
            self.cache_hit_tokens as f64 / total as f64
        }
    }
}

/// LLM 调用适配器接口（依赖反转：内核只依赖 trait，具体客户端可替换）
pub trait LlmClient {
    /// 发起一次对话补全（system + user），返回模型输出文本
    fn complete(&self, system: &str, user: &str) -> anyhow::Result<String>;

    /// 多轮对话：传完整历史（system + 各轮 user/assistant），返回模型输出。
    /// 默认实现回退单轮（取最后 user 消息），具体客户端可覆写发送全部历史。
    fn complete_messages(&self, messages: &[ChatMsg]) -> anyhow::Result<String> {
        let system = messages
            .iter()
            .find(|m| m.role == "system")
            .map(|m| m.content.as_str())
            .unwrap_or("");
        let user = messages
            .iter()
            .rev()
            .find(|m| m.role == "user")
            .map(|m| m.content.as_str())
            .unwrap_or("");
        self.complete(system, user)
    }

    /// 多轮对话 + 返回 token 用量（输入/输出，来自模型 API usage 字段）。
    /// 默认实现回退 complete_messages（usage 未知 = 0）；DeepSeek 覆写解析真实 usage。
    fn complete_messages_usage(&self, messages: &[ChatMsg]) -> anyhow::Result<(String, TokenUsage)> {
        let content = self.complete_messages(messages)?;
        Ok((content, TokenUsage::default()))
    }

    /// 令牌级流式：on_delta 逐 delta 回调（TUI 逐字渲染用），返回累计全文 + token 用量。
    /// 默认实现回退 complete_messages_usage，一次性 on_delta 全量文本；具体客户端可覆写真流式。
    fn stream_complete_messages(
        &self,
        messages: &[ChatMsg],
        on_delta: &mut dyn FnMut(&str),
    ) -> anyhow::Result<(String, TokenUsage)> {
        let (content, usage) = self.complete_messages_usage(messages)?;
        on_delta(&content);
        Ok((content, usage))
    }
}

/// DeepSeek（OpenAI 兼容）HTTP 客户端
#[derive(Debug, Clone)]
pub struct DeepSeekClient {
    pub config: LlmConfig,
}

impl DeepSeekClient {
    pub fn new(config: LlmConfig) -> Self {
        Self { config }
    }
}

impl LlmClient for DeepSeekClient {
    fn complete(&self, system: &str, user: &str) -> anyhow::Result<String> {
        let msgs = vec![
            ChatMsg { role: "system".into(), content: system.into() },
            ChatMsg { role: "user".into(), content: user.into() },
        ];
        self.complete_messages(&msgs)
    }

    /// 完整历史多轮对话（harness 用：保留原始任务 + 各轮 query 反馈/助手回复，模型才「记得」上下文）
    fn complete_messages(&self, messages: &[ChatMsg]) -> anyhow::Result<String> {
        self.complete_messages_usage(messages).map(|(c, _)| c)
    }

    /// 多轮对话 + 真实 token 用量（解析 OpenAI 兼容 usage 字段）
    fn complete_messages_usage(&self, messages: &[ChatMsg]) -> anyhow::Result<(String, TokenUsage)> {
        let mut body = serde_json::json!({
            "model": self.config.model,
            "messages": messages
                .iter()
                .map(|m| serde_json::json!({"role": m.role, "content": m.content}))
                .collect::<Vec<_>>(),
            "max_tokens": self.config.max_tokens,
            "temperature": self.config.temperature,
        });
        // 仅建库/严格结构化场景强制 JSON（force_json）；Agent 问答默认宽松——
        // 长回答/多行正文进 JSON 字符串会被 json_object 截断（见 LlmConfig.force_json 注释）
        if self.config.force_json {
            body["response_format"] = serde_json::json!({ "type": "json_object" });
        }
        // 硬超时（默认 120s）：LLM 不可达/超时 → 快速失败，不让 Agent 面板挂死
        let agent = ureq::AgentBuilder::new()
            .timeout(std::time::Duration::from_secs(120))
            .build();
        let mut req = agent.post(&self.config.endpoint);
        if let Some(key) = &self.config.api_key {
            req = req.set("Authorization", &format!("Bearer {}", key));
        }
        let resp = req.send_json(body).map_err(|e| anyhow::anyhow!("LLM 请求失败: {}", e))?;
        let json: serde_json::Value = resp.into_json().map_err(|e| anyhow::anyhow!("LLM 响应解析失败: {}", e))?;
        let content = json
            .pointer("/choices/0/message/content")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("LLM 响应缺少 choices[0].message.content: {}", json))?;
        // token 用量（DeepSeek/OpenAI usage 字段；缓存命中=prompt_cache_hit_tokens，价 ~1/10）
        let usage = TokenUsage {
            prompt_tokens: json.pointer("/usage/prompt_tokens").and_then(|v| v.as_u64()).unwrap_or(0),
            completion_tokens: json.pointer("/usage/completion_tokens").and_then(|v| v.as_u64()).unwrap_or(0),
            total_tokens: json.pointer("/usage/total_tokens").and_then(|v| v.as_u64()).unwrap_or(0),
            cache_hit_tokens: json.pointer("/usage/prompt_cache_hit_tokens").and_then(|v| v.as_u64()).unwrap_or(0),
            cache_miss_tokens: json.pointer("/usage/prompt_cache_miss_tokens").and_then(|v| v.as_u64()).unwrap_or(0),
        };
        Ok((content.to_string(), usage))
    }

    /// 令牌级流式：stream: true + SSE 逐行解析，on_delta 逐增量回调。
    fn stream_complete_messages(
        &self,
        messages: &[ChatMsg],
        on_delta: &mut dyn FnMut(&str),
    ) -> anyhow::Result<(String, TokenUsage)> {
        let mut body = serde_json::json!({
            "model": self.config.model,
            "messages": messages
                .iter()
                .map(|m| serde_json::json!({"role": m.role, "content": m.content}))
                .collect::<Vec<_>>(),
            "max_tokens": self.config.max_tokens,
            "temperature": self.config.temperature,
            "stream": true,
            "stream_options": { "include_usage": true }, // DeepSeek 终包带 usage
        });
        // 仅建库/严格结构化场景强制 JSON（force_json）；Agent 问答默认宽松——
        // 长回答/多行正文进 JSON 字符串会被 json_object 截断（见 LlmConfig.force_json 注释）
        if self.config.force_json {
            body["response_format"] = serde_json::json!({ "type": "json_object" });
        }
        // 流式用 timeout_read（keepalive 长流），不能用单一 timeout()（会掐断长流）
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(std::time::Duration::from_secs(15))
            .timeout_read(std::time::Duration::from_secs(180))
            .build();
        let mut req = agent.post(&self.config.endpoint);
        if let Some(key) = &self.config.api_key {
            req = req.set("Authorization", &format!("Bearer {}", key));
        }
        let resp = req.send_json(body).map_err(|e| anyhow::anyhow!("LLM 请求失败: {}", e))?;
        let mut full = String::new();
        let mut usage = TokenUsage::default();
        for line in std::io::BufReader::new(resp.into_reader()).lines() {
            let line = line.map_err(|e| anyhow::anyhow!("SSE 读取失败: {}", e))?;
            match crate::sse::parse_sse_line(&line) {
                Some(crate::sse::SseData::Delta(d)) => {
                    full.push_str(&d);
                    on_delta(&d);
                }
                Some(crate::sse::SseData::Usage(u)) => usage = u,
                Some(crate::sse::SseData::Done) => break,
                _ => {}
            }
        }
        Ok((full, usage))
    }
}
