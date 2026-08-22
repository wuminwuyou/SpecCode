//! 规则层 · Rule（混合结构：结构化字段 + 语义描述）
//!
//! 每条规则 = 结构化字段（scope/type/from/to）+ 语义描述（description 标题 + text 实际内容），
//! 同处一节点不分离。确定性规则（ALLOW/DENY）零 LLM 校验；SEMANTIC 规则按需 LLM。
//!
//! 对应技术设计文档 3.2 规则层（字段约定表）。

use serde::{Deserialize, Serialize};

/// 规则作用域
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "UPPERCASE")]
pub enum RuleScope {
    /// 全局：GLOBAL → layer 级（作用于层间）
    Global,
    /// 局部：LOCAL → card 级（作用于卡间）
    Local,
}

/// 规则类型
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "UPPERCASE")]
pub enum RuleType {
    /// 允许
    Allow,
    /// 禁止
    Deny,
    /// 纯语义文本（需 LLM 校验）
    Semantic,
}

/// 规则节点（混合结构）
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Rule {
    pub id: String,
    /// 作用域：GLOBAL → module（L2）/ LOCAL → component（L3）
    pub scope: RuleScope,
    pub r#type: RuleType,
    /// 统一 from/to（不区分 fromModule/fromComponentId）
    pub from: Option<String>,
    pub to: Option<String>,
    /// 语义标题（检索用）
    #[serde(default)]
    pub description: Option<String>,
    /// 语义实际内容（纯文本，SEMANTIC 规则时存在）
    #[serde(default)]
    pub text: Option<String>,
}
