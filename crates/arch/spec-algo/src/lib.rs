//! spec-algo — 内核·领域：结构逆向算法（IR 生成器）
//!
//! 管线：扫描（spec-scan）→ Stage 1 骨架（L2 模块）→ Stage 2 组件发现（L3）→ Stage 3 组装 → 规约 IR。
//! 算法细节独立管理于《SpecCode架构恢复算法开发.md》；Bunch 优化工作落在 module（Stage 2）。
//!
//! 结构层采用逆向工程四级粒度：L2 模块层（Module）+ L3 组件层（Component）。
//!
//! 对应技术设计 4.1 规约生成（结构逆向）。

// 开发期：S1-S4 占位代码（module/ 的辅助函数、assemble 骨架）尚未接入管线，
// 允许 dead_code/unused 以保持 build 干净；S1-S4 完成接入后移除本行。
#![allow(dead_code)]

pub mod skeleton;
pub mod module;
pub mod assemble;
pub mod naming;

use spec_domain::ir::{Component, Module, Relation, Rule};

/// 结构逆向（保守基线）：骨架（L2）→ 组件发现（L3）→ 组装（relations/rules）→ 规约 IR。
/// ⚠️ 骨架用 mode 0 保守（机制 A 目录粒度）。候选评分（方案 A）已证明不可行（评分函数
/// 与 MQ 同源，退化为 mode 0），见《架构恢复算法改进审查.md》§8。
pub fn recover(input: &skeleton::SkeletonInput) -> ArchitectureIR {
    let skeleton = skeleton::build_skeleton(input, false, false);
    let components = module::discover_components(input, &skeleton.module_of);
    let (relations, rules) = assemble::assemble_ir(input, &skeleton.modules, &components);
    ArchitectureIR {
        modules: skeleton.modules,
        components,
        relations,
        rules,
        uncertainties: Vec::new(),
    }
}

/// 结构逆向产物：规约 IR（供确认流程与保存使用）
#[derive(Debug, Clone)]
pub struct ArchitectureIR {
    pub modules: Vec<Module>,
    pub components: Vec<Component>,
    pub relations: Vec<Relation>,
    pub rules: Vec<Rule>,
    /// 兜底声明（Uncertainty 记录，v0.55 机制）
    pub uncertainties: Vec<String>,
}

/// 结构逆向入口（管线骨架，实现随 M1 落地）
pub fn reverse_arch(source_root: &str, scanner: &impl spec_scan::Scanner) -> anyhow::Result<ArchitectureIR> {
    let scan = scanner.scan(source_root)?;
    let modules = skeleton::assign_skeleton(&scan);
    let components = module::discover_modules(&scan, &modules);
    let (relations, rules) = assemble::assemble(&components, &scan);
    Ok(ArchitectureIR {
        modules,
        components,
        relations,
        rules,
        uncertainties: Vec::new(),
    })
}
