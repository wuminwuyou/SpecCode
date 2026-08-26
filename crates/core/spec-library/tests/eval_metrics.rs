//! L1 指标纯函数单测（对应 Python `tests/test_metrics.py`，§7.4 金样例，手算期望值）。
//! 硬门：本层不过 → 禁止跑梯子（尺子未校准）。

use spec_library::metrics::{dim_metrics, edge_metrics, retrieval_all, retrieval_one};
use spec_library::text::token_count;
use std::collections::{HashMap, HashSet};

fn set(items: &[&str]) -> HashSet<String> {
    items.iter().map(|s| s.to_string()).collect()
}

fn s(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

#[test]
fn case_a_all_hit_top() {
    // [FR-001, OPS-004] → recall=1, precision=1, mrr=1, ndcg=1, zero=0
    let m = retrieval_one(&s(&["FR-001", "OPS-004"]), &set(&["FR-001", "OPS-004"]), 2);
    assert!((m.recall - 1.0).abs() < 1e-6);
    assert!((m.precision - 1.0).abs() < 1e-6);
    assert!((m.mrr - 1.0).abs() < 1e-6);
    assert!((m.ndcg - 1.0).abs() < 1e-6);
    assert!((m.zero_hit - 0.0).abs() < 1e-6);
}

#[test]
fn case_b_gold_set_semantics() {
    // [OPS-004, FR-001] → 首个相关在 rank1 → MRR=1.0（gold 是集合，无顺序假设）
    let m = retrieval_one(&s(&["OPS-004", "FR-001"]), &set(&["FR-001", "OPS-004"]), 2);
    assert!((m.mrr - 1.0).abs() < 1e-6);
    assert!((m.recall - 1.0).abs() < 1e-6);
}

#[test]
fn case_c_partial() {
    // [QA-012, FR-001] → recall=0.5, precision=0.5, mrr=0.5, ndcg=0.3869, zero=0
    let m = retrieval_one(&s(&["QA-012", "FR-001"]), &set(&["FR-001", "OPS-004"]), 2);
    assert!((m.recall - 0.5).abs() < 1e-6);
    assert!((m.precision - 0.5).abs() < 1e-6);
    assert!((m.mrr - 0.5).abs() < 1e-6);
    let ndcg_expect = (1.0 / 3f64.log2()) / (1.0 + 1.0 / 3f64.log2());
    assert!((m.ndcg - ndcg_expect).abs() < 1e-6, "ndcg={}", m.ndcg);
    assert!((m.zero_hit - 0.0).abs() < 1e-6);
}

#[test]
fn case_d_zero_hit() {
    // [QA-012, ARCH-003] → recall=0, mrr=0, ndcg=0, zero=1
    let m = retrieval_one(&s(&["QA-012", "ARCH-003"]), &set(&["FR-001", "OPS-004"]), 2);
    assert!((m.recall - 0.0).abs() < 1e-6);
    assert!((m.mrr - 0.0).abs() < 1e-6);
    assert!((m.ndcg - 0.0).abs() < 1e-6);
    assert!((m.zero_hit - 1.0).abs() < 1e-6);
}

#[test]
fn all_aggregation() {
    let per = [
        retrieval_one(&s(&["FR-001", "OPS-004"]), &set(&["FR-001", "OPS-004"]), 2),
        retrieval_one(&s(&["QA-012", "ARCH-003"]), &set(&["FR-001", "OPS-004"]), 2),
    ];
    let agg = retrieval_all(&per, 2);
    assert!((agg.recall - 0.5).abs() < 1e-6);
    assert!((agg.mrr - 0.5).abs() < 1e-6);
    assert!((agg.zero_hit - 0.5).abs() < 1e-6);
}

#[test]
fn edge_metrics_typed_and_untyped() {
    let pred = vec![
        ("a".to_string(), "b".to_string(), "implements".to_string()),
        ("a".to_string(), "c".to_string(), "references".to_string()),
    ];
    let gold = vec![("a".to_string(), "b".to_string(), "implements".to_string())];
    let (up, ur, uf1, tp, tr, tf1) = edge_metrics(&pred, &gold);
    assert!((tp - 0.5).abs() < 1e-6);
    assert!((tr - 1.0).abs() < 1e-6);
    assert!((tf1 - 2.0 / 3.0).abs() < 1e-6);
    assert!((up - 0.5).abs() < 1e-6);
    assert!((ur - 1.0).abs() < 1e-6);
    assert!((uf1 - 2.0 / 3.0).abs() < 1e-6);
}

#[test]
fn dim_metrics_macro_f1() {
    let gold: HashMap<String, Option<String>> = [
        ("d1", "product"),
        ("d2", "architecture"),
        ("d3", "architecture"),
        ("d4", "operations"),
        ("d5", "quality"),
    ]
    .iter()
    .map(|(k, v)| (k.to_string(), Some(v.to_string())))
    .collect();
    let pred: HashMap<String, Option<String>> = [
        ("d1", "product"),
        ("d2", "architecture"),
        ("d3", "architecture"),
        ("d4", "architecture"), // d4 误判
        ("d5", "quality"),
    ]
    .iter()
    .map(|(k, v)| (k.to_string(), Some(v.to_string())))
    .collect();
    let (per, macro_f1, acc, cov) = dim_metrics(&pred, &gold);
    let (_, _, arch_f1) = per.get("architecture").unwrap();
    let (_, _, ops_f1) = per.get("operations").unwrap();
    let (_, _, product_f1) = per.get("product").unwrap();
    let (_, _, quality_f1) = per.get("quality").unwrap();
    assert!((arch_f1 - 0.8).abs() < 1e-6);
    assert!((ops_f1 - 0.0).abs() < 1e-6);
    assert!((macro_f1 - (1.0 + 0.8 + 0.0 + 1.0) / 4.0).abs() < 1e-6);
    assert!((acc - 0.8).abs() < 1e-6);
    assert!((cov - 1.0).abs() < 1e-6);
    assert!((product_f1 - 1.0).abs() < 1e-6);
    assert!((quality_f1 - 1.0).abs() < 1e-6);
}

#[test]
fn token_count_fixed() {
    assert_eq!(token_count("abc"), 1); // ceil(3/4)
    assert_eq!(token_count("登录"), 2); // 2 CJK
    assert_eq!(token_count("登录abc"), 3); // 2 + ceil(3/4)
    assert_eq!(token_count(""), 0);
}
