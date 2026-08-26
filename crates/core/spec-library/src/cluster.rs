//! 簇提取 + 消费协议 v2 YAML 渲染（主文档 §4.3）。
//!
//! 相关节按文档分簇：簇 ≥2 成簇壳（kind: cluster + sections 导航）/ =1 单节点壳。
//! 排序混排 top-k → YAML 条目（单节点：id/dimension/name/brief/key_point；
//! 簇：id: cluster:D + kind + related_count + brief + key_point + sections）。
//! 判真材料 = brief/key_points（来自 overview，治过量读）；read 定向精读核。

use crate::classify::doc_of;
use crate::text::token_count;
use crate::v6::{self, V6Config, VocabData};
use rusqlite::Connection;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

const KEY_POINTS_MAX: usize = 4;
const SECTIONS_MAX: usize = 4;
const BRIEF_MAX_TOK: usize = 90;
/// aux 分两类：噪音（完全排除）vs 判真（概述/执行摘要，保留——文档主题最强提炼）。
const NOISE_AUX: &[&str] = &[
    "变更记录", "变更日志", "修订历史", "版本历史", "修改记录", "更新记录",
    "附录", "关联文档", "术语定义",
];

fn tok(s: &str) -> usize {
    token_count(s)
}

fn yaml_escape(s: &str) -> String {
    s.replace('\n', " ").trim().to_string()
}

/// 按 token 截断 brief（取前段，保持语义完整到句末）。
fn clip_brief(b: &str, max_tok: usize) -> String {
    let b = yaml_escape(b);
    if tok(&b) <= max_tok {
        return b;
    }
    let mut out = String::new();
    for seg in b.replace('。', "。\n").split('\n') {
        if tok(&format!("{}{}", out, seg)) > max_tok {
            break;
        }
        out.push_str(seg);
    }
    if out.is_empty() {
        b.chars().take(max_tok * 2).collect()
    } else {
        out
    }
}

fn parse_ov(ov: &str) -> HashMap<String, Value> {
    if ov.is_empty() {
        return HashMap::new();
    }
    serde_json::from_str(ov).unwrap_or_default()
}

fn ov_brief(d: &HashMap<String, Value>) -> String {
    d.get("brief").and_then(|v| v.as_str()).unwrap_or("").to_string()
}

fn ov_key_points(d: &HashMap<String, Value>) -> Vec<String> {
    d.get("key_points")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(yaml_escape)).collect())
        .unwrap_or_default()
}

fn is_noise_aux(conn: &Connection, nid: &str) -> bool {
    let name: Option<String> = conn
        .query_row("SELECT name FROM nodes WHERE id=?1", [nid], |r| r.get(0))
        .ok();
    name.map(|n| NOISE_AUX.iter().any(|k| n.contains(k))).unwrap_or(false)
}

/// 信号分数（cover + 0.4·density + 0.1·struct 归一化）。
fn nscore(sig: &HashMap<String, (f64, f64, usize, usize)>, nid: &str) -> f64 {
    let cm = sig.values().map(|v| v.0).fold(0.0, f64::max);
    let dm = sig.values().map(|v| v.1).fold(0.0, f64::max);
    let sm = sig.values().map(|v| v.3).fold(0usize, usize::max);
    if let Some(&(cv, dn, _kw, st)) = sig.get(nid) {
        let cn = if cm > 0.0 { cv / cm } else { 0.0 };
        let dn_ = if dm > 0.0 { dn / dm } else { 0.0 };
        let sn = if sm > 0 { st as f64 / sm as f64 } else { 0.0 };
        cn + 0.4 * dn_ + 0.1 * sn
    } else {
        0.0
    }
}

/// 相关节按文档分簇（排除噪音 aux + 文档节点自身）→ (簇, 单节)。
/// 簇 = (doc_id, [相关节 nid 按分排序])；单节 = [nid]。
pub fn build_clusters(
    conn: &Connection,
    sig: &HashMap<String, (f64, f64, usize, usize)>,
) -> (Vec<(String, Vec<String>)>, Vec<String>) {
    let aux = v6::aux_set(conn);
    let mut by_doc: HashMap<String, Vec<String>> = HashMap::new();
    for nid in sig.keys() {
        if aux.contains(nid) && is_noise_aux(conn, nid) {
            continue; // 只排除噪音 aux；概述类保留（判真材料）
        }
        if nid == &doc_of(nid) {
            continue; // 文档节点自身排除（簇=文档，重复）
        }
        by_doc.entry(doc_of(nid)).or_default().push(nid.clone());
    }
    let mut clusters: Vec<(String, Vec<String>)> = Vec::new();
    let mut singles: Vec<String> = Vec::new();
    for (d, mut members) in by_doc {
        members.sort_by(|a, b| {
            nscore(sig, b)
                .partial_cmp(&nscore(sig, a))
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.cmp(b))
        });
        if members.len() >= 2 {
            clusters.push((d, members));
        } else {
            singles.push(members[0].clone());
        }
    }
    (clusters, singles)
}

/// 单节点壳 YAML（§4.3：id/dimension/name/brief/key_point）。
pub fn render_single(conn: &Connection, nid: &str) -> String {
    let row: Option<(Option<String>, String, Option<String>)> = conn
        .query_row(
            "SELECT dimension,name,overview FROM nodes WHERE id=?1",
            [nid],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .ok();
    let (dim, name, ov) = row.unwrap_or((None, String::new(), None));
    let d = parse_ov(ov.as_deref().unwrap_or(""));
    let brief = clip_brief(&ov_brief(&d), BRIEF_MAX_TOK);
    let kps: Vec<String> = ov_key_points(&d).into_iter().take(KEY_POINTS_MAX).collect();
    let mut lines = vec![
        format!("- id: {}", nid),
        format!("  dimension: {}", dim.unwrap_or_else(|| "∅".to_string())),
        format!("  name: {}", yaml_escape(&name)),
    ];
    if !brief.is_empty() {
        lines.push(format!("  brief: {}", brief));
    }
    for kp in kps {
        lines.push(format!("  key_point: {}", kp));
    }
    lines.join("\n")
}

/// 簇壳 YAML（§4.3：基本 + kind + related_count + sections 导航）。
pub fn render_cluster(conn: &Connection, d: &str, members: &[String]) -> String {
    let row: Option<(Option<String>, String, Option<String>)> = conn
        .query_row("SELECT dimension,name,overview FROM nodes WHERE id=?1", [d], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .ok();
    let (dim, name, doc_ov) = row.unwrap_or((None, String::new(), None));
    let ddoc = parse_ov(doc_ov.as_deref().unwrap_or(""));
    let mut brief = clip_brief(&ov_brief(&ddoc), BRIEF_MAX_TOK);
    // key_points：相关节聚合去重，严格 cap KEY_POINTS_MAX
    let mut seen: HashSet<String> = HashSet::new();
    let mut kps: Vec<String> = Vec::new();
    for nid in members {
        let ov: Option<String> = conn
            .query_row("SELECT overview FROM nodes WHERE id=?1", [nid], |r| r.get(0))
            .ok();
        for k in ov_key_points(&parse_ov(ov.as_deref().unwrap_or(""))) {
            if !k.is_empty() && seen.insert(k.clone()) {
                kps.push(k);
                if kps.len() >= KEY_POINTS_MAX {
                    break;
                }
            }
        }
        if kps.len() >= KEY_POINTS_MAX {
            break;
        }
    }
    if kps.is_empty() {
        kps = ov_key_points(&ddoc).into_iter().take(KEY_POINTS_MAX).collect();
    }
    if brief.is_empty() {
        let best_ov: Option<String> = conn
            .query_row("SELECT overview FROM nodes WHERE id=?1", [&members[0]], |r| r.get(0))
            .ok();
        brief = clip_brief(&ov_brief(&parse_ov(best_ov.as_deref().unwrap_or(""))), BRIEF_MAX_TOK);
    }
    let mut lines = vec![
        format!("- id: cluster:{}", d),
        "  kind: cluster".to_string(),
        format!("  dimension: {}", dim.unwrap_or_else(|| "∅".to_string())),
        format!("  name: {}", yaml_escape(&name)),
        format!("  related_count: {}", members.len()),
    ];
    if !brief.is_empty() {
        lines.push(format!("  brief: {}", brief));
    }
    for kp in kps {
        lines.push(format!("  key_point: {}", kp));
    }
    lines.push("  sections:".to_string());
    for nid in members.iter().take(SECTIONS_MAX) {
        let sn: String = conn
            .query_row("SELECT name FROM nodes WHERE id=?1", [nid], |r| r.get(0))
            .unwrap_or_default();
        lines.push(format!("    - id: {}", nid));
        lines.push(format!("      name: {}", yaml_escape(&sn)));
    }
    lines.join("\n")
}

/// 消费协议 v2：v6 信号 → 簇/单节 → 排序混排 → YAML 条目列表。
pub fn retrieve_cluster_yaml(
    conn: &Connection,
    query: &str,
    cfg: &V6Config,
    vd: &VocabData,
    k: usize,
) -> Vec<String> {
    let sig = v6::v6_signals(conn, query, cfg, vd);
    if sig.is_empty() {
        return Vec::new();
    }
    let (clusters, singles) = build_clusters(conn, &sig);
    // 簇分 = 最高节分 + 0.1·min(节数,5)；单节分 = 节分
    let mut items: Vec<(f64, &str, &str, Vec<String>)> = Vec::new();
    for (d, members) in &clusters {
        let top = members.iter().map(|n| nscore(&sig, n)).fold(0.0, f64::max);
        let cscore = top + 0.1 * (members.len().min(5) as f64);
        items.push((cscore, "cluster", d, members.clone()));
    }
    for n in &singles {
        items.push((nscore(&sig, n), "single", n, vec![n.clone()]));
    }
    items.sort_by(|a, b| {
        b.0.partial_cmp(&a.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.2.cmp(b.2))
    });
    let mut out = Vec::new();
    for (score, typ, d, members) in items.into_iter().take(k) {
        let _ = score;
        if typ == "cluster" {
            out.push(render_cluster(conn, d, &members));
        } else {
            out.push(render_single(conn, d));
        }
    }
    out
}
