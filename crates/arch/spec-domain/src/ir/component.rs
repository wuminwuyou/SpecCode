//! 结构层 · Component（L3 组件层节点）
//!
//! 对应逆向工程四级粒度 L3 组件层。组件对象 = 类（`packages` = 类列表，同模块包可简写）。
//! 组件不跨 L2 模块，但包可跨模块（类 → 模块 → 组件三级判定）。
//! 反向生成时由结构逆向产出，人工确认后进入规约。

use serde::{Deserialize, Serialize};

/// 结构层组件（L3）
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Component {
    pub id: String,
    pub name: String,
    /// 所属模块 id（引用 Module.id）——组件不跨模块
    pub module_id: String,
    /// 类/包列表（对象=类，同模块包可简写）
    #[serde(default)]
    pub packages: Vec<String>,
    /// 语义描述（纯算法可生成基础描述，架构师/LLM 补充）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}
