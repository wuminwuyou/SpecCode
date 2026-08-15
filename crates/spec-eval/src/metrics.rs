//! 评估指标：MoJoFM（对象总数归一化）+ Precision/Recall/F1 + 聚类准确率
//!
//! 算法移植自 architect-pilot/crates/domain/src/util/metrics.rs（v0.55 已验证），
//! 新增「交集口径」（只在两边共有对象上对比，避免 DS 未覆盖的源码对象制造噪声）。
//!
//! 两种口径：
//! - 全量（all）：对象并集，DS 未覆盖的 Bunch 簇成员计为噪声 → 反映全源码对齐度
//! - 覆盖（covered）：对象交集（DS ∩ Bunch）→ 反映「DS 已知架构」上的恢复质量（主指标）

use std::collections::{HashMap, HashSet};

/// 聚类分区: 对象 → 簇号
pub type Partition = HashMap<String, usize>;

// ─── MoJoFM ────────────────────────────────────────────────────

/// MoJoFM — 标准算法 (Wen & Tzerpos 2004)，全量口径（对象并集）
pub fn compute_mojofm(gt: &Partition, rc: &Partition) -> f64 {
    let gt_c = to_clusters(gt);
    let rc_c = to_clusters(rc);

    let mut objects: HashSet<&String> = HashSet::new();
    for objs in rc_c.values().chain(gt_c.values()) {
        for o in objs {
            objects.insert(o);
        }
    }
    let n = objects.len();
    if n == 0 {
        return 100.0;
    }

    let mojo = mojo_distance(&rc_c, &gt_c);
    let max_mno = n as f64;
    ((1.0 - mojo / max_mno) * 100.0).clamp(0.0, 100.0)
}

/// MoJoFM — 交集口径（只在两边共有对象上对比）
pub fn compute_mojofm_covered(gt: &Partition, rc: &Partition) -> f64 {
    let common = common_objects(gt, rc);
    if common.is_empty() {
        return 100.0;
    }
    let gt_f: Partition = subset(gt, &common);
    let rc_f: Partition = subset(rc, &common);
    compute_mojofm(&gt_f, &rc_f)
}

/// MoJo 距离 (标准算法, 最大权重匹配)
fn mojo_distance(rc: &HashMap<usize, Vec<String>>, gt: &HashMap<usize, Vec<String>>) -> f64 {
    let rc_list: Vec<&Vec<String>> = rc.values().collect();
    let gt_list: Vec<&Vec<String>> = gt.values().collect();
    let pr = rc_list.len();
    let qc = gt_list.len();

    const DUMMY: i64 = -1_000_000_000;
    let n = pr.max(qc);
    let mut weights = vec![vec![DUMMY; n]; n];
    for i in 0..pr {
        for j in 0..qc {
            let ov = rc_list[i]
                .iter()
                .filter(|o| gt_list[j].contains(o))
                .count();
            weights[i][j] = ov as i64;
        }
    }

    let col_to_row = hungarian_max_weight(&weights);

    let mut row_to_col = vec![usize::MAX; n];
    for (j, &row) in col_to_row.iter().enumerate() {
        if row != usize::MAX {
            row_to_col[row] = j;
        }
    }

    let mut moves = 0usize;
    let mut matched_real = 0usize;
    for i in 0..pr {
        let col = row_to_col[i];
        if col != usize::MAX && col < qc {
            matched_real += 1;
            let ov = weights[i][col] as usize;
            moves += rc_list[i].len().saturating_sub(ov);
        }
    }
    let joins = pr.saturating_sub(matched_real);

    (moves + joins) as f64
}

// ─── Precision / Recall / F1 ────────────────────────────────────

/// P/R/F1（簇内对），全量口径
pub fn precision_recall(gt: &Partition, rc: &Partition) -> (f64, f64) {
    precision_recall_impl(gt, rc)
}

/// P/R/F1（簇内对），交集口径
pub fn precision_recall_covered(gt: &Partition, rc: &Partition) -> (f64, f64) {
    let common = common_objects(gt, rc);
    if common.is_empty() {
        return (1.0, 1.0);
    }
    let gt_f = subset(gt, &common);
    let rc_f = subset(rc, &common);
    precision_recall_impl(&gt_f, &rc_f)
}

fn precision_recall_impl(gt: &Partition, rc: &Partition) -> (f64, f64) {
    let gt_pairs = intra_pairs(gt);
    let rc_pairs = intra_pairs(rc);

    if rc_pairs.is_empty() {
        return (0.0, 0.0);
    }

    let correct: HashSet<_> = gt_pairs.intersection(&rc_pairs).collect();

    let precision = correct.len() as f64 / rc_pairs.len() as f64;
    let recall = if gt_pairs.is_empty() {
        1.0
    } else {
        correct.len() as f64 / gt_pairs.len() as f64
    };

    (precision, recall)
}

pub fn f1(p: f64, r: f64) -> f64 {
    if p + r == 0.0 {
        0.0
    } else {
        2.0 * p * r / (p + r)
    }
}

// ─── 聚类准确率（L2 模块评估） ────────────────────────────────

/// 聚类准确率：Hungarian 匹配 rc 簇 ↔ gt 簇，逐对象比较归属。
/// 交集口径（只用两边共有对象）。度量「对象被分到正确的组」的比例。
pub fn cluster_accuracy(gt: &Partition, rc: &Partition) -> f64 {
    let common = common_objects(gt, rc);
    if common.is_empty() {
        return 0.0;
    }
    let gt_f = subset(gt, &common);
    let rc_f = subset(rc, &common);

    let gt_c = to_clusters(&gt_f);
    let rc_c = to_clusters(&rc_f);

    // 对象 → 其 gt 簇（原始簇号）
    let obj_gt: HashMap<&String, usize> = gt_f.iter().map(|(o, &c)| (o, c)).collect();
    // 对象 → 其 rc 簇（原始簇号）
    let obj_rc: HashMap<&String, usize> = rc_f.iter().map(|(o, &c)| (o, c)).collect();

    // 簇号 → 列表索引（rc_c/gt_c 的 values 顺序即列表顺序）
    let rc_key_to_idx: HashMap<usize, usize> =
        rc_c.keys().cloned().enumerate().map(|(i, c)| (c, i)).collect();
    let gt_key_to_idx: HashMap<usize, usize> =
        gt_c.keys().cloned().enumerate().map(|(i, c)| (c, i)).collect();

    // 重叠矩阵：rc 簇 ↔ gt 簇
    let rc_list: Vec<&Vec<String>> = rc_c.values().collect();
    let gt_list: Vec<&Vec<String>> = gt_c.values().collect();
    let n = rc_list.len().max(gt_list.len());
    const DUMMY: i64 = -1_000_000_000;
    let mut weights = vec![vec![DUMMY; n]; n];
    for i in 0..rc_list.len() {
        for j in 0..gt_list.len() {
            let ov = rc_list[i]
                .iter()
                .filter(|o| gt_list[j].contains(o))
                .count();
            weights[i][j] = ov as i64;
        }
    }
    let col_to_row = hungarian_max_weight(&weights);
    // rc 列表索引 → 匹配的 gt 列表索引（dummy 列 j >= gt_list.len() 不设匹配）
    let mut rc_to_gt = vec![usize::MAX; n];
    for (j, &row) in col_to_row.iter().enumerate() {
        if row != usize::MAX && j < gt_list.len() {
            rc_to_gt[row] = j;
        }
    }

    let mut correct = 0usize;
    for (o, &rc_cid) in &obj_rc {
        let &rlist_i = rc_key_to_idx.get(&rc_cid).unwrap();
        let matched_gt_list = rc_to_gt[rlist_i];
        if matched_gt_list == usize::MAX {
            continue;
        }
        let &glist = gt_key_to_idx.get(&obj_gt[o]).unwrap();
        if matched_gt_list == glist {
            correct += 1;
        }
    }
    correct as f64 / common.len() as f64
}

// ─── 内部工具 ──────────────────────────────────────────────────

fn to_clusters(partition: &Partition) -> HashMap<usize, Vec<String>> {
    let mut clusters: HashMap<usize, Vec<String>> = HashMap::new();
    for (obj, &cid) in partition {
        clusters.entry(cid).or_default().push(obj.clone());
    }
    clusters
}

fn common_objects<'a>(a: &'a Partition, b: &'a Partition) -> Vec<String> {
    a.keys().filter(|k| b.contains_key(*k)).cloned().collect()
}

fn subset(p: &Partition, keys: &[String]) -> Partition {
    keys.iter()
        .map(|k| (k.clone(), p[k]))
        .collect()
}

fn intra_pairs(partition: &Partition) -> HashSet<(String, String)> {
    let mut pairs = HashSet::new();
    let clusters = to_clusters(partition);
    for (_, objs) in &clusters {
        for i in 0..objs.len() {
            for j in (i + 1)..objs.len() {
                let (a, b) = (objs[i].clone(), objs[j].clone());
                pairs.insert(if a < b { (a, b) } else { (b, a) });
            }
        }
    }
    pairs
}

/// Hungarian 算法 (Kuhn-Munkres) — 最大权重二分指派。
/// 输入: n×n 权重矩阵（负值=不可匹配）。返回: column j → assigned row i。
fn hungarian_max_weight(weights: &[Vec<i64>]) -> Vec<usize> {
    let n = weights.len();
    if n == 0 {
        return vec![];
    }

    let mut cost = vec![vec![0i64; n]; n];
    for i in 0..n {
        for j in 0..n {
            cost[i][j] = -weights[i][j];
        }
    }

    let mut u = vec![0i64; n + 1];
    let mut v = vec![0i64; n + 1];
    let mut p = vec![0usize; n + 1];
    let mut way = vec![0usize; n + 1];

    for i in 1..=n {
        p[0] = i;
        let mut j0 = 0;
        let mut minv = vec![i64::MAX; n + 1];
        let mut used = vec![false; n + 1];
        loop {
            used[j0] = true;
            let i0 = p[j0];
            let mut delta = i64::MAX;
            let mut j1 = 0;
            for j in 1..=n {
                if !used[j] {
                    let cur = cost[i0 - 1][j - 1] - u[i0] - v[j];
                    if cur < minv[j] {
                        minv[j] = cur;
                        way[j] = j0;
                    }
                    if minv[j] < delta {
                        delta = minv[j];
                        j1 = j;
                    }
                }
            }
            for j in 0..=n {
                if used[j] {
                    u[p[j]] += delta;
                    v[j] -= delta;
                } else {
                    minv[j] -= delta;
                }
            }
            j0 = j1;
            if p[j0] == 0 {
                break;
            }
        }
        loop {
            let j1 = way[j0];
            p[j0] = p[j1];
            j0 = j1;
            if j0 == 0 {
                break;
            }
        }
    }

    let mut col_to_row = vec![usize::MAX; n];
    for j in 1..=n {
        if p[j] != 0 {
            col_to_row[j - 1] = p[j] - 1;
        }
    }
    col_to_row
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_partition(data: Vec<(&str, usize)>) -> Partition {
        data.into_iter().map(|(k, v)| (k.to_string(), v)).collect()
    }

    #[test]
    fn test_mojofm_identical() {
        let p = make_partition(vec![("a", 1), ("b", 1), ("c", 2), ("d", 2)]);
        let s = compute_mojofm(&p, &p);
        assert!(s > 99.0);
    }

    #[test]
    fn test_mojofm_join_penalty() {
        // gt={a,b},{c,d}  rc={a,b},{c},{d}
        let gt = make_partition(vec![("a", 1), ("b", 1), ("c", 2), ("d", 2)]);
        let rc = make_partition(vec![("a", 1), ("b", 1), ("c", 2), ("d", 3)]);
        let s = compute_mojofm(&gt, &rc);
        assert!((s - 75.0).abs() < 1.0, "expected ~75, got {}", s);
    }

    #[test]
    fn test_covered_ignores_noise() {
        // rc 多出一个对象 e（DS 未覆盖），covered 口径不受影响
        let gt = make_partition(vec![("a", 1), ("b", 1), ("c", 2), ("d", 2)]);
        let rc = make_partition(vec![("a", 1), ("b", 1), ("c", 3), ("d", 3), ("e", 3)]);
        let s_all = compute_mojofm(&gt, &rc);
        let s_cov = compute_mojofm_covered(&gt, &rc);
        assert!(s_cov > 99.0, "covered identical on common, got {}", s_cov);
        assert!(s_all < s_cov, "all 口径应更低（含噪声）");
    }

    #[test]
    fn test_cluster_accuracy_perfect() {
        let p = make_partition(vec![("a", 1), ("b", 1), ("c", 2), ("d", 2)]);
        let s = cluster_accuracy(&p, &p);
        assert!((s - 1.0).abs() < 0.01);
    }

    #[test]
    fn test_precision_recall_perfect() {
        let p = make_partition(vec![("a", 1), ("b", 1), ("c", 2)]);
        let (prec, rec) = precision_recall(&p, &p);
        assert!((prec - 1.0).abs() < 0.01);
        assert!((rec - 1.0).abs() < 0.01);
    }
}
