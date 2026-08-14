//! Stage 1 骨架 — 分层/模块骨架（v0.54 前缀剥 + 风格判定）
//!
//! 外部依赖筛除 + 公共前缀剥 → 骨架节点；架构风格判定（Layered vs Modular）。
//! 对应《SpecCode架构恢复算法开发.md》1.1 管线 + 既有 v0.54 机制。

use spec_domain::ir::Layer;
use spec_scan::ScanResult;

/// 骨架分配（骨架先行，实现随 M1 落地）
pub fn assign_skeleton(_scan: &ScanResult) -> Vec<Layer> {
    Vec::new()
}
