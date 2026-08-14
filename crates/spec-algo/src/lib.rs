//! spec-algo — 内核·领域：结构逆向算法（IR 生成器）
//!
//! 管线：扫描（spec-scan）→ Stage 1 骨架 → Stage 2 模块发现 → Stage 3 组装 → 规约 IR。
//! 算法细节独立管理于《SpecCode架构恢复算法开发.md》；Bunch 优化工作落在 module（Stage 2）。
//!
//! 对应技术设计 4.1 规约生成（结构逆向）。

pub mod skeleton;
pub mod module;
pub mod assemble;

use spec_domain::ir::{Card, Layer, Relation, Rule};
use spec_scan::ScanResult;

/// 结构逆向产物：规约 IR（供确认流程与保存使用）
#[derive(Debug, Clone)]
pub struct ArchitectureIR {
    pub layers: Vec<Layer>,
    pub cards: Vec<Card>,
    pub relations: Vec<Relation>,
    pub rules: Vec<Rule>,
    /// 兜底声明（Uncertainty 记录，v0.55 机制）
    pub uncertainties: Vec<String>,
}

/// 结构逆向入口（管线骨架，实现随 M1 落地）
pub fn reverse_arch(source_root: &str, scanner: &impl spec_scan::Scanner) -> anyhow::Result<ArchitectureIR> {
    let scan = scanner.scan(source_root)?;
    let layers = skeleton::assign_skeleton(&scan);
    let cards = module::discover_modules(&scan, &layers);
    let (relations, rules) = assemble::assemble(&cards, &scan);
    Ok(ArchitectureIR {
        layers,
        cards,
        relations,
        rules,
        uncertainties: Vec::new(),
    })
}
