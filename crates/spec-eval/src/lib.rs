//! spec-eval — 架构恢复评估工具
//!
//! DS 基准解析 + MoJoFM/Precision/Recall + Bunch 基线对照。
//! 属于评估链路第一/二步（DS 解析器 + 指标 + Bunch 基线），
//! 供 S3 对比评估复用。

pub mod bunch;
pub mod config;
pub mod ds;
pub mod metrics;
pub mod scan;
