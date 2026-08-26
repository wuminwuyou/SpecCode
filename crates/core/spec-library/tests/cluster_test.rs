//! 簇提取 + 消费协议 v2 YAML 渲染回归（§4.3，对照 Python `test_cluster.py`）。
//! 夹具：tests/fixtures/zhinying_v5.db（Python 已验证库，含 overview 判真材料）+ 词表（候选直出）。

use rusqlite::{Connection, OpenFlags};
use spec_library::cluster::{build_clusters, retrieve_cluster_yaml, render_cluster, render_single};
use spec_library::text::token_count;
use spec_library::v6::{load_vocab_data, v6_signals, V6Config, VocabData};
use std::path::PathBuf;

fn setup() -> (V6Config, VocabData, Connection) {
    let lib_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let sc_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../spec-config.yaml");
    let sc = spec_config::SpecConfig::load_from(&sc_path).expect("spec-config.yaml");
    let cfg = V6Config::from_retrieve_section(&sc.retrieve, None);
    let vd = load_vocab_data(&sc.vocab_paths_for(&lib_dir)).expect("词表");
    let conn = Connection::open_with_flags(
        lib_dir.join("zhinying_v5.db"),
        OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .expect("fixture 库");
    (cfg, vd, conn)
}

#[test]
fn cluster_yaml_mixes_cluster_and_single() {
    let (cfg, vd, conn) = setup();
    // 复杂查询：技术栈选型 → 多个相关文档 → 簇壳为主
    let yamls = retrieve_cluster_yaml(&conn, "说说看该项目的技术栈选型", &cfg, &vd, 8);
    assert!(!yamls.is_empty(), "应返回条目");
    let n_cluster = yamls.iter().filter(|y| y.contains("kind: cluster")).count();
    assert!(n_cluster >= 1, "复杂查询应产出簇壳，实际 {}", n_cluster);
    // 簇壳含 sections 导航
    let cluster = yamls.iter().find(|y| y.contains("kind: cluster")).unwrap();
    assert!(cluster.contains("  sections:"), "簇壳应含 sections 导航");
    assert!(cluster.contains("  brief:"), "簇壳应含 brief（判真材料）");
    assert!(cluster.contains("  key_point:"), "簇壳应含 key_point");
    // token 预算：单条 ≤ ~300（设计：单节点 ~104 / 簇壳 ~200-280）
    for y in &yamls {
        assert!(token_count(y) <= 320, "条目超预算: {} tok", token_count(y));
    }
    // 总数 ≤ 2500（设计 10 条预算，这里 k=8）
    let total: usize = yamls.iter().map(|y| token_count(y)).sum();
    assert!(total <= 2500, "query 总 token 超预算: {}", total);
}

#[test]
fn build_clusters_splits_by_doc_and_filters_aux() {
    let (cfg, vd, conn) = setup();
    let sig = v6_signals(&conn, "说说看该项目的技术栈选型", &cfg, &vd);
    assert!(!sig.is_empty(), "信号不应为空");
    let (clusters, singles) = build_clusters(&conn, &sig);
    // 每个簇成员都是同一文档的节（非文档节点自身）
    for (d, members) in &clusters {
        assert!(members.len() >= 2, "簇应 ≥2 节");
        for m in members {
            let doc = spec_library::classify::doc_of(m);
            assert_eq!(&doc, d, "簇成员应属同一文档");
        }
    }
    // 噪声 aux（变更记录等）不应出现在簇里
    for (_, members) in &clusters {
        for m in members {
            let name: String = conn
                .query_row("SELECT name FROM nodes WHERE id=?1", [m], |r| r.get(0))
                .unwrap_or_default();
            assert!(!name.contains("变更记录") && !name.contains("附录"), "噪声 aux 不应入簇: {}", name);
        }
    }
    let _ = singles;
}

#[test]
fn single_node_shell_has_brief_keypoints() {
    let (cfg, vd, conn) = setup();
    let sig = v6_signals(&conn, "省电机制", &cfg, &vd);
    let (_, singles) = build_clusters(&conn, &sig);
    // 省电机制：Battery 文档相关节可能 <2 → 单节点
    for s in &singles {
        let y = render_single(&conn, s);
        assert!(y.starts_with("- id:"), "单节点壳应以 - id: 开头");
        let _ = y;
    }
    // 直接渲染一个真实单节点验证字段
    if let Some(s) = singles.first() {
        let y = render_single(&conn, s);
        assert!(y.contains("  dimension:"), "单节点壳应含 dimension");
        assert!(y.contains("  name:"), "单节点壳应含 name");
    }
}

#[test]
fn cluster_render_valid_yaml_shape() {
    let (cfg, vd, conn) = setup();
    let sig = v6_signals(&conn, "说说看该项目的技术栈选型", &cfg, &vd);
    let (clusters, _) = build_clusters(&conn, &sig);
    if let Some((d, members)) = clusters.first() {
        let y = render_cluster(&conn, d, members);
        assert!(y.contains("kind: cluster"), "应标记 kind: cluster");
        assert!(y.contains("related_count:"), "应含 related_count");
        assert!(y.contains("  sections:"), "应含 sections");
    }
}
