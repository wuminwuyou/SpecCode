//! Stage 2 模块发现 — Bunch 优化目标（MDG 聚类 + TurboMQ）
//!
//! 以 Bunch（MDG 聚类 + TurboMQ 目标函数 + 爬山搜索）替代「目录段提取 + B-LCC」，
//! 用全局内聚-耦合权衡发现模块边界。见《SpecCode架构恢复算法开发.md》§2-§3。
//!
//! S1 Bunch 复现：MDG 构建 + TurboMQ + 爬山（SAHC/NAHC）；GA 后置（论文实证爬山一致优于 GA）。

mod mdg;
mod turbo_mq;
mod search;

use spec_domain::ir::{Card, Layer};
use spec_scan::ScanResult;

pub use mdg::ModuleDependencyGraph;
pub use turbo_mq::turbo_mq;
pub use search::hill_climb;

/// 模块发现（骨架先行，实现随 S1/S2 落地）
pub fn discover_modules(_scan: &ScanResult, _layers: &[Layer]) -> Vec<Card> {
    Vec::new()
}
