//! 检索管线（对应建库方案 §2.7：第一跳 FTS + multi_signal 种子 + 文档层图扩散 + 0-命中澄清）。
//! S2G 默认：AND 池守卫 → multi_signal 种子（per-doc 封顶）→ 文档层一跳（edge-hint + hub 归一化）→ 配额追加。

use crate::classify::doc_of;
use crate::config::QueryConfig;
use crate::text::{is_cjk, stopwords, tokenize, unique_keep_order};
use crate::thesaurus::expand_query;
use anyhow::Result;
use rusqlite::Connection;
use std::collections::{HashMap, HashSet};

/// 噪音节检测：变更记录/变更历史/更新记录/修订记录/changelog 等低信息量节。
/// 这类节几乎不含实质规范内容，检索时降权，避免 Q&A 命中霸榜。
pub fn is_noise_section(name: &str) -> bool {
    let n = name.to_lowercase();
    for kw in [
        "变更记录", "变更历史", "更新记录", "修订记录", "变更日志", "版本历史",
        "changelog", "change log", "changes", "修订历史",
    ] {
        if n.contains(kw) {
            return true;
        }
    }
    false
}

#[derive(Debug, Clone)]
pub struct Hit {
    pub id: String,
    pub kind: String,
    pub dimension: Option<String>,
    pub name: String,
    pub path: String,
    pub summary: String,
    pub strength: Option<String>,
    pub parent: Option<String>,
    pub source: String, // lexical | graph
}

#[derive(Debug, Clone)]
pub struct ClarifyCard {
    pub missing_terms: Vec<String>,
    pub close_terms: Vec<String>,
    pub candidates: Vec<(String, String, Option<String>)>, // (id, name, dimension)
}

/// 查询分词（含 thesaurus 扩展，去停用词，去重）。
pub fn tokenize_query(query: &str, thesaurus: bool) -> Vec<String> {
    let sw = stopwords();
    let mut toks = tokenize(query, true)
        .into_iter()
        .filter(|t| !sw.contains(t.as_str()))
        .collect::<Vec<_>>();
    if thesaurus {
        let ext = tokenize(&expand_query(query).join(" "), true)
            .into_iter()
            .filter(|t| !sw.contains(t.as_str()))
            .collect::<Vec<_>>();
        toks.extend(ext);
    }
    unique_keep_order(toks)
}

fn q(tok: &str) -> String {
    format!("\"{}\"", tok.replace('"', ""))
}

fn match_str(toks: &[String], op: &str) -> String {
    let quoted: Vec<String> = toks.iter().map(|t| q(t)).collect();
    if op == "AND" {
        quoted.join(" ")
    } else {
        quoted.join(" OR ")
    }
}

fn run(conn: &Connection, m: &str, weights: &str, limit: usize) -> Vec<i64> {
    let sql = format!(
        "SELECT rowid FROM nodes_fts WHERE nodes_fts MATCH ?1 \
         ORDER BY bm25(nodes_fts, {}) LIMIT ?2",
        weights
    );
    conn.prepare(&sql)
        .and_then(|mut st| {
            let rows = st.query_map(rusqlite::params![m, limit as i64], |r| r.get::<_, i64>(0))?;
            let mut out = Vec::new();
            for r in rows {
                if let Ok(v) = r {
                    out.push(v);
                }
            }
            Ok(out)
        })
        .unwrap_or_default()
}

/// 第一跳：AND 优先；AND 池坍缩（< and_min_pool）时并入 OR 池（防种子坍缩）。
pub fn single_retrieve(conn: &Connection, toks: &[String], cfg: &QueryConfig) -> (Vec<i64>, bool) {
    let w = cfg.weights_sql();
    let rows = run(conn, &match_str(toks, "AND"), &w, cfg.max_top_n);
    let mut used_or = false;
    let mut rows = rows;
    if rows.len() < cfg.and_min_pool && toks.len() > 1 {
        let or_rows = run(conn, &match_str(toks, "OR"), &w, cfg.max_top_n);
        for r in or_rows {
            if !rows.contains(&r) {
                rows.push(r);
            }
        }
        rows.truncate(cfg.max_top_n);
        used_or = true;
    }
    (rows, used_or)
}

// ---------- multi_signal 种子（方向 1，llm_wiki score_file 式，§2.7.2） ----------

fn query_phrases(query: &str, min_len: usize) -> Vec<String> {
    let mut norm = String::new();
    for ch in query.to_ascii_lowercase().chars() {
        if ch.is_ascii_alphanumeric() || is_cjk(ch) {
            norm.push(ch);
        } else {
            norm.push(' ');
        }
    }
    norm.split_whitespace()
        .filter(|r| r.chars().count() >= min_len)
        .map(|s| s.to_string())
        .collect()
}

fn token_match_score(text: &str, tokens: &[String]) -> usize {
    tokens.iter().map(|t| text.matches(t).count()).sum()
}

struct SectionBody {
    id: String,
    name: String,
    summary: String,
    body: String,
    path: String,
}

fn load_sections(conn: &Connection) -> Vec<SectionBody> {
    let mut out = Vec::new();
    if let Ok(mut st) = conn.prepare(
        "SELECT id,name,summary,body,path FROM nodes WHERE kind='section'",
    ) {
        if let Ok(rows) = st.query_map([], |r| {
            Ok(SectionBody {
                id: r.get(0)?,
                name: r.get(1)?,
                summary: r.get(2)?,
                body: r.get(3)?,
                path: r.get(4)?,
            })
        }) {
            for r in rows.flatten() {
                out.push(r);
            }
        }
    }
    out
}

/// llm_wiki 式多信号种子打分 → 返回 rowid 列表（含 per-doc 配额）。
fn multi_signal_seed(
    conn: &Connection,
    sections: &[SectionBody],
    toks: &[String],
    query: &str,
    limit: usize,
    max_per_doc: usize,
    noise_penalty: f64,
) -> Vec<i64> {
    let phrases = query_phrases(query, 2);
    let norm_q = query_phrases(query, 1).join(" ");
    let mut scored: Vec<(String, f64)> = Vec::new();
    for e in sections {
        let title_text = e.name.to_ascii_lowercase();
        let content = format!("{}\n{}", e.summary, e.body).to_ascii_lowercase();
        let fname = e
            .path
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or("")
            .trim_end_matches(".md")
            .trim_end_matches(".MD")
            .to_ascii_lowercase();
        let filename_exact = !norm_q.is_empty() && fname == norm_q;
        let title_phrase = phrases.iter().filter(|p| title_text.contains(p.as_str())).count();
        let content_phrase_occ: usize = phrases
            .iter()
            .map(|p| content.matches(p.as_str()).count().min(10))
            .sum();
        let title_token = token_match_score(&title_text, toks);
        let content_token = token_match_score(&content, toks);
        if !filename_exact && title_phrase == 0 && content_phrase_occ == 0
            && title_token == 0 && content_token == 0
        {
            continue;
        }
        let score = if filename_exact { 200.0 } else { 0.0 }
            + title_phrase as f64 * 50.0
            + content_phrase_occ as f64 * 20.0
            + title_token as f64 * 5.0
            + content_token as f64;
        // 噪音节降权：变更记录等低信息节不抢占实质内容节
        let score = if is_noise_section(&e.name) {
            score * noise_penalty
        } else {
            score
        };
        scored.push((e.id.clone(), score));
    }
    scored.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap()
            .then_with(|| a.0.cmp(&b.0))
    });
    let mut per_doc: HashMap<String, usize> = HashMap::new();
    let mut rowids: Vec<i64> = Vec::new();
    for (sid, _) in scored {
        let d = doc_of(&sid);
        if per_doc.get(&d).copied().unwrap_or(0) >= max_per_doc {
            continue;
        }
        *per_doc.entry(d).or_default() += 1;
        if let Ok(row) = conn.query_row("SELECT rowid FROM nodes WHERE id=?1", [&sid], |r| {
            r.get::<_, i64>(0)
        }) {
            rowids.push(row);
        }
        if rowids.len() >= limit {
            break;
        }
    }
    rowids
}

// ---------- 0-命中澄清（§11.3） ----------

fn lev_dist(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    if a == b {
        return 0;
    }
    let mut dp: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut prev = dp[0];
        dp[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cur = dp[j + 1];
            dp[j + 1] = (dp[j] + 1)
                .min(dp[j + 1] + 1)
                .min(prev + usize::from(ca != cb));
            prev = cur;
        }
    }
    dp[b.len()]
}

fn close_term(t: &str, v: &str) -> bool {
    if t == v {
        return false;
    }
    if t.is_ascii() {
        return lev_dist(t, v) <= 1;
    }
    t.chars().any(|c| v.contains(c))
}

fn vocab_terms(conn: &Connection) -> HashSet<String> {
    let mut set = HashSet::new();
    if let Ok(mut st) = conn.prepare("SELECT term FROM nodes_fts_vocab") {
        if let Ok(rows) = st.query_map([], |r| r.get::<_, String>(0)) {
            for r in rows.flatten() {
                set.insert(r);
            }
        }
    }
    set
}

pub fn clarify_card(conn: &Connection, toks: &[String], cfg: &QueryConfig, limit: usize) -> ClarifyCard {
    let vocab = vocab_terms(conn);
    let missing: Vec<String> = toks
        .iter()
        .filter(|t| !vocab.contains(*t))
        .cloned()
        .collect();
    let mut close: Vec<String> = Vec::new();
    for t in &missing {
        for v in &vocab {
            if close_term(t, v) {
                close.push(v.clone());
                if close.len() >= limit * 2 {
                    break;
                }
            }
        }
        if close.len() >= limit * 2 {
            break;
        }
    }
    let mut close_unique: Vec<String> = Vec::new();
    for c in close {
        if !close_unique.contains(&c) {
            close_unique.push(c);
        }
    }
    close_unique.truncate(limit);
    // 候选条目：用相近词改写查询后检索
    let w = cfg.weights_sql();
    let query_terms: Vec<String> = if !close_unique.is_empty() {
        close_unique.clone()
    } else {
        toks.iter().filter(|t| vocab.contains(*t)).take(2).cloned().collect()
    };
    let mut cand: Vec<(String, String, Option<String>)> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for term in query_terms {
        let rows = run(conn, &match_str(&[term], "OR"), &w, 6);
        for rid in rows {
            if let Ok((id, name, dim)) = conn.query_row(
                "SELECT id,name,dimension FROM nodes WHERE rowid=?1",
                [rid],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?)),
            ) {
                if seen.insert(id.clone()) {
                    cand.push((id, name, dim));
                }
            }
        }
        if cand.len() >= limit {
            break;
        }
    }
    ClarifyCard { missing_terms: missing, close_terms: close_unique, candidates: cand }
}

// ---------- 图扩散（方向 2，模型 C：文档层 + edge-hint + hub 归一化 + 配额追加，§2.7.3） ----------

fn norm_txt(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric() || is_cjk(*c))
        .collect::<String>()
        .to_ascii_lowercase()
}

fn hint_score(query: &str, hint: &Option<String>) -> f64 {
    let Some(h) = hint else { return 0.0 };
    if h.is_empty() {
        return 0.0;
    }
    let q = norm_txt(query);
    let h = norm_txt(h);
    if q.is_empty() || h.is_empty() {
        return 0.0;
    }
    if h.contains(q.as_str()) || q.contains(h.as_str()) {
        return 1.0;
    }
    let hs: HashSet<char> = h.chars().collect();
    let inter = hs.iter().filter(|c| q.contains(**c)).count();
    inter as f64 / hs.len().max(1) as f64
}

fn node_id_of(conn: &Connection, rowid: i64) -> Option<String> {
    conn.query_row("SELECT id FROM nodes WHERE rowid=?1", [rowid], |r| r.get(0)).ok()
}

fn edge_weight(ty: &str, gr: &str) -> f64 {
    match (ty, gr) {
        ("references", "section") => 3.0,
        ("references", "doc") => 2.0,
        ("related", _) => 0.5,
        _ => 1.0,
    }
}

fn doc_rowid(conn: &Connection, doc_id: &str) -> Option<i64> {
    conn.query_row("SELECT rowid FROM nodes WHERE id=?1", [doc_id], |r| r.get(0)).ok()
}

/// 模型 C 融合：base = FTS 前 (k-quota)；top-k = base + 图候选 top-quota。
fn fuse_graph(
    conn: &Connection,
    ranked: &[i64],
    seeds: &[i64],
    cfg: &QueryConfig,
    query: &str,
) -> (Vec<i64>, HashSet<i64>) {
    // 融合内部 base 用固定 k_internal（与显示 max_top_k 解耦：改 --top-k 只截断显示，不改变算法）
    let k = cfg.k_internal;
    let quota = cfg.graph_quota;
    let base: Vec<i64> = ranked.iter().take(k.saturating_sub(quota).max(1)).copied().collect();
    let mut base_docs: HashSet<String> = HashSet::new();
    for &rid in &base {
        if let Some(id) = node_id_of(conn, rid) {
            base_docs.insert(doc_of(&id));
        }
    }
    // 章节种子 → 文档种子聚合
    let mut doc_seed: HashMap<String, f64> = HashMap::new();
    for (i, &rid) in seeds.iter().enumerate() {
        if let Some(id) = node_id_of(conn, rid) {
            let d = doc_of(&id);
            *doc_seed.entry(d).or_default() += 1.0 / (i as f64 + 1.0);
        }
    }
    if doc_seed.is_empty() {
        return (base, HashSet::new());
    }
    // 一跳邻居（文档层，pair 取最大权重；hint 匹配放大边）
    let mut pair_w: HashMap<(String, String, String), f64> = HashMap::new();
    if let Ok(mut st) = conn.prepare(
        "SELECT from_id,to_id,type,granularity,hint FROM edges WHERE type IN ('references','related')",
    ) {
        if let Ok(rows) = st.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?,
                r.get::<_, String>(3)?, r.get::<_, Option<String>>(4)?,
            ))
        }) {
            for row in rows.flatten() {
                let (f, t, ty, gr, hint) = row;
                let fs = doc_of(&f);
                let ts = doc_of(&t);
                if fs == ts {
                    continue;
                }
                let hs = hint_score(query, &hint);
                let w = edge_weight(&ty, &gr) * (1.0 + cfg.edge_hint_boost * hs);
                let key = (ty, fs, ts);
                let e = pair_w.entry(key).or_insert(0.0);
                if w > *e {
                    *e = w;
                }
            }
        }
    }
    let mut contrib: HashMap<String, HashSet<String>> = HashMap::new();
    let mut neighbor: HashMap<String, f64> = HashMap::new();
    for ((_ty, fs, ts), w) in pair_w {
        if doc_seed.contains_key(&fs) {
            *neighbor.entry(ts.clone()).or_default() += doc_seed[&fs] * w;
            contrib.entry(ts.clone()).or_default().insert(fs.clone());
        }
        if doc_seed.contains_key(&ts) {
            *neighbor.entry(fs.clone()).or_default() += doc_seed[&ts] * w;
            contrib.entry(fs.clone()).or_default().insert(ts.clone());
        }
    }
    if cfg.edge_authority_norm {
        let keys: Vec<String> = neighbor.keys().cloned().collect();
        for d in keys {
            let n = contrib.get(&d).map(|s| s.len()).unwrap_or(0).max(1) as f64;
            if let Some(v) = neighbor.get_mut(&d) {
                *v /= n;
            }
        }
    }
    // 候选得分 = 自身 doc_seed + 邻居分
    let mut cand: HashMap<String, f64> = HashMap::new();
    for (d, sc) in &doc_seed {
        if !base_docs.contains(d) {
            cand.insert(d.clone(), *sc);
        }
    }
    for (d, sc) in &neighbor {
        if !base_docs.contains(d) {
            *cand.entry(d.clone()).or_default() += *sc;
        }
    }
    let mut ordered: Vec<(&String, &f64)> = cand.iter().collect();
    ordered.sort_by(|a, b| b.1.partial_cmp(a.1).unwrap());
    let mut doc_rowids: Vec<i64> = Vec::new();
    for (d, _) in ordered.into_iter().take(quota) {
        if let Some(rid) = doc_rowid(conn, d) {
            doc_rowids.push(rid);
        }
    }
    let rescued: HashSet<i64> = doc_rowids.iter().copied().collect();
    let mut fused = base;
    fused.extend(doc_rowids);
    (fused, rescued)
}

// ---------- 主检索 ----------

fn node_hit(conn: &Connection, rowid: i64, source: &str) -> Option<Hit> {
    conn.query_row(
        "SELECT id,kind,dimension,name,path,summary,strength,parent FROM nodes WHERE rowid=?1",
        [rowid],
        |r| {
            Ok(Hit {
                id: r.get(0)?,
                kind: r.get(1)?,
                dimension: r.get(2)?,
                name: r.get(3)?,
                path: r.get(4)?,
                summary: r.get(5)?,
                strength: r.get(6)?,
                parent: r.get(7)?,
                source: source.to_string(),
            })
        },
    )
    .ok()
}

/// 完整检索：query → (hits, missing_terms, clarify)。
pub fn retrieve(conn: &Connection, query: &str, cfg: &QueryConfig) -> Result<(Vec<Hit>, Vec<String>, Option<ClarifyCard>)> {
    let toks = tokenize_query(query, cfg.thesaurus);
    if toks.is_empty() {
        return Ok((Vec::new(), Vec::new(), None));
    }
    // 第一跳 FTS（AND 池守卫）
    let (ranked, _used_or) = single_retrieve(conn, &toks, cfg);
    // 图扩散（multi_signal 种子）
    let mut fused = ranked.clone();
    let mut rescued: HashSet<i64> = HashSet::new();
    if cfg.graph_diffusion && !ranked.is_empty() {
        let sections = load_sections(conn);
        let seeds = if cfg.multi_signal && !sections.is_empty() {
            multi_signal_seed(conn, &sections, &toks, query, cfg.graph_seed_n, cfg.seed_max_per_doc, cfg.noise_penalty)
        } else {
            ranked.iter().take(cfg.graph_seed_n).copied().collect()
        };
        let (f, res) = fuse_graph(conn, &ranked, &seeds, cfg, query);
        fused = f;
        rescued = res;
    }
    // 命中卡片
    let mut hits = Vec::new();
    for (i, &rid) in fused.iter().enumerate() {
        if i >= cfg.max_top_k {
            break;
        }
        let src = if rescued.contains(&rid) { "graph" } else { "lexical" };
        if let Some(h) = node_hit(conn, rid, src) {
            hits.push(h);
        }
    }
    // 噪音节降权：变更记录等稳定排到实质内容节之后（保序——不改变相对顺序）
    if hits.iter().any(|h| is_noise_section(&h.name)) {
        let mut substantive: Vec<Hit> = Vec::new();
        let mut noise: Vec<Hit> = Vec::new();
        for h in hits {
            if is_noise_section(&h.name) {
                noise.push(h);
            } else {
                substantive.push(h);
            }
        }
        substantive.extend(noise);
        hits = substantive;
    }
    // missing + 澄清
    let vocab = vocab_terms(conn);
    let missing: Vec<String> = toks
        .iter()
        .filter(|t| !vocab.contains(*t))
        .cloned()
        .collect();
    let weak = !hits.is_empty() && missing.len() >= 2 && (missing.len() as f64 / toks.len() as f64) >= 0.5;
    let clarify = if hits.is_empty() || weak {
        Some(clarify_card(conn, &toks, cfg, 5))
    } else {
        None
    };
    Ok((hits, missing, clarify))
}
