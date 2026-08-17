//! Stage 1 骨架 — L2 模块识别（S2 骨架构建）
//!
//! 目录候选 + 机制 A 粒度选择 + 机制 B 拓扑源/汇拆分 + 拓扑分层。
//! 对应《SpecCode架构恢复算法开发.md》§6.4（机制 A/B）与规范 §4.1 第一轮。
//! 算法见 l2.rs。

mod l2;

pub use l2::{
    build_skeleton, build_skeleton_best, build_skeleton_with_depth, SkeletonInput, SkeletonResult,
    SkelObject,
};

use spec_domain::ir::Module;
use spec_scan::ScanResult;

/// L2 模块分配（管线兼容入口，基于 spec-scan 结果）
/// ⚠️ 占位：正式管线（M1）将 ScanResult 转换为 SkeletonInput 后调用 build_skeleton。
pub fn assign_skeleton(_scan: &ScanResult) -> Vec<Module> {
    Vec::new()
}
