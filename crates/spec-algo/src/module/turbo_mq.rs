//! TurboMQ 目标函数（Bunch 官方实现）
//!
//! 官方公式（TurboMQ.java）：`objValue = intradep / (intradep + 0.5 * exitEdges)`，MQ = Σ所有簇。
//! intradep = 簇内 forward 边权重和；exitEdges = 所有退出边权重和（forward 到别簇 + backEdges 到别簇）。
//! 见《SpecCode架构恢复算法开发.md》§2.7。
//!
//! RegExp sanity check（SEKE'02）：随机划分 MQ≈0.093 → 爬山后 MQ≈1.81。

use super::mdg::ModuleDependencyGraph;

/// 聚类分区：对象索引 → 簇号（须连续 0..k）
pub type Partition = Vec<usize>;

/// TurboMQ：`MQ = Σᵢ intraᵢ/(intraᵢ + ½·exitᵢ)`，CFᵢ ∈ [0,1]，intra=0 时 CF=0
pub fn turbo_mq(mdg: &ModuleDependencyGraph, cluster_of: &Partition) -> f64 {
    let n = mdg.node_count();
    let k = cluster_of.iter().max().map(|&m| m + 1).unwrap_or(0);
    if k == 0 || n == 0 {
        return 0.0;
    }
    let mut intra = vec![0u64; k];
    let mut exit = vec![0u64; k];
    for f in 0..n {
        let cf = cluster_of[f];
        for &(t, w) in &mdg.edges[f] {
            let ct = cluster_of[t];
            if cf == ct {
                intra[cf] += w as u64;
            } else {
                exit[cf] += w as u64; // forward 到别簇
                exit[ct] += w as u64; // backEdges 到别簇（target 也被算退出）
            }
        }
    }
    let mut mq = 0.0f64;
    for i in 0..k {
        let i_ = intra[i] as f64;
        let e = exit[i] as f64;
        mq += i_ / (i_ + 0.5 * e).max(1e-9);
    }
    mq
}

/// 簇编号数
pub fn cluster_count(partition: &Partition) -> usize {
    partition.iter().max().map_or(0, |m| m + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_turbo_mq_single_cluster() {
        // 全一簇：所有边都是 intra → CF = intra/(intra+0) = 1（单簇）
        let nodes = vec!["a".into(), "b".into()];
        let g = ModuleDependencyGraph::from_deps(nodes, &[(0, 1, 1)]);
        let p = vec![0, 0];
        let mq = turbo_mq(&g, &p);
        assert!((mq - 1.0).abs() < 1e-9);
    }

    #[test]
    fn test_turbo_mq_two_clusters_cross_edge() {
        // a→b 跨簇：intra=0, exit: a 簇 1, b 簇 1 → CF 均 0 → MQ=0
        let nodes = vec!["a".into(), "b".into()];
        let g = ModuleDependencyGraph::from_deps(nodes, &[(0, 1, 1)]);
        let p = vec![0, 1];
        let mq = turbo_mq(&g, &p);
        assert!(mq.abs() < 1e-9);
    }

    #[test]
    fn test_turbo_mq_intra_exit() {
        // a→b（簇内 0）、c→d（簇内 1）、a→c（跨簇）
        let nodes = vec!["a".into(), "b".into(), "c".into(), "d".into()];
        let g = ModuleDependencyGraph::from_deps(nodes, &[(0, 1, 2), (2, 3, 3), (0, 2, 1)]);
        // 簇0={a,b}：intra=2, exit=1；簇1={c,d}：intra=3, exit=1
        let p = vec![0, 0, 1, 1];
        let mq = turbo_mq(&g, &p);
        let cf0 = 2.0 / (2.0 + 0.5 * 1.0);
        let cf1 = 3.0 / (3.0 + 0.5 * 1.0);
        assert!((mq - (cf0 + cf1)).abs() < 1e-9);
    }
}
