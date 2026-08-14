//! 结构层 · Card（卡片 = 架构图上的最小单元）
//!
//! 卡片粒度 = (骨架节点, 模块/业务域)。反向生成时由结构逆向产出，人工确认后进入规约。

use serde::{Deserialize, Serialize};

/// 结构层卡片
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Card {
    pub id: String,
    pub name: String,
    /// 所属层/模块 id（引用 Layer.id）
    pub layer_id: String,
    /// 源文件列表（反向生成时填充，确认后可裁剪）
    #[serde(default)]
    pub files: Vec<String>,
}
