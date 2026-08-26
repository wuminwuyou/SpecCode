//! L1 概述生成（§3.2 2b + §5，prompt v2）：
//!   - 叶节级（空 body 跳过）：模型生成 overview（brief/key_points/when_to_use）+ summary + keywords
//!     （受控选词：优先从核心词表 [VOCABULARY] 子集选贴切词）
//!   - aux 节概述加注 `"aux":"辅助性，用于审计"`（§3.5）
//!   - 文档级概述 = 算法聚合（阶段 0 方向指导启发材料，§3.5）
//! 落库 nodes.overview/summary/keywords/classified_by；解析失败兜底（§5.3/5.4）。

use crate::classify::DIMENSIONS;
use crate::model::{Entry, ImplicitRef};
use crate::text::token_count;
use crate::vocab::{run_concurrent, LlmJsonClient};
use anyhow::Result;
use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::Path;

/// 概述输出（§5.2 OUTPUT SCHEMA 子集：概述 + 壳兜底字段 + 软信号/隐式引用候选）。
#[derive(Debug, Deserialize, Default)]
struct LlmNodeOutput {
    #[serde(default)]
    overview: Option<OverviewInner>,
    #[serde(default)]
    summary: Option<String>,
    #[serde(default)]
    keywords: Option<Vec<String>>,
    #[serde(default)]
    dimension: Option<String>,       // 模型维度建议（软信号，§3.3）
    #[serde(default)]
    implicit_refs: Vec<ImplicitRefOut>, // 隐式引用候选（§3.4/§5.4）
}

#[derive(Debug, Deserialize, Default)]
struct ImplicitRefOut {
    #[serde(default)]
    target: String,
    #[serde(default)]
    evidence: String,
    #[serde(default)]
    confidence: f64,
}

#[derive(Debug, Deserialize, Default)]
struct OverviewInner {
    #[serde(default)]
    brief: Option<String>,
    #[serde(default)]
    key_points: Option<Vec<String>>,
    #[serde(default)]
    when_to_use: Option<Vec<String>>,
}

/// 概述生成统计。
#[derive(Debug, Default)]
pub struct OverviewStats {
    pub sections: usize,    // 应处理的叶节数
    pub ok: usize,          // 成功落库
    pub failed: usize,      // 模型调用/解析失败（兜底跳过）
    pub docs_updated: usize, // 文档级聚合更新数
    pub tokens_in: u64,
    pub tokens_out: u64,
}

/// prompt v2（§5.2，英文系统指令 = token 压缩；[VOCABULARY] 每节注入核心词表子集）。
const PROMPT_V2_BODY: &str = r#"You are a spec-library builder. Read the given specification section and output structured JSON only.

[DIMENSIONS] dimension must be exactly one English enum:
architecture  system/module/component design, interface contracts, dependency direction, ADR
operations    deployment, K8s resource limits, JVM params, log format, timeout/retry, DR
product       user stories, acceptance criteria (GWT), business goals, market positioning
quality       test scenarios, security/permission constraints, performance acceptance
engineering   tech-stack rationale, code style, framework constraints, build/CI, dev workflow
nonfunctional performance targets (P99<Xms), maintainability, scalability, cost

[VOCABULARY] candidate controlled terms extracted from the library (prefer these for keywords):
{VOCAB}

[OUTPUT SCHEMA] (JSON keys/enums in English; content fields in the body's language)
{
  "overview":         { "brief": "1-3 sentences distilling the section's core",
                        "key_points": ["3-6 concrete constraints/points"],
                        "when_to_use": ["1-3 trigger scenarios"] },
  "summary":          "one-sentence book annotation, <=60 CJK chars, ends with 。",
  "keywords":         ["3-5 subject terms"],
  "dimension":        "architecture | operations | product | quality | engineering | nonfunctional",
  "dimension_reason": "one-sentence basis",
  "implicit_refs":    [ { "target": "concept/topic", "evidence": "verbatim body quote", "confidence": 0.0-1.0 } ]
}

[RULES]
1. Base strictly on the given content; never invent entities; never quote this prompt as evidence
2. implicit_refs = concepts that would link to ANOTHER spec doc/topic; EXCLUDE field names, code identifiers, generic terms; 0-3 items, prefer fewer
3. implicit_refs.evidence MUST be a verbatim substring copied from the body (no additions/reordering/truncation)
4. keywords: PREFER terms from [VOCABULARY] that fit the content (controlled selection, consistency across library); if none fit well, you may extract new subject terms (they will be registered into the vocabulary)
5. **All content fields (brief/key_points/when_to_use/summary/keywords) MUST be in the SAME language as the body** (Chinese body → Chinese output; never translate or switch language)
6. **key_points: EXTRACT the actual constraints/terms VERBATIM from the body** (use the body's exact terminology/values); do NOT paraphrase, re-summarize, or translate — 抽取式提炼，保原文词
7. keywords may bridge lexical gaps (e.g. body "验证/TDD" -> "测试")
8. Output ONLY the JSON object; no markdown fences, no extra text"#;

/// 按 token 预算截断 body（§5.3：≤1024）。
fn truncate_to_tokens(body: &str, budget: usize) -> String {
    if token_count(body) <= budget {
        return body.to_string();
    }
    let mut out = String::new();
    let mut ascii = 0usize;
    let mut total = 0usize;
    for c in body.chars() {
        if crate::text::is_cjk(c) {
            total += 1;
            if total > budget {
                break;
            }
            out.push(c);
        } else if c.is_ascii() {
            let before = ascii.div_ceil(4);
            ascii += 1;
            total += ascii.div_ceil(4) - before;
            if total > budget {
                break;
            }
            out.push(c);
        } else {
            out.push(c); // 标点等不占 token 预算
        }
    }
    out
}

/// 核心词表子集（[VOCABULARY]）：body 含的核心概念 top-N（受控选词用）。
fn vocab_subset(core_concepts: &[String], body: &str, top_n: usize) -> String {
    let mut out = Vec::new();
    for c in core_concepts {
        if body.contains(c.as_str()) {
            out.push(c.clone());
            if out.len() >= top_n {
                break;
            }
        }
    }
    out.join(", ")
}

/// 从核心词表文件加载概念（spec-config vocab.core）。
pub fn load_core_concepts(path: &Path) -> Result<Vec<String>> {
    let raw = std::fs::read_to_string(path)
        .map_err(|e| anyhow::anyhow!("读取核心词表 {} 失败: {}", path.display(), e))?;
    let v: Value = serde_json::from_str(&raw)
        .map_err(|e| anyhow::anyhow!("核心词表 {} 非合法 JSON: {}", path.display(), e))?;
    let mut concepts: Vec<String> = v
        .get("groups")
        .and_then(|g| g.as_object())
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default();
    concepts.sort();
    Ok(concepts)
}

/// 叶节级概述生成 + 落库（§3.2 2b + §5.3/5.4）。
/// 每叶节一次模型调用（temperature 0.0）；解析失败兜底跳过（记 failed）。
pub fn generate_overviews(
    conn: &mut Connection,
    llm: &LlmJsonClient,
    core_concepts: &[String],
    workers: usize,
    body_budget: usize,
    vocab_top_n: usize,
    limit: Option<usize>,
) -> Result<OverviewStats> {
    // 读叶节（不可变借，随后释放供 UPDATE）；limit 限制处理数（小样本验证用）
    let mut sections: Vec<(String, String, String, bool)> = {
        let mut st = conn.prepare(
            "SELECT id, name, body, priority FROM nodes \
             WHERE kind='section' AND body IS NOT NULL AND body != ''",
        )?;
        let rows = st.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, Option<String>>(3)? == Some("aux".to_string()),
            ))
        })?;
        rows.flatten().collect()
    };
    if let Some(l) = limit {
        sections.truncate(l);
    }
    let n = sections.len();
    if n == 0 {
        return Ok(OverviewStats::default());
    }
    let batch_size = workers.max(1) * 4;
    let batches: Vec<Vec<usize>> = (0..n)
        .collect::<Vec<_>>()
        .chunks(batch_size)
        .map(|c| c.to_vec())
        .collect();
    let results = run_concurrent(batches, workers, |batch| {
        let mut out: Vec<(String, bool, Option<LlmNodeOutput>)> = Vec::new();
        for idx in batch {
            let (id, name, body, aux) = &sections[idx];
            let system = PROMPT_V2_BODY.replace("{VOCAB}", &vocab_subset(core_concepts, body, vocab_top_n));
            let user = format!("【规范节内容】\n名称：{}\n\n{}", name, truncate_to_tokens(body, body_budget));
            let parsed = llm
                .complete_json_messages(&system, &user)
                .ok()
                .and_then(|v| serde_json::from_value::<LlmNodeOutput>(v).ok());
            out.push((id.clone(), *aux, parsed));
        }
        Some(out)
    });
    let mut stats = OverviewStats { sections: n, ..Default::default() };
    for batch in results.into_iter().flatten() {
        for (id, aux, out) in batch {
            let Some(o) = out else {
                stats.failed += 1;
                continue;
            };
            let inner = o.overview.unwrap_or_default();
            let summary = o.summary.clone().unwrap_or_else(|| inner.brief.clone().unwrap_or_default());
            let mut ov_json = json!({
                "brief": inner.brief.unwrap_or_default(),
                "key_points": inner.key_points.unwrap_or_default(),
                "when_to_use": inner.when_to_use.unwrap_or_default(),
                "one_sentence": summary,
            });
            if aux {
                ov_json["aux"] = json!("辅助性，用于审计");
            }
            let overview_str = serde_json::to_string(&ov_json)?;
            let keywords = o.keywords.unwrap_or_default().join(" ");
            let classified_by = format!("{}@v2", llm.model);
            conn.execute(
                "UPDATE nodes SET overview=?1, summary=?2, keywords=?3, classified_by=?4 WHERE id=?5",
                rusqlite::params![overview_str, summary, keywords, classified_by, id],
            )?;
            stats.ok += 1;
        }
    }
    Ok(stats)
}

/// 空白归一化（evidence 证据闸校验用：body 逐字子串，忽略空白/大小写）。
fn norm_ws(s: &str) -> String {
    s.split_whitespace().collect::<String>().to_lowercase()
}

/// 内存版语义提炼（§3.2 2b，build 流程用）：对 sections 填 overview/summary/keywords +
/// dimension_soft（模型维度软信号）+ implicit_refs（evidence 证据闸校验后落 Entry）。
pub fn generate_overviews_mem(
    sections: &mut [Entry],
    llm: &LlmJsonClient,
    core_concepts: &[String],
    workers: usize,
    body_budget: usize,
    vocab_top_n: usize,
    limit: Option<usize>,
) -> Result<OverviewStats> {
    let mut idxs: Vec<usize> = sections
        .iter()
        .enumerate()
        .filter(|(_, s)| !s.body.is_empty())
        .map(|(i, _)| i)
        .collect();
    if let Some(l) = limit {
        idxs.truncate(l);
    }
    let n = idxs.len();
    if n == 0 {
        return Ok(OverviewStats::default());
    }
    let batch_size = workers.max(1) * 4;
    let batches: Vec<Vec<usize>> = idxs.chunks(batch_size).map(|c| c.to_vec()).collect();
    let results = run_concurrent(batches, workers, |batch| {
        let mut out: Vec<(usize, Option<LlmNodeOutput>)> = Vec::new();
        for i in batch {
            let s = &sections[i];
            let system = PROMPT_V2_BODY
                .replace("{VOCAB}", &vocab_subset(core_concepts, &s.body, vocab_top_n));
            let user = format!("【规范节内容】\n名称：{}\n\n{}", s.name, truncate_to_tokens(&s.body, body_budget));
            let parsed = llm
                .complete_json_messages(&system, &user)
                .ok()
                .and_then(|v| serde_json::from_value::<LlmNodeOutput>(v).ok());
            out.push((i, parsed));
        }
        Some(out)
    });
    let mut stats = OverviewStats { sections: n, ..Default::default() };
    for batch in results.into_iter().flatten() {
        for (i, out) in batch {
            let Some(o) = out else {
                stats.failed += 1;
                continue;
            };
            let inner = o.overview.unwrap_or_default();
            let summary = o.summary.clone().unwrap_or_else(|| inner.brief.clone().unwrap_or_default());
            let mut ov_json = json!({
                "brief": inner.brief.unwrap_or_default(),
                "key_points": inner.key_points.unwrap_or_default(),
                "when_to_use": inner.when_to_use.unwrap_or_default(),
                "one_sentence": summary,
            });
            if sections[i].priority.as_deref() == Some("aux") {
                ov_json["aux"] = json!("辅助性，用于审计");
            }
            sections[i].overview = Some(serde_json::to_string(&ov_json)?);
            sections[i].summary = summary;
            sections[i].keywords = o.keywords.unwrap_or_default().join(" ");
            sections[i].dimension_soft = o.dimension.filter(|d| DIMENSIONS.contains(&d.as_str()));
            // 证据闸：evidence 必须是 body 逐字子串（空白归一化），否则丢弃
            let body_norm = norm_ws(&sections[i].body);
            sections[i].implicit_refs = o
                .implicit_refs
                .into_iter()
                .filter(|r| !r.evidence.is_empty() && body_norm.contains(&norm_ws(&r.evidence)))
                .map(|r| ImplicitRef { target: r.target, evidence: r.evidence, confidence: r.confidence })
                .collect();
            sections[i].classified_by = format!("{}@v2", llm.model);
            stats.ok += 1;
        }
    }
    Ok(stats)
}

/// 文档级概述算法聚合（§3.5 阶段 0 启发材料，零模型，对齐 Python v5_doc_overview）。
/// brief = 文档"概述/目的"节 brief → 否则前 2-3 节 brief 拼接；
/// key_points 去重聚合 top-6；when_to_use 去重聚合 top-3。
pub fn aggregate_doc_overviews(conn: &mut Connection) -> Result<usize> {
    const PURPOSE: &[&str] = &["概述", "文档目的", "目的", "简介"];
    let docs: Vec<String> = {
        let mut st = conn.prepare("SELECT id FROM nodes WHERE kind='document' ORDER BY id")?;
        let rows = st.query_map([], |r| r.get::<_, String>(0))?;
        rows.flatten().collect()
    };
    let mut updated = 0;
    for did in &docs {
        let secs: Vec<(String, String)> = {
            let mut st = conn.prepare(
                "SELECT name, overview FROM nodes WHERE kind='section' AND parent=?1 \
                 AND overview IS NOT NULL AND overview != '' ORDER BY id",
            )?;
            let rows = st.query_map(rusqlite::params![did], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })?;
            rows.flatten().collect()
        };
        if secs.is_empty() {
            continue;
        }
        let parsed: Vec<(String, Value)> = secs
            .iter()
            .map(|(n, o)| (n.clone(), serde_json::from_str::<Value>(o).unwrap_or(Value::Null)))
            .collect();
        let get_brief = |v: &Value| -> String {
            v.get("brief").and_then(|b| b.as_str()).unwrap_or("").to_string()
        };
        let get_list = |v: &Value, field: &str| -> Vec<String> {
            v.get(field)
                .and_then(|a| a.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
                .unwrap_or_default()
        };
        let good = |b: &str| -> bool {
            b.chars().filter(|c| crate::text::is_cjk(*c)).count() > 15
        };
        // brief：目的节 brief → 否则前 2-3 节拼接
        let purpose_idx = parsed.iter().position(|(n, _)| PURPOSE.iter().any(|p| n.contains(p)));
        let mut brief = String::new();
        if let Some(pi) = purpose_idx {
            let b = get_brief(&parsed[pi].1);
            if good(&b) {
                brief = b;
            }
        }
        if brief.is_empty() {
            let parts: Vec<String> = parsed
                .iter()
                .take(3)
                .map(|(_, v)| get_brief(v))
                .filter(|b| good(b))
                .collect();
            brief = parts.join(" ");
        }
        // key_points / when_to_use 去重聚合
        let agg = |field: &str, cap: usize| -> Vec<String> {
            let mut out = Vec::new();
            for (_, v) in &parsed {
                for item in get_list(v, field) {
                    if !item.is_empty() && !out.contains(&item) {
                        out.push(item);
                        if out.len() >= cap {
                            return out;
                        }
                    }
                }
            }
            out
        };
        let kps = agg("key_points", 6);
        let whens = agg("when_to_use", 3);
        let doc_ov = json!({
            "brief": brief,
            "key_points": kps,
            "when_to_use": whens,
            "source": "agg-sections",
            "generated_by": "deterministic",
        });
        conn.execute(
            "UPDATE nodes SET overview=?1, classified_by='deterministic' WHERE id=?2",
            rusqlite::params![serde_json::to_string(&doc_ov)?, did],
        )?;
        updated += 1;
    }
    Ok(updated)
}
