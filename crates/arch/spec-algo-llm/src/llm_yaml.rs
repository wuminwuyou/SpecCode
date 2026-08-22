//! LLM 输出解析 — Prompt Contract 的 expected output（YAML）反序列化
//!
//! 蓝图硬约束（§9.3）：`l2_modules[].packages` 必须 ∈ 输入包结构，否则拒绝（防幻觉）。
//! 本模块负责把 LLM 返回的 YAML 文本解析为结构化输出；包存在性校验在 recover 组装时做。

use serde::Deserialize;

/// LLM 输出（YAML 反序列化，字段对齐 Prompt Contract expected output）
#[derive(Debug, Clone, Deserialize)]
pub struct LlmOutput {
    pub architecture_type: String,
    #[serde(default)]
    pub reason: String,
    #[serde(default)]
    pub l2_modules: Vec<LlmModule>,
    #[serde(default)]
    pub ambiguous: Vec<LlmAmbiguous>,
}

/// L2 模块（含嵌套 L3 组件）
#[derive(Debug, Clone, Deserialize)]
pub struct LlmModule {
    pub name: String,
    #[serde(default)]
    pub packages: Vec<String>,
    #[serde(default)]
    pub components: Vec<LlmComponent>,
    #[serde(default)]
    pub confidence: f64,
}

/// L3 组件（嵌套在 L2 模块内）
#[derive(Debug, Clone, Deserialize)]
pub struct LlmComponent {
    pub name: String,
    #[serde(default)]
    pub packages: Vec<String>,
}

/// 歧义标记（架构师裁决输入，§9 阶段 3）
#[derive(Debug, Clone, Deserialize)]
pub struct LlmAmbiguous {
    #[serde(default)]
    pub scope: String,
    #[serde(default)]
    pub evidence: String,
    #[serde(default)]
    pub confidence: f64,
}

/// 去除 markdown 代码围栏（```yaml ... ```），保留 YAML 正文
fn strip_fences(raw: &str) -> String {
    let mut s = raw.trim().to_string();
    if s.starts_with("```") {
        if let Some(idx) = s.find('\n') {
            s = s[idx + 1..].to_string();
        } else {
            s.clear();
        }
    }
    if s.ends_with("```") {
        if let Some(idx) = s.rfind("```") {
            s = s[..idx].to_string();
        }
    }
    s
}

/// 解析 LLM 返回文本 → LlmOutput
pub fn parse(raw: &str) -> anyhow::Result<LlmOutput> {
    let cleaned = strip_fences(raw);
    let out: LlmOutput =
        serde_yaml::from_str(&cleaned).map_err(|e| anyhow::anyhow!("LLM YAML 解析失败: {}", e))?;
    if out.l2_modules.is_empty() {
        anyhow::bail!("LLM 输出缺少 l2_modules（可能模型未遵循输出契约）: {}", raw);
    }
    Ok(out)
}
