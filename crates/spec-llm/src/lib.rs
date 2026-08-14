//! spec-llm — 内核·基础设施：LLM 接入（可配置适配器）
//!
//! 分层校验中纯语义规则（SEMANTIC）按需触发 LLM；模型可配置（自定义 URL + Key / 内网开源）。
//! 对应技术设计 1.2「LLM API」+ 2.3 LLM 接入。MVP 骨架，实现随 M3 落地。

/// LLM 配置（用户付费、可自定义端点）
#[derive(Debug, Clone)]
pub struct LlmConfig {
    pub endpoint: String,
    pub api_key: Option<String>,
    pub model: String,
}

/// LLM 调用适配器接口（依赖反转）
pub trait LlmClient {
    /// 语义文本校验（输入规则文本 + 上下文，输出判定）
    fn semantic_check(&self, prompt: &str) -> anyhow::Result<String>;
}
