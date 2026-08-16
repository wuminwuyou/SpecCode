//! 结构层 · Module（L2 模块层节点）
//!
//! 对应逆向工程四级粒度 L2 模块层。MVP 阶段结构：modules 记录顶层模块（层或模块）。
//! `module` 一词天然覆盖分层 + 模块化架构，无「只恢复分层」误导。

use serde::{Deserialize, Serialize};

/// 结构层节点（L2 模块）
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Module {
    pub id: String,
    pub name: String,
    /// 模块序号（0 最顶层），用于模块间依赖方向校验
    #[serde(default)]
    pub level: Option<i32>,
    /// 模块类型：layer（分层模块）/ module（模块化模块）
    #[serde(default = "default_kind")]
    pub kind: String,
    /// 语义描述（纯算法可生成基础描述，架构师/LLM 补充）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

fn default_kind() -> String {
    "layer".to_string()
}
