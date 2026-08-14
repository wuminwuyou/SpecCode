//! 规则引擎 — 校验 / 分层校验 / 基线
//!
//! 分层校验（对应技术设计 3.4 功能 + 1.5 关键架构决策）：
//!   - 结构层确定性校验（零 token）
//!   - 规则层结构化 gate（ALLOW/DENY 确定性）
//!   - 纯语义文本 LLM（可配置）
//!
//! MVP 骨架：接口先行，实现随 M2/M3 里程碑落地。

use crate::ir::{Component, Relation, Rule};

/// 校验结果级别
#[derive(Debug, Clone, PartialEq)]
pub enum ViolationLevel {
    /// 新增违规（阻断护栏 / CI）
    New,
    /// 存量违规（画布展示，不阻断）
    Known,
}

/// 单条违规
#[derive(Debug, Clone)]
pub struct Violation {
    pub rule_id: String,
    pub from: String,
    pub to: String,
    pub level: ViolationLevel,
    pub message: String,
}

/// 规则引擎入口（接口先行）
pub struct RuleEngine;

impl RuleEngine {
    /// 校验规约（结构层 + 规则层）— 骨架，实现随 M2 落地
    pub fn validate(
        _components: &[Component],
        _relations: &[Relation],
        _rules: &[Rule],
    ) -> Vec<Violation> {
        Vec::new()
    }
}
