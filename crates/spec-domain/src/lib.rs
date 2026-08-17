//! spec-domain — 内核·领域层
//!
//! 规约 IR（结构层 + 规则层实体）、规则引擎（校验/基线/分层校验）、基线（Git 边界增量判定）。
//! 纯领域逻辑，零外部框架依赖；被 spec-server 与 spec-algo 消费。
//!
//! 结构层采用逆向工程四级粒度：L1 系统层=元信息 / L2 模块层（Module）/ L3 组件层（Component）/ L4 代码层不入规约。
//!
//! 对应技术设计文档 1.2 内核层「规约 IR / 规则引擎」。

pub mod ir;
pub mod rule_engine;
pub mod baseline;
pub mod arch;
pub mod retrieval;
pub mod codecheck;
pub mod engine;

pub use ir::{Module, Component, Relation, Rule, Exemption};
