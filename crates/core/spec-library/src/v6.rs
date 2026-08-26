//! v6 检索管线（《规范库建库与查询.md》§4.2 1a+1b）。
//!
//! 管线：术语识别（受控词 ×2 + 概念映射 + 2-gram）→ 双 cover（L2 子串命中 + 标签命中归一化）
//!       → 打分 score = cover + 0.4·density + 0.1·struct（池内 min-max）
//!       → aux 降权（priority='aux' × 0.3）+ 多样性 cap（每文档 ≤2）→ top-k。
//!
//! 确定性不变式：本模块零 LLM（词表/拓展表为建库期微模型产物，随规范库走，见 spec-config vocab）。
//! 确定性细节：tiebreak 排序、aux 乘法降权、cap 顺序——回归指标见 tests/v6_regression.rs。

use crate::classify::doc_of;
use rusqlite::Connection;
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// 2-gram 停用字：bg 含任一即滤（含重复字「么」）。
const STOP_CHAR: &str = "的是么么怎该项目与和下做处哪里些这个就对不也了在都有其";

/// 概念映射（CONCEPT_MAP，查询词提取用）：用户"概念词" → 库内"概念词"（治词面鸿沟）。
/// 只放精确概念词（不放"路线/实现"等泛子串，避免与长概念重复扩展）。
const CONCEPT_MAP: &[(&str, &[&str])] = &[
    ("技术路线", &["技术选型", "技术栈", "架构", "选型", "框架"]),
    ("实现路线", &["技术选型", "架构", "微服务", "数据流", "分层架构", "模块划分"]),
    ("核心目标", &["目标", "定位", "产品愿景", "业务目标"]),
    ("技术栈选型", &["技术选型", "选型"]),
    ("技术架构", &["架构", "微服务", "数据流"]),
    ("技术选型", &["选型", "技术栈"]),
    ("离线同步", &["离线包", "同步", "缓存", "冲突处理"]),
    ("数据同步", &["同步", "冲突", "离线包"]),
    ("性能验收", &["性能目标", "延迟", "验收标准", "压测"]),
    ("权限控制", &["认证", "授权", "RBAC", "权限"]),
];

/// v6 检索配置。
#[derive(Debug, Clone)]
pub struct V6Config {
    pub k: usize,               // 返回条数
    pub w_density: f64,         // 0.4（词频密度）
    pub w_struct: f64,          // 0.1（结构位置）
    pub aux_w: f64,             // 0.3（aux 节乘法降权；<1 启用）
    pub cap: usize,             // 2（每文档最多节点数）
    pub use_ext: bool,          // 拓展桥（syn/lower 换词+下位）
    pub ext_min_terms: usize,   // 3（条件触发：有效词 < 阈值才桥）
    pub ext_trigger_total: bool, // true='total'（ctrl+bg 数）；false='ctrl'
    pub w_kw: f64,              // 0（标签分权重，默认不启用）
}

impl Default for V6Config {
    fn default() -> Self {
        V6Config {
            k: 10,
            w_density: 0.4,
            w_struct: 0.1,
            aux_w: 0.3,
            cap: 2,
            use_ext: false,
            ext_min_terms: 3,
            ext_trigger_total: true,
            w_kw: 0.0,
        }
    }
}

impl V6Config {
    /// 从 spec-config `retrieve` 节构造（`k_override` 覆盖 top_k，供 CLI --top-k）。
    pub fn from_retrieve_section(r: &spec_config::RetrieveSection, k_override: Option<usize>) -> V6Config {
        V6Config {
            k: k_override.unwrap_or(r.top_k),
            w_density: r.w_density,
            w_struct: r.w_struct,
            aux_w: r.aux_weight,
            cap: r.diversity_cap,
            use_ext: r.use_ext,
            ext_min_terms: r.ext_min_terms,
            ext_trigger_total: r.ext_trigger == "total",
            w_kw: r.w_kw,
        }
    }
}

/// 检索命中卡片。
#[derive(Debug, Clone)]
pub struct V6Hit {
    pub id: String,
    pub kind: String,
    pub dimension: Option<String>,
    pub name: String,
    pub path: String,
    pub summary: String,
    pub overview: Option<String>,
    pub strength: Option<String>,
    pub parent: Option<String>,
}

/// 受控词表（term_base.json：groups + singletons，建库期从规范原文提取的产物）。
#[derive(Debug, Clone)]
struct Vocab {
    /// (canonical, [canonical] + members)——canonical 自身并入 members（含重复）。
    groups: Vec<(String, Vec<String>)>,
    singletons: Vec<String>,
}

fn load_vocab_file(path: &Path) -> anyhow::Result<Vocab> {
    let raw = std::fs::read_to_string(path)
        .map_err(|e| anyhow::anyhow!("读取词表 {} 失败: {}", path.display(), e))?;
    let v: serde_json::Value =
        serde_json::from_str(&raw).map_err(|e| anyhow::anyhow!("词表 {} 非合法 JSON: {}", path.display(), e))?;
    let groups = v
        .get("groups")
        .and_then(|g| g.as_object())
        .map(|m| {
            m.iter()
                .map(|(c, members)| {
                    let members: Vec<String> = members
                        .as_array()
                        .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
                        .unwrap_or_default();
                    let mut full = vec![c.clone()];
                    full.extend(members);
                    (c.clone(), full)
                })
                .collect()
        })
        .unwrap_or_default();
    let singletons = v
        .get("singletons")
        .and_then(|s| s.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
        .unwrap_or_default();
    Ok(Vocab { groups, singletons })
}

/// 拓展表（extension_syn_n3 + extension_lower_n3，模型产物，查询桥）。
#[derive(Debug, Clone, Default)]
struct ExtTable {
    syn: HashMap<String, Vec<String>>,
    lower: HashMap<String, Vec<String>>,
}

fn load_ext_file(path: &Path) -> anyhow::Result<HashMap<String, Vec<String>>> {
    let raw = std::fs::read_to_string(path)
        .map_err(|e| anyhow::anyhow!("读取拓展表 {} 失败: {}", path.display(), e))?;
    let v: serde_json::Value =
        serde_json::from_str(&raw).map_err(|e| anyhow::anyhow!("拓展表 {} 非合法 JSON: {}", path.display(), e))?;
    v.as_object()
        .map(|m| {
            m.into_iter()
                .map(|(c, vals)| {
                    let vals = vals
                        .as_array()
                        .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
                        .unwrap_or_default();
                    (c.clone(), vals)
                })
                .collect()
        })
        .ok_or_else(|| anyhow::anyhow!("拓展表 {} 顶层应为 JSON 对象", path.display()))
}

/// 词表数据（术语识别词表 + 拓展表），由调用方按 spec-config 路径加载。
#[derive(Debug, Clone)]
pub struct VocabData {
    vocab: Vocab,
    ext: ExtTable,
}

impl VocabData {
    /// 空词表（无 term_base/拓展表时降级：查询只靠 2-gram + CONCEPT_MAP）。
    pub fn empty() -> VocabData {
        VocabData {
            vocab: Vocab { groups: Vec::new(), singletons: Vec::new() },
            ext: ExtTable { syn: HashMap::new(), lower: HashMap::new() },
        }
    }
}

/// 从 spec-config 的 vocab 路径加载词表数据（term_base + extension_syn/lower）。
pub fn load_vocab_data(vp: &spec_config::VocabPaths) -> anyhow::Result<VocabData> {
    Ok(VocabData {
        vocab: load_vocab_file(&vp.term_base)?,
        ext: ExtTable {
            syn: load_ext_file(&vp.extension_syn)?,
            lower: load_ext_file(&vp.extension_lower)?,
        },
    })
}

/// 祖先链 {nid: [自身名, 父名, ..., 文档名]}（结构位置信号，"在正确的章节下"）。
fn ancestors(conn: &Connection) -> HashMap<String, Vec<String>> {
    let mut by_id: HashMap<String, (Option<String>, String)> = HashMap::new();
    if let Ok(mut st) = conn.prepare("SELECT id, parent, name FROM nodes") {
        if let Ok(rows) = st.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, String>(2)?))
        }) {
            for row in rows.flatten() {
                by_id.insert(row.0, (row.1, row.2));
            }
        }
    }
    let mut anc: HashMap<String, Vec<String>> = HashMap::new();
    let nids: Vec<String> = by_id.keys().cloned().collect();
    for nid in nids {
        let mut chain: Vec<String> = Vec::new();
        let mut cur = Some(nid.clone());
        let mut seen: HashSet<String> = HashSet::new();
        while let Some(c) = cur {
            if !seen.insert(c.clone()) {
                break;
            }
            if let Some((p, name)) = by_id.get(&c) {
                if !name.is_empty() {
                    chain.push(name.clone());
                }
                cur = p.clone();
            } else {
                break;
            }
        }
        anc.insert(nid, chain);
    }
    anc
}

/// priority='aux' 节集合（审计性节，查询期降权）。
pub fn aux_set(conn: &Connection) -> HashSet<String> {
    let mut set = HashSet::new();
    if let Ok(mut st) = conn.prepare("SELECT id FROM nodes WHERE priority='aux'") {
        if let Ok(rows) = st.query_map([], |r| r.get::<_, String>(0)) {
            for r in rows.flatten() {
                set.insert(r);
            }
        }
    }
    set
}

/// 查询词提取：受控词命中（权 2）+ 干净 CJK 2-gram + 概念映射扩展。
fn query_terms(query: &str, vocab: &Vocab) -> (Vec<String>, HashSet<String>, Vec<String>) {
    // 受控词命中：任一成员在查询中出现即命中 canonical
    let mut ctrl: Vec<String> = Vec::new();
    for (c, members) in &vocab.groups {
        if members.iter().any(|m| query.contains(m.as_str())) {
            ctrl.push(c.clone());
        }
    }
    for s in &vocab.singletons {
        if query.contains(s.as_str()) {
            ctrl.push(s.clone());
        }
    }
    // 干净 CJK 2-gram（一-鿿，滤含停用字）
    let mut bgs: HashSet<String> = HashSet::new();
    let mut run = String::new();
    let flush = |run: &str, bgs: &mut HashSet<String>| {
        let chars: Vec<char> = run.chars().collect();
        if chars.len() >= 2 {
            for i in 0..chars.len() - 1 {
                let bg: String = chars[i..i + 2].iter().collect();
                if !bg.chars().any(|sc| STOP_CHAR.contains(sc)) {
                    bgs.insert(bg);
                }
            }
        }
    };
    for ch in query.chars() {
        if ('\u{4e00}'..='\u{9fff}').contains(&ch) {
            run.push(ch);
        } else {
            flush(&run, &mut bgs);
            run.clear();
        }
    }
    flush(&run, &mut bgs);
    // 概念映射扩展
    let mut ext: Vec<String> = Vec::new();
    for (term, concepts) in CONCEPT_MAP {
        if query.contains(term) {
            for c in *concepts {
                if !ext.contains(&c.to_string()) {
                    ext.push(c.to_string());
                }
            }
        }
    }
    (ctrl, bgs, ext)
}

/// 拓展表桥接：查询命中概念 → 加 syn（换词）+ lower（下位扩展）。
fn ext_bridge(query: &str, table: &ExtTable) -> Vec<String> {
    let mut extra: Vec<String> = Vec::new();
    for (c, v) in &table.syn {
        if query.contains(c.as_str()) {
            extra.extend(v.iter().cloned());
        }
    }
    for (c, v) in &table.lower {
        if query.contains(c.as_str()) {
            extra.extend(v.iter().cloned());
        }
    }
    extra
}

/// 信号：{nid: (cover, density, kw, struct)}——cover=命中累加（受控词×2/扩展×1/2-gram×1）。
/// `candidates=Some` 时只对候选节点算（P4 倒排定位；候选 = cover>0 节点，结果等价）。
#[allow(clippy::type_complexity)]
fn signals(
    conn: &Connection,
    anc: &HashMap<String, Vec<String>>,
    ctrl: &[String],
    bgs: &HashSet<String>,
    ext: &[String],
    candidates: Option<&HashSet<String>>,
) -> HashMap<String, (f64, f64, usize, usize)> {
    let mut out: HashMap<String, (f64, f64, usize, usize)> = HashMap::new();
    let queries: Vec<&String> = ctrl.iter().chain(ext.iter()).chain(bgs.iter()).collect();
    let (sql, params): (String, Box<dyn Iterator<Item = &str> + '_>) = match candidates {
        Some(c) if !c.is_empty() => {
            let ph = vec!["?"; c.len()].join(",");
            (
                format!("SELECT id, name, overview, body, keywords FROM nodes WHERE id IN ({})", ph),
                Box::new(c.iter().map(|s| s.as_str())),
            )
        }
        _ => ("SELECT id, name, overview, body, keywords FROM nodes".to_string(), Box::new(std::iter::empty())),
    };
    if let Ok(mut st) = conn.prepare(&sql) {
        if let Ok(rows) = st.query_map(rusqlite::params_from_iter(params), |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, Option<String>>(1)?,
                r.get::<_, Option<String>>(2)?,
                r.get::<_, Option<String>>(3)?,
                r.get::<_, Option<String>>(4)?,
            ))
        }) {
            for row in rows.flatten() {
                let (nid, name, ov, body, kws) = row;
                let name = name.unwrap_or_default();
                let ov = ov.unwrap_or_default();
                let body = body.unwrap_or_default();
                let text = format!("{} {} {}", name, ov, body);
                let mut cover: f64 = 0.0;
                let mut freq: f64 = 0.0;
                for c in ctrl {
                    if text.contains(c.as_str()) {
                        cover += 2.0;
                        freq += 2.0 * text.matches(c.as_str()).count() as f64;
                    }
                }
                for e in ext {
                    if text.contains(e.as_str()) {
                        cover += 1.0;
                        freq += text.matches(e.as_str()).count() as f64;
                    }
                }
                for bg in bgs {
                    if text.contains(bg.as_str()) {
                        cover += 1.0;
                        freq += text.matches(bg.as_str()).count() as f64;
                    }
                }
                if cover <= 0.0 {
                    continue;
                }
                let density = freq / (1.0 + text.chars().count() as f64 / 50.0);
                let kws = kws.unwrap_or_default();
                let kw = queries.iter().filter(|q| kws.contains(q.as_str())).count();
                let anc_txt = anc.get(&nid).map(|v| v.join(" ")).unwrap_or_default();
                let struct_ = queries.iter().filter(|q| anc_txt.contains(q.as_str())).count();
                out.insert(nid, (cover, density, kw, struct_));
            }
        }
    }
    out
}

fn hits_of(conn: &Connection, picked: &[String]) -> Vec<V6Hit> {
    let mut out = Vec::new();
    for id in picked {
        if let Ok(mut st) = conn.prepare(
            "SELECT id,kind,dimension,name,path,summary,overview,strength,parent FROM nodes WHERE id=?1",
        ) {
            if let Ok(rows) = st.query_map(rusqlite::params![id], |r| {
                Ok(V6Hit {
                    id: r.get(0)?,
                    kind: r.get(1)?,
                    dimension: r.get(2)?,
                    name: r.get(3)?,
                    path: r.get(4)?,
                    summary: r.get(5)?,
                    overview: r.get(6)?,
                    strength: r.get(7)?,
                    parent: r.get(8)?,
                })
            }) {
                for row in rows.flatten() {
                    out.push(row);
                }
            }
        }
    }
    out
}

/// 查询信号（未 cap 的原始信号 {nid: (cover, density, kw, struct)}），供簇提取/消费复用。
///
/// P4 加速：库含 `node_ngrams` 倒排表时，用查询词 n-gram 定位候选节点（O(log N) 替代全库遍历），
/// 只对候选算信号（候选 = cover>0 节点，结果与全扫描等价）；无倒排表（旧库）降级全扫描。
pub fn v6_signals(
    conn: &Connection,
    query: &str,
    cfg: &V6Config,
    vd: &VocabData,
) -> HashMap<String, (f64, f64, usize, usize)> {
    let vocab = &vd.vocab;
    let anc = ancestors(conn);
    let (ctrl, bgs, mut ext) = query_terms(query, vocab);
    if cfg.use_ext {
        let n = if cfg.ext_trigger_total {
            ctrl.len() + bgs.len()
        } else {
            ctrl.len()
        };
        if n < cfg.ext_min_terms {
            ext.extend(ext_bridge(query, &vd.ext));
        }
    }
    let candidates = if node_ngrams_exists(conn) {
        let ngrams: HashSet<String> = ctrl
            .iter()
            .chain(ext.iter())
            .chain(bgs.iter())
            .flat_map(|q| crate::text::ngrams_of(q))
            .collect();
        Some(query_candidates(conn, &ngrams))
    } else {
        None
    };
    signals(conn, &anc, &ctrl, &bgs, &ext, candidates.as_ref())
}

/// 倒排表存在性（新库有 node_ngrams；旧库/fixture 无 → 全扫描降级）。
fn node_ngrams_exists(conn: &Connection) -> bool {
    conn.query_row(
        "SELECT 1 FROM sqlite_master WHERE type='table' AND name='node_ngrams'",
        [],
        |_| Ok(()),
    )
    .is_ok()
}

/// 倒排候选：命中任一查询词 n-gram 的 node_id 集合。
fn query_candidates(conn: &Connection, ngrams: &HashSet<String>) -> HashSet<String> {
    let mut out = HashSet::new();
    if ngrams.is_empty() {
        return out;
    }
    let ph = vec!["?"; ngrams.len()].join(",");
    let sql = format!("SELECT DISTINCT node_id FROM node_ngrams WHERE ngram IN ({})", ph);
    if let Ok(mut st) = conn.prepare(&sql) {
        let params = rusqlite::params_from_iter(ngrams.iter().map(|s| s.as_str()));
        if let Ok(rows) = st.query_map(params, |r| r.get::<_, String>(0)) {
            for r in rows.flatten() {
                out.insert(r);
            }
        }
    }
    out
}

/// v6 检索主函数。词表数据由调用方按 spec-config 加载传入。
pub fn v6_retrieve(conn: &Connection, query: &str, cfg: &V6Config, vd: &VocabData) -> Vec<V6Hit> {
    let aux = if cfg.aux_w < 1.0 { aux_set(conn) } else { HashSet::new() };
    let sig = v6_signals(conn, query, cfg, vd);
    if sig.is_empty() {
        return Vec::new();
    }
    let cm = sig.values().map(|v| v.0).fold(0.0, f64::max);
    let dm = sig.values().map(|v| v.1).fold(0.0, f64::max);
    let sm = sig.values().map(|v| v.3).fold(0usize, usize::max);
    let mut scored: Vec<(f64, String)> = Vec::with_capacity(sig.len());
    for (nid, (cv, dn, kw, st)) in sig {
        let cn = if cm > 0.0 { cv / cm } else { 0.0 };
        let dn_ = if dm > 0.0 { dn / dm } else { 0.0 };
        let sn = if sm > 0 { st as f64 / sm as f64 } else { 0.0 };
        let mut s = cn + cfg.w_density * dn_ + cfg.w_struct * sn;
        if cfg.w_kw > 0.0 && kw > 0 {
            s += cfg.w_kw * kw.min(3) as f64;
        }
        if cfg.aux_w < 1.0 && aux.contains(&nid) {
            s *= cfg.aux_w;
        }
        scored.push((s, nid));
    }
    // 排序：s 降序，同 s 时 id 降序（tuple 全字段反转）
    scored.sort_by(|a, b| {
        b.0.partial_cmp(&a.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| b.1.cmp(&a.1))
    });
    // 多样性 cap（每文档最多 cap 个节点）
    let mut picked: Vec<String> = Vec::new();
    let mut per_doc: HashMap<String, usize> = HashMap::new();
    for (_s, nid) in scored {
        let d = doc_of(&nid);
        if per_doc.get(&d).copied().unwrap_or(0) >= cfg.cap {
            continue;
        }
        *per_doc.entry(d).or_default() += 1;
        picked.push(nid);
        if picked.len() >= cfg.k {
            break;
        }
    }
    hits_of(conn, &picked)
}
