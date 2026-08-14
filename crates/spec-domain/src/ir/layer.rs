//! 结构层 · Layer（层/模块节点）
//!
//! 对应技术设计文档 3.1 结构层。MVP 阶段结构：layers 记录顶层骨架（层或模块）。

use serde::{Deserialize, Serialize};

/// 结构层节点（层 / 模块 / 卡片）
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Layer {
    pub id: String,
    pub name: String,
    /// 层级序号（0 最顶层），用于层序与依赖方向校验
    #[serde(default)]
    pub level: Option<i32>,
    /// 节点类型：layer（层）/ module（模块）/ card（卡片）
    #[serde(default = "default_kind")]
    pub kind: String,
}

fn default_kind() -> String {
    "layer".to_string()
}
