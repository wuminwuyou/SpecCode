//! spec-llm — 内核·基础设施：LLM 接入（可配置适配器）
//!
//! 分层校验中纯语义规则（SEMANTIC）按需触发 LLM；结构逆向（LLM 反映实际架构，§9）也经此适配器。
//! 模型可配置（自定义 URL + Key / 内网开源）。DeepSeek 兼容 OpenAI Chat Completions API。
//!
//! 对应技术设计 1.2「LLM API」+ 2.3 LLM 接入。

/// LLM 配置（用户付费、可自定义端点）
#[derive(Debug, Clone)]
pub struct LlmConfig {
    /// Chat Completions 端点（含 /chat/completions）
    pub endpoint: String,
    pub api_key: Option<String>,
    pub model: String,
    pub max_tokens: u32,
    pub temperature: f64,
}

impl Default for LlmConfig {
    fn default() -> Self {
        Self {
            endpoint: "https://api.deepseek.com/v1/chat/completions".to_string(),
            api_key: std::env::var("DEEPSEEK_API_KEY").ok(),
            model: "deepseek-v4-flash".to_string(),
            max_tokens: 32000,
            temperature: 0.1,
        }
    }
}

/// LLM 调用适配器接口（依赖反转：内核只依赖 trait，具体客户端可替换）
pub trait LlmClient {
    /// 发起一次对话补全（system + user），返回模型输出文本
    fn complete(&self, system: &str, user: &str) -> anyhow::Result<String>;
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
        let body = serde_json::json!({
            "model": self.config.model,
            "messages": [
                {"role": "system", "content": system},
                {"role": "user", "content": user},
            ],
            "max_tokens": self.config.max_tokens,
            "temperature": self.config.temperature,
        });
        let mut req = ureq::post(&self.config.endpoint);
        if let Some(key) = &self.config.api_key {
            req = req.set("Authorization", &format!("Bearer {}", key));
        }
        let resp = req.send_json(body).map_err(|e| anyhow::anyhow!("LLM 请求失败: {}", e))?;
        let json: serde_json::Value = resp.into_json().map_err(|e| anyhow::anyhow!("LLM 响应解析失败: {}", e))?;
        let content = json
            .pointer("/choices/0/message/content")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("LLM 响应缺少 choices[0].message.content: {}", json))?;
        Ok(content.to_string())
    }
}
