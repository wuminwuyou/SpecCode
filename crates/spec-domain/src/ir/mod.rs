//! 规约 IR — 结构层（Structure）+ 规则层（Rules）
//!
//! 规约 = 结构层（modules/components/relations 记录「实际是什么」）+ 规则层（rules 记录「必须/不许」），
//! 合并存储于单个 architecture.yaml。规则为混合结构：结构化字段（scope/type/from/to）+ 语义描述（description/text）。
//!
//! 结构层采用逆向工程四级粒度模型（L1-L4）：
//!   L1 系统层 = 元信息（非结构层）
//!   L2 模块层 = modules（第一级）
//!   L3 组件层 = components（第二级）
//!   L4 代码层 = 不入规约
//!
//! 对应技术设计文档 3.1 规约格式。

mod module;
mod component;
mod relation;
mod rule;
mod exemption;

pub use module::Module;
pub use component::Component;
pub use relation::Relation;
pub use rule::{Rule, RuleScope, RuleType};
pub use exemption::Exemption;
