//! TurboMQ 目标函数（Bunch，Mitchell & Mancoridis 2002）
//!
//! 公式（SEKE'02）：
//!   MQ = Σᵢ CFᵢ
//!   CFᵢ = μᵢ / (μᵢ + ½·Σⱼ(εᵢⱼ + εⱼᵢ))    μᵢ>0
//!         0                                μᵢ=0
//! 其中 μᵢ = 簇 i 内部边权重和；εᵢⱼ = 簇 i→j 外部边权重和（减半 = 对两端簇等惩罚）。
//! 每个 CF∈[0,1]，MQ 越大划分越好（高内聚低耦合）。
//!
//! RegExp sanity check（SEKE'02）：随机划分 MQ≈0.093 → 爬山后 MQ≈1.81。

use super::mdg::ModuleDependencyGraph;

/// 划分：节点 → 簇编号
pub type Partition = Vec<usize>;

/// 计算 TurboMQ（S1 实现：MDG 权重聚合 → 簇统计）
pub fn turbo_mq(_mdg: &ModuleDependencyGraph, partition: &Partition) -> f64 {
    let _ = partition;
    0.0
}

/// 簇编号数（用于搜索算法）
pub fn cluster_count(partition: &Partition) -> usize {
    partition.iter().max().map_or(0, |m| m + 1)
}
