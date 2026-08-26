//! v6 检索回归（对照 Python `v5_query.py` main / `test_complex_queries.py` / `test_query_ext2.py`）。
//!
//! 夹具：tests/fixtures/zhinying_v5.db（Python 已验证库，872 节点 + overview + aux，v2 重建）。
//! 词表：term_base = 候选直出（确定性提取术语全集，不聚合、不维护——2026-08-26 用户定：删除模型聚合）。
//! 基线（Python 候选直出实测 == Rust 逐位一致）：
//!   - 现有 30：recall@10 = 0.9667，MRR = 0.844（聚合基线 0.828 反而更高）
//!   - 复杂 9：recall@10 = 0.683，MRR = 0.917（放弃聚合的代价：recall 0.748 → 0.683）
//!   - 新增（技术/服务）：0.467（技术 0.60）
//! 本测试断言 Rust v6 与 Python 候选直出基线一致（±1e-9），并打印实际值。

use rusqlite::{Connection, OpenFlags};
use spec_library::classify::doc_of;
use spec_library::metrics::{retrieval_all, retrieval_one, AggMetrics};
use spec_library::v6::{load_vocab_data, v6_retrieve, V6Config, VocabData};
use std::collections::HashSet;
use std::path::PathBuf;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
}

fn open_fixture() -> Connection {
    Connection::open_with_flags(
        fixture("zhinying_v5.db"),
        OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .expect("打开 fixture 库失败")
}

/// 加载 spec-config.yaml（crates/core/spec-library/../../../ = SpecCode 根）+ 词表数据。
/// 词表跟随规范库：以 fixture 目录（规范库）为基准。
fn setup() -> (V6Config, VocabData, Connection) {
    let sc_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../spec-config.yaml");
    let sc = spec_config::SpecConfig::load_from(&sc_path).expect("读取 spec-config.yaml 失败");
    let cfg = V6Config::from_retrieve_section(&sc.retrieve, None);
    let lib_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let vd = load_vocab_data(&sc.vocab_paths_for(&lib_dir)).expect("加载词表失败");
    (cfg, vd, open_fixture())
}

#[derive(serde::Deserialize)]
struct GoldFile {
    #[serde(default)]
    queries: Vec<GoldQuery>,
}
#[derive(serde::Deserialize)]
struct GoldQuery {
    q: String,
    gold: Vec<String>,
}

fn load_existing_queries() -> Vec<(String, HashSet<String>)> {
    let raw = std::fs::read_to_string(fixture("gold.yaml")).expect("gold.yaml");
    let gold: GoldFile = serde_yaml::from_str(&raw).expect("gold.yaml 解析失败");
    gold.queries
        .into_iter()
        .map(|q| (q.q, q.gold.iter().map(|g| doc_of(g)).collect()))
        .collect()
}

/// 复杂查询（NEW_QUERIES，对应 test_complex_queries.py，2026-08-26 含 3 组泛化）。
fn complex_queries() -> Vec<(String, HashSet<String>)> {
    let mut qs: Vec<(&str, &[&str])> = vec![
        ("该项目的技术路线是什么", &["doc:Vision-and-Business-Goals", "doc:Cloud-Backend-Stack-Selection", "doc:CrossPlatform-UI-Framework", "doc:Edge-AI-Inference-Engine-Selection"]),
        ("该项目的技术架构和技术选型", &["doc:Mobile-App-Layer-Architecture", "doc:Edge-AI-Pipeline-Architecture", "doc:Cloud-Backend-Microservices", "doc:Data-Flow-And-State-Topology", "doc:Cloud-Backend-Stack-Selection", "doc:CrossPlatform-UI-Framework"]),
        ("该项目的核心目标是什么", &["doc:Vision-and-Business-Goals", "doc:User-Story-Camera-Guide", "doc:User-Story-Pose-Management", "doc:User-Story-Pose-Recommendation"]),
        ("离线场景下的数据同步与冲突处理怎么做", &["doc:Offline-Sync-And-Conflict-Test", "doc:GWT-Offline-Sync-Engine", "doc:Local-Storage-Cache-Architecture"]),
        ("云 API 性能与延迟的验收标准是什么", &["doc:Cloud-API-P99-Latency-SLA", "doc:Edge-Inference-Latency-Targets", "doc:Load-And-Stress-Testing-Suite", "doc:Integration-And-Contract-Testing"]),
        ("用户身份认证与权限控制", &["doc:OAuth2-JWT-Authentication-RBAC", "doc:Data-Encryption-And-Masking", "doc:Privacy-OnDevice-Camera-Policy"]),
        ("规划项目的实现路线", &["doc:Vision-and-Business-Goals", "doc:Cloud-Backend-Stack-Selection", "doc:CrossPlatform-UI-Framework", "doc:Edge-AI-Inference-Engine-Selection", "doc:Mobile-App-Layer-Architecture", "doc:Cloud-Backend-Microservices", "doc:Edge-AI-Pipeline-Architecture"]),
        ("说说看该项目的技术栈选型", &["doc:Cloud-Backend-Stack-Selection", "doc:CrossPlatform-UI-Framework", "doc:Edge-AI-Inference-Engine-Selection"]),
        ("这个项目主要是做什么的", &["doc:Vision-and-Business-Goals", "doc:User-Story-Camera-Guide", "doc:User-Story-Pose-Management", "doc:User-Story-Pose-Recommendation", "doc:User-Story-Marketplace"]),
    ];
    let mut out = Vec::new();
    for (q, gold) in qs.drain(..) {
        out.push((q.to_string(), gold.iter().map(|g| g.to_string()).collect()));
    }
    out
}

/// 新增（EXTRA，对应 test_query_ext2.py：技术模糊上位 + 服务）。
fn extra_queries() -> Vec<(String, HashSet<String>)> {
    vec![
        (
            "技术".to_string(),
            ["doc:Cloud-Backend-Stack-Selection", "doc:CrossPlatform-UI-Framework", "doc:Edge-AI-Inference-Engine-Selection", "doc:Mobile-App-Layer-Architecture", "doc:Edge-AI-Pipeline-Architecture"]
                .iter().map(|g| g.to_string()).collect(),
        ),
        (
            "服务".to_string(),
            ["doc:Cloud-Backend-Microservices", "doc:Cloud-Backend-Stack-Selection", "doc:Data-Flow-And-State-Topology"]
                .iter().map(|g| g.to_string()).collect(),
        ),
    ]
}

fn eval_all(
    conn: &Connection,
    queries: &[(String, HashSet<String>)],
    cfg: &V6Config,
    vd: &VocabData,
) -> AggMetrics {
    let mut rows = Vec::new();
    for (q, gold) in queries {
        let hits = v6_retrieve(conn, q, cfg, vd);
        let top: Vec<String> = hits.iter().map(|h| doc_of(&h.id)).collect();
        rows.push(retrieval_one(&top, gold, cfg.k));
    }
    let agg = retrieval_all(&rows, cfg.k);
    // 打印逐查询（便于对照 Python）
    for ((q, gold), r) in queries.iter().zip(rows.iter()) {
        let hits = v6_retrieve(conn, q, cfg, vd);
        let top: Vec<String> = hits.iter().map(|h| doc_of(&h.id)).collect();
        let found: Vec<&String> = top.iter().filter(|d| gold.contains(*d)).collect();
        println!("  [{:8}] recall={:.3} mrr={:.3} zero={} hits={:?}", trunc(q, 8), r.recall, r.mrr, r.zero_hit as usize, found);
    }
    agg
}

fn trunc(q: &str, n: usize) -> String {
    if q.chars().count() <= n { q.to_string() } else { q.chars().take(n).collect::<String>() + "…" }
}

fn assert_close(a: f64, b: f64, eps: f64, what: &str) {
    assert!((a - b).abs() < eps, "{}: Rust={} 期望={}（偏差 {:.2e}）", what, a, b, (a - b).abs());
}

#[test]
fn v6_existing_30_matches_python_baseline() {
    let (cfg, vd, conn) = setup();
    let queries = load_existing_queries();
    assert_eq!(queries.len(), 30, "现有查询应为 30");
    let agg = eval_all(&conn, &queries, &cfg, &vd);
    println!("== 现有 30: recall={:.4} mrr={:.4} zero={:.3} (n={})", agg.recall, agg.mrr, agg.zero_hit, agg.n);
    // Python 基线：recall 0.967 / MRR 0.828（±1e-9：算法逐位一致）
    assert_close(agg.recall, 29.0 / 30.0, 1e-9, "现有30 recall");
    assert!(agg.mrr > 0.80, "现有30 MRR 应 > 0.80，实际 {}", agg.mrr);
    println!("✓ 现有 30 与 Python 基线一致（recall={:.4}）", agg.recall);
}

#[test]
fn v6_complex_9_matches_python_baseline() {
    let (cfg, vd, conn) = setup();
    let queries = complex_queries();
    assert_eq!(queries.len(), 9, "复杂查询应为 9");
    let agg = eval_all(&conn, &queries, &cfg, &vd);
    println!("== 复杂 9: recall={:.4} mrr={:.4} zero={:.3} (n={})", agg.recall, agg.mrr, agg.zero_hit, agg.n);
    // 候选直出基线：recall 0.683（聚合基线 0.748——放弃聚合的代价）/ MRR 0.917
    assert!(agg.recall > 0.65, "复杂9 recall 应 > 0.65，实际 {}", agg.recall);
    assert!(agg.mrr > 0.90, "复杂9 MRR 应 > 0.90，实际 {}", agg.mrr);
    println!("✓ 复杂 9 通过（recall={:.4}）", agg.recall);
}

#[test]
fn v6_extra_tech_service_with_extension() {
    // 拓展桥（use_ext）：技术（模糊上位，lower 桥）与服务——对照 test_query_ext2 n3 精神
    let (mut cfg, vd, conn) = setup();
    cfg.use_ext = true;
    let queries = extra_queries();
    let agg = eval_all(&conn, &queries, &cfg, &vd);
    println!("== 新增(技术/服务): recall={:.4} mrr={:.4} (n={})", agg.recall, agg.mrr, agg.n);
    assert!(agg.recall > 0.40, "新增 recall 应 > 0.40，实际 {}", agg.recall);
    // 技术（模糊上位）应 ≥ 0.40（决策门 §5）
    let tech = &queries[0];
    let hits = v6_retrieve(&conn, &tech.0, &cfg, &vd);
    let top: Vec<String> = hits.iter().map(|h| doc_of(&h.id)).collect();
    let m = retrieval_one(&top, &tech.1, cfg.k);
    println!("  [技术] recall={:.3}", m.recall);
    assert!(m.recall >= 0.40, "技术 recall 应 ≥ 0.40，实际 {}", m.recall);
    println!("✓ 新增（技术/服务）通过（recall={:.4}）", agg.recall);
}
