//! 凝聚层次聚类 + 粒度选择 — Bunch 模块内组件发现（S3）
//!
//! 模块内聚类目标：L3 组件（粒度由数据决定，§6.5 步骤 3「组件粒度选择」）。
//! 方法：从每对象一簇开始，每步合并「TurboMQ 提升最大」的簇对（凝聚层次），
//! 记录粒度轨迹 (簇数, MQ)，用数据驱动判据选「自然组件层」。
//!
//! 为什么用凝聚层次而非纯爬山（§6.5）：凝聚天然产生「簇数 → MQ」粒度轨迹，
//! 粒度选择直接在此轨迹上做相对判据（v1.1 结论：TurboMQ 区分度不足，粒度需数据驱动）。
//!
//! 见《SpecCode架构恢复算法开发.md》§2.7（官方凝聚层次 + 非确定性）。

use std::collections::HashSet;

use super::mdg::ModuleDependencyGraph;
use super::turbo_mq::{turbo_mq, Partition};

/// 凝聚层次聚类结果
pub struct Agglomeration {
    /// 粒度轨迹：(簇数, MQ, 该层划分)，从 n 到 1
    pub steps: Vec<(usize, f64, Partition)>,
    /// 粒度选择结果：最优簇数（排除退化 k=1/k=n）
    pub best_k: usize,
    /// 最优簇数对应的划分
    pub best_partition: Partition,
}

/// 凝聚层次聚类：每步合并「MQ 提升最大」的簇对，记录轨迹
pub fn agglomerate(mdg: &ModuleDependencyGraph) -> Agglomeration {
    let n = mdg.node_count();
    if n == 0 {
        return Agglomeration {
            steps: Vec::new(),
            best_k: 0,
            best_partition: Vec::new(),
        };
    }
    if n == 1 {
        let p = vec![0];
        return Agglomeration {
            steps: vec![(1, turbo_mq(mdg, &p), p.clone())],
            best_k: 1,
            best_partition: p,
        };
    }

    let mut cluster_of: Partition = (0..n).collect();
    let mut k = n;
    let mut steps: Vec<(usize, f64, Partition)> = Vec::new();
    steps.push((k, turbo_mq(mdg, &cluster_of), cluster_of.clone()));

    while k > 1 {
        // 候选簇对：仅「簇间有依赖边」的簇对（无边的簇对合并不会提升 MQ——
        // 稀疏模块内图下大幅减少 O(k²) 穷举，Tomcat 608 对象模块规模化）
        let mut candidates: Vec<(usize, usize)> = Vec::new();
        let mut seen: HashSet<(usize, usize)> = HashSet::new();
        for f in 0..n {
            let cf = cluster_of[f];
            for &(t, _) in &mdg.edges[f] {
                let ct = cluster_of[t];
                if cf != ct {
                    let (a, b) = if cf < ct { (cf, ct) } else { (ct, cf) };
                    if seen.insert((a, b)) {
                        candidates.push((a, b));
                    }
                }
            }
        }
        if candidates.is_empty() {
            break; // 无跨簇边 → 已收敛（模块内图全簇内聚）
        }
        // 找「合并后 MQ 最大」的合并
        let mut best_mq = f64::NEG_INFINITY;
        let mut best_c1 = 0usize;
        let mut best_c2 = 1usize;
        for &(c1, c2) in &candidates {
            let mut nc = cluster_of.clone();
            for x in 0..n {
                if nc[x] == c2 {
                    nc[x] = c1;
                }
            }
            let mq = turbo_mq(mdg, &nc);
            if mq > best_mq {
                best_mq = mq;
                best_c1 = c1;
                best_c2 = c2;
            }
        }
        // 提前终止：最佳合并不再提升 MQ（继续合并无益，停在当前粒度）
        if best_mq <= steps.last().map(|(_, m, _)| *m).unwrap_or(0.0) {
            break;
        }
        // 应用合并 c2→c1，重编号保持连续
        let mut remap = vec![0usize; k];
        let mut next = 0usize;
        for c in 0..k {
            if c == best_c2 {
                continue;
            }
            remap[c] = next;
            next += 1;
        }
        for x in 0..n {
            let c = cluster_of[x];
            cluster_of[x] = if c == best_c2 { remap[best_c1] } else { remap[c] };
        }
        k -= 1;
        steps.push((k, turbo_mq(mdg, &cluster_of), cluster_of.clone()));
    }

    let best_k = choose_best_k(&steps, n);
    let best_partition = steps
        .iter()
        .find(|(k_, _, _)| *k_ == best_k)
        .map(|(_, _, p)| p.clone())
        .unwrap_or_else(|| steps.last().map(|(_, _, p)| p.clone()).unwrap_or_default());

    Agglomeration {
        steps,
        best_k,
        best_partition,
    }
}

/// 粒度选择（数据驱动 + 相对判据，§6.5 步骤 3）
///
/// **MQ 提升收敛判据**：从细到粗（k=n → 1），每步合并带来 MQ 提升 Δ。内聚合并 Δ 大，
/// 强行合并（跨组）Δ 小——选「Δ 首次衰减到 < maxΔ × 10%」的层（该层 = 自然粒度）。
/// 全无提升（无边/退化）→ 单组件；一直有提升 → 中间粒度兜底。
///
/// 为什么不用「MQ 最高」：模块内子图稀疏时，细粒度（多簇）的 intra 占比高、MQ 反而高，
/// 选 MQ 最高会严重过分割（v2.1 实测 Unibridge 208/JHipster 235 组件 vs DS 68/30）。
fn choose_best_k(steps: &[(usize, f64, Partition)], n: usize) -> usize {
    if n <= 2 {
        return 1;
    }
    // 各合并步的 MQ 提升（steps[i] → steps[i+1]，k 减小）
    let mut max_delta = 0.0f64;
    for i in 0..steps.len().saturating_sub(1) {
        let d = steps[i + 1].1 - steps[i].1;
        if d > max_delta {
            max_delta = d;
        }
    }
    if max_delta <= 1e-12 {
        return 1; // 无提升（模块内无内聚边）→ 单组件
    }
    for i in 0..steps.len().saturating_sub(1) {
        let d = steps[i + 1].1 - steps[i].1;
        if d < max_delta * 0.1 {
            return steps[i].0; // 提升衰减 → 停在当前（未强行合并）层
        }
    }
    n.max(2) / 2 // 一直有提升 → 中间粒度兜底
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_agglomerate_two_isolated_groups() {
        // a→b（组1内部）、c→d（组2内部）、无跨组边 → 应聚成 2 组
        let nodes = vec!["a".into(), "b".into(), "c".into(), "d".into()];
        let g = ModuleDependencyGraph::from_deps(nodes, &[(0, 1, 1), (2, 3, 1)]);
        let agg = agglomerate(&g);
        assert_eq!(agg.best_k, 2);
        // a、b 同簇；c、d 同簇
        let p = &agg.best_partition;
        assert_eq!(p[0], p[1]);
        assert_eq!(p[2], p[3]);
        assert_ne!(p[0], p[2]);
    }

    #[test]
    fn test_agglomerate_trajectory_monotonic_k() {
        // 轨迹簇数应从 n 单调到 1
        let nodes = vec!["a".into(), "b".into(), "c".into()];
        let g = ModuleDependencyGraph::from_deps(nodes, &[(0, 1, 1), (1, 2, 1)]);
        let agg = agglomerate(&g);
        let ks: Vec<usize> = agg.steps.iter().map(|(k, _, _)| *k).collect();
        assert_eq!(ks, vec![3, 2, 1]);
    }
}
