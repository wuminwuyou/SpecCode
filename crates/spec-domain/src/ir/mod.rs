//! 规约 IR — 结构层（Structure）+ 规则层（Rules）
//!
//! 规约 = 结构层（layers/cards/relations 记录「实际是什么」）+ 规则层（rules 记录「必须/不许」），
//! 合并存储于单个 architecture.yaml。规则为混合结构：结构化字段（scope/type/from/to）+ 语义描述（description/text）。
//!
//! 对应技术设计文档 3.1 规约格式。

mod layer;
mod card;
mod relation;
mod rule;

pub use layer::Layer;
pub use card::Card;
pub use relation::Relation;
pub use rule::Rule;
