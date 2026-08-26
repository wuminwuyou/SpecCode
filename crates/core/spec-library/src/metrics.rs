//! 确定性指标（L1 金样例见 tests/eval_metrics.rs）。
//! 全部纯函数：gold + 预测 → 数值。MRR/NDCG 按「gold 是集合」语义，不做顺序假设。

use std::collections::HashMap;

/// 单查询检索指标（文档级口径：top 按首次出现去重，避免 nDCG>1）。
#[derive(Debug, Clone)]
pub struct RetrievalMetrics {
    pub recall: f64,
    pub precision: f64,
    pub mrr: f64,
    pub ndcg: f64,
    pub zero_hit: f64,
}

/// 聚合指标：均值 recall/precision/mrr/ndcg + zero-hit 率。
#[derive(Debug, Clone, Default)]
pub struct AggMetrics {
    pub recall: f64,
    pub precision: f64,
    pub mrr: f64,
    pub ndcg: f64,
    pub zero_hit: f64,
    pub n: usize,
}

/// 检索单查询指标。
/// `top`: 有序文档 id（已归一化到文档级）；`gold_ids`: 相关文档 id 集合。
pub fn retrieval_one(top: &[String], gold_ids: &std::collections::HashSet<String>, k: usize) -> RetrievalMetrics {
    let rel: std::collections::HashSet<&String> = gold_ids.iter().collect();
    // 文档级去重：按首次出现
    let mut seen: std::collections::HashSet<&String> = std::collections::HashSet::new();
    let mut topk: Vec<&String> = Vec::new();
    for item in top {
        if seen.insert(item) {
            topk.push(item);
            if topk.len() >= k {
                break;
            }
        }
    }
    let hits: Vec<&String> = topk.iter().filter(|t| rel.contains(*t)).copied().collect();
    let recall = if rel.is_empty() { 0.0 } else { hits.len() as f64 / rel.len() as f64 };
    let precision = if k == 0 { 0.0 } else { hits.len() as f64 / k as f64 };
    let mut mrr = 0.0;
    for (i, item) in topk.iter().enumerate() {
        if rel.contains(item) {
            mrr = 1.0 / (i as f64 + 1.0);
            break;
        }
    }
    let dcg: f64 = topk
        .iter()
        .enumerate()
        .map(|(i, item)| {
            // rank 从 1 → 分母 log2(rank+1)；i 从 0 → i+2
            if rel.contains(item) { 1.0 / (i as f64 + 2.0).log2() } else { 0.0 }
        })
        .sum();
    let nrel = rel.len().min(k);
    let idcg: f64 = (1..=nrel).map(|i| 1.0 / (i as f64 + 1.0).log2()).sum();
    let ndcg = if idcg > 0.0 { dcg / idcg } else { 0.0 };
    let zero_hit = if hits.is_empty() { 1.0 } else { 0.0 };
    RetrievalMetrics { recall, precision, mrr, ndcg, zero_hit }
}

/// 聚合检索指标。
pub fn retrieval_all(rows: &[RetrievalMetrics], k: usize) -> AggMetrics {
    let n = rows.len();
    let mut agg = AggMetrics { n, ..Default::default() };
    if n == 0 {
        return agg;
    }
    for r in rows {
        agg.recall += r.recall;
        agg.precision += r.precision;
        agg.mrr += r.mrr;
        agg.ndcg += r.ndcg;
        agg.zero_hit += r.zero_hit;
    }
    let nf = n as f64;
    agg.recall /= nf;
    agg.precision /= nf;
    agg.mrr /= nf;
    agg.ndcg /= nf;
    agg.zero_hit /= nf;
    let _ = k;
    agg
}

/// 维度指标：pred/gold 为 {id: dimension | None}。
/// 返回 per-dim P/R/F1 + macro-F1 + accuracy + coverage。
pub fn dim_metrics(
    pred: &HashMap<String, Option<String>>,
    gold: &HashMap<String, Option<String>>,
) -> (HashMap<String, (f64, f64, f64)>, f64, f64, f64) {
    let ids: Vec<&String> = gold.keys().collect();
    let mut dims: Vec<Option<String>> = gold.values().cloned().collect();
    dims.sort();
    dims.dedup();
    let mut per: HashMap<String, (f64, f64, f64)> = HashMap::new();
    for d in &dims {
        let Some(d) = d else { continue };
        let mut tp = 0usize;
        let mut fp = 0usize;
        let mut fn_ = 0usize;
        for k in &ids {
            let g = gold.get(*k).and_then(|x| x.clone());
            let p = pred.get(*k).and_then(|x| x.clone());
            if g.as_deref() == Some(d.as_str()) && p.as_deref() == Some(d.as_str()) {
                tp += 1;
            }
            if p.as_deref() == Some(d.as_str()) && g.as_deref() != Some(d.as_str()) {
                fp += 1;
            }
            if g.as_deref() == Some(d.as_str()) && p.as_deref() != Some(d.as_str()) {
                fn_ += 1;
            }
        }
        let p = if tp + fp > 0 { tp as f64 / (tp + fp) as f64 } else { 0.0 };
        let r = if tp + fn_ > 0 { tp as f64 / (tp + fn_) as f64 } else { 0.0 };
        let f1 = if p + r > 0.0 { 2.0 * p * r / (p + r) } else { 0.0 };
        per.insert(d.clone(), (p, r, f1));
    }
    let macro_f1 = if per.is_empty() {
        0.0
    } else {
        per.values().map(|(_, _, f1)| *f1).sum::<f64>() / per.len() as f64
    };
    let mut correct = 0usize;
    let mut covered = 0usize;
    for k in &ids {
        if pred.get(*k) == gold.get(*k) {
            correct += 1;
        }
        if pred.get(*k).and_then(|x| x.as_ref()).is_some() {
            covered += 1;
        }
    }
    let acc = if ids.is_empty() { 0.0 } else { correct as f64 / ids.len() as f64 };
    let cov = if ids.is_empty() { 0.0 } else { covered as f64 / ids.len() as f64 };
    (per, macro_f1, acc, cov)
}

/// 边指标：untyped + typed P/R/F1（无方向化）。
/// pred/gold: 三元组集合 (a, b, type)。
pub fn edge_metrics(
    pred: &[(String, String, String)],
    gold: &[(String, String, String)],
) -> (f64, f64, f64, f64, f64, f64) {
    let untyped = |es: &[(String, String, String)]| -> Vec<(String, String)> {
        let mut seen = std::collections::HashSet::new();
        let mut out = Vec::new();
        for (a, b, _) in es {
            let key = if a <= b { (a.clone(), b.clone()) } else { (b.clone(), a.clone()) };
            if seen.insert(key.clone()) {
                out.push(key);
            }
        }
        out
    };
    let (pu, gu) = (untyped(pred), untyped(gold));
    let pi = pu.iter().filter(|k| gu.contains(k)).count();
    let up = if pu.is_empty() { 0.0 } else { pi as f64 / pu.len() as f64 };
    let ur = if gu.is_empty() { 0.0 } else { pi as f64 / gu.len() as f64 };
    let uf1 = if up + ur > 0.0 { 2.0 * up * ur / (up + ur) } else { 0.0 };
    let ps: std::collections::HashSet<&(String, String, String)> = pred.iter().collect();
    let gs: std::collections::HashSet<&(String, String, String)> = gold.iter().collect();
    let si = ps.intersection(&gs).count();
    let tp = if ps.is_empty() { 0.0 } else { si as f64 / ps.len() as f64 };
    let tr = if gs.is_empty() { 0.0 } else { si as f64 / gs.len() as f64 };
    let tf1 = if tp + tr > 0.0 { 2.0 * tp * tr / (tp + tr) } else { 0.0 };
    (up, ur, uf1, tp, tr, tf1)
}
