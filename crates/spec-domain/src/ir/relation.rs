//! 结构层 · Relation（卡片间依赖边）
//!
//! 由依赖图聚合：跨卡依赖 → 边。来源为 spec-scan 的 FileDependency 聚合。

use serde::{Deserialize, Serialize};

/// 卡片间依赖边
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Relation {
    pub id: String,
    /// 源卡 id（引用 Card.id）
    pub from: String,
    /// 目标卡 id
    pub to: String,
    /// 依赖强度（聚合的文件依赖计数），MVP 可默认 1
    #[serde(default = "default_weight")]
    pub weight: u32,
}

fn default_weight() -> u32 {
    1
}
