//! 阶段 0（§4.1 查询入口增强，D1）：意图拆解 + 方向指导（微模型）。
//!   1a 算法启发（确定性）：维度打分（DIM_TERMS 计数）+ v6 候选文档（薄索引）
//!   1b 模型拆解（一次调用）：corrected_task（硬信号）/ dimension / sub_topics / target_docs（软方向）
//! 消费：corrected_task 作查询文本（可复现、直接改善词法召回）；其余软信号仅方向参考。

use crate::classify::{doc_of, DIMENSIONS, DIM_TERMS};
use crate::v6::{self, V6Config, VocabData};
use crate::vocab::LlmJsonClient;
use anyhow::Result;
use rusqlite::Connection;
use serde::Deserialize;

/// 阶段 0 输出。
#[derive(Debug, Default)]
pub struct Stage0Output {
    pub corrected_task: String,
    pub dimension: Option<String>,
    pub sub_topics: Vec<String>,
    pub target_docs: Vec<String>,
}

#[derive(Debug, Deserialize, Default)]
struct Stage0Json {
    #[serde(default)]
    corrected_task: Option<String>,
    #[serde(default)]
    dimension: Option<String>,
    #[serde(default)]
    sub_topics: Vec<String>,
    #[serde(default)]
    target_docs: Vec<String>,
}

/// 1a 维度打分（§4.1）：任务词 vs DIM_TERMS 计数 → 候选维度（top2，带置信）。
fn dimension_scores(task: &str) -> (Option<String>, Option<String>) {
    let mut scores: Vec<(String, usize)> = DIM_TERMS
        .iter()
        .map(|(dim, terms)| {
            let c = terms.iter().filter(|t| task.contains(**t)).count();
            (dim.to_string(), c)
        })
        .collect();
    scores.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    if scores.first().map(|(_, c)| *c).unwrap_or(0) == 0 {
        return (None, None);
    }
    let top1 = scores[0].0.clone();
    let top2 = scores.get(1).map(|(d, c)| if *c > 0 { d.clone() } else { String::new() }).unwrap_or_default();
    (Some(top1), if top2.is_empty() { None } else { Some(top2) })
}

const STAGE0_PROMPT: &str = r#"You are a spec-library query decomposer. Given a fuzzy task and algorithmic hints, decompose it into a clear retrieval intent.
1. Correct typos/noise (keep the SAME language as the task; Chinese task → Chinese corrected_task).
2. Split into sub-topics (concrete aspects to look up).
3. Pick the most likely dimension from the six enums (or null).
4. Select target docs from the candidates (or null if unsure — do not invent doc ids).
Output ONLY JSON: {"corrected_task": "...", "dimension": "architecture|operations|product|quality|engineering|nonfunctional|null", "sub_topics": ["..."], "target_docs": ["candidate doc ids or []"]}

[ALGORITHM HINTS]
dimension_candidates: {DIMS}
candidate_docs: {DOCS}
[HINTS END] Task: {TASK}"#;

/// 阶段 0 完整流程：算法启发 → 模型拆解。
pub fn stage0(
    conn: &Connection,
    task: &str,
    llm: &LlmJsonClient,
    vd: &VocabData,
) -> Result<Stage0Output> {
    // 1a 算法启发
    let (dim1, dim2) = dimension_scores(task);
    let dims_hint = format!(
        "[{}]",
        [dim1.clone(), dim2.clone()]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(", ")
    );
    let hits = v6::v6_retrieve(conn, task, &V6Config::default(), vd);
    let mut seen = Vec::new();
    let mut docs = Vec::new();
    for h in hits {
        let d = doc_of(&h.id);
        if !seen.contains(&d) && seen.len() < 6 {
            seen.push(d.clone());
            docs.push(format!("{}（{}）", d, h.name));
        }
    }
    let docs_hint = if docs.is_empty() { String::from("(none)") } else { docs.join("; ") };
    // 1b 模型拆解
    let prompt = STAGE0_PROMPT
        .replace("{DIMS}", &dims_hint)
        .replace("{DOCS}", &docs_hint)
        .replace("{TASK}", task);
    let out = llm.complete_json_messages(&prompt, task)?;
    let parsed: Stage0Json = serde_json::from_value(out)
        .map_err(|e| anyhow::anyhow!("阶段 0 输出解析失败: {}", e))?;
    Ok(Stage0Output {
        corrected_task: parsed
            .corrected_task
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| task.to_string()),
        dimension: parsed.dimension.filter(|d| DIMENSIONS.contains(&d.as_str())),
        sub_topics: parsed.sub_topics,
        target_docs: parsed.target_docs,
    })
}
