//! 结构层 · Exemption（依赖级豁免）
//!
//! 对应 ArchUnit `ignoreDependency(origin, target)` 语义：在规则判定**之前**过滤，
//! 被豁免的 (from, to) 依赖边根本不算违规，不进任何报告。
//!
//! 与基线（freeze）正交：基线 = 存量违规仍检测但展示为技术债不阻断；豁免 = 判定前完全忽略。
//! M2 只解析 + 过滤；LOCAL ALLOW「豁免候选」→ 真正豁免的架构师裁决闭环留 M3。

use serde::{Deserialize, Serialize};

/// 依赖级豁免（origin ∧ target）
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Exemption {
    pub id: String,
    /// 源组件/模块 id（origin）
    pub from: String,
    /// 目标组件/模块 id（target）
    pub to: String,
    /// 豁免理由（必须填写，可审查）
    #[serde(default)]
    pub reason: Option<String>,
}
