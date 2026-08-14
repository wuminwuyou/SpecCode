//! Stage 3 组装 — 组件 → 关系边 + 规则
//!
//! 聚类输出组件后照常组装：跨组件依赖聚合为 Relation；按模块/组件关系生成规则
//! （跨模块正向 → GLOBAL ALLOW、反向 → DENY、同模块跨组件 → LOCAL ALLOW）。
//! 对应《SpecCode架构恢复算法设计.md》1.4 + 技术设计 4.1 IR→规约映射。

use spec_domain::ir::{Component, Relation, Rule};
use spec_scan::ScanResult;

/// 组装（骨架先行，实现随 M1 落地）
pub fn assemble(components: &[Component], scan: &ScanResult) -> (Vec<Relation>, Vec<Rule>) {
    let _ = components;
    let _ = scan;
    (Vec::new(), Vec::new())
}
