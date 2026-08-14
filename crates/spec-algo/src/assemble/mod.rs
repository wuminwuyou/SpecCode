//! Stage 3 组装 — 卡 → 关系边 + 规则
//!
//! 聚类输出模块后照常组装：跨卡依赖聚合为 Relation；按层/卡关系生成规则
//! （跨层正向 → GLOBAL ALLOW、反向 → DENY、同层跨卡 → LOCAL ALLOW）。
//! 对应《SpecCode架构恢复算法设计.md》1.4 + 技术设计 4.1 IR→规约映射。

use spec_domain::ir::{Card, Relation, Rule};
use spec_scan::ScanResult;

/// 组装（骨架先行，实现随 M1 落地）
pub fn assemble(cards: &[Card], scan: &ScanResult) -> (Vec<Relation>, Vec<Rule>) {
    let _ = cards;
    let _ = scan;
    (Vec::new(), Vec::new())
}
