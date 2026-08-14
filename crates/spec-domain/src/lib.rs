//! spec-domain — 内核·领域层
//!
//! 规约 IR（结构层 + 规则层实体）、规则引擎（校验/基线/分层校验）、基线（Git 边界增量判定）。
//! 纯领域逻辑，零外部框架依赖；被 spec-server 与 spec-algo 消费。
//!
//! 对应技术设计文档 1.2 内核层「规约 IR / 规则引擎」。

pub mod ir;
pub mod rule_engine;
pub mod baseline;

pub use ir::{Layer, Card, Relation, Rule};
