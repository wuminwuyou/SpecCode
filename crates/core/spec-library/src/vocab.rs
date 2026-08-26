//! 词表生成（主文档 §3.1 ① 术语提取 + §3.2 分层词表）。
//!
//! 词表 = **建库产物**，从规范原文（parse 后原始 body）用算法 + 微模型提取整理，落盘规范库目录，随规范库走。
//! 管线：
//!   ① 确定性提取（本模块，零 LLM）：CJK n-gram（2-4 字）+ EN 专有名词 + 噪声滤 + df/tf → 候选术语
//!   ② 术语全集 = 候选直出（不聚合，查询术语识别用）
//!   ③ 核心词表（确定性）：分流（噪声/代码）→ 节级 df≥30 → 词形归一 → 编目概念
//!   ④ 拓展表（模型）：df≥30 概念（含上位泛概念）→ 模型生成 syn（真近义）+ lower（下位，两轮分开）
//!
//! 确定性不变式：①②③ 纯算法；④ 模型调用统一建库期（classified_by 审计），查询期零 LLM。
//! 产物：term_base.json / core_vocab.json / extension_syn.json / extension_lower.json（与 spec-config vocab 默认名一致）。

use crate::model::Entry;
use crate::text::stopwords;
use anyhow::Result;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

// ---------- 阈值（§3.1 ① 过滤去噪） ----------

const DF_MIN: usize = 3; // CJK 节点覆盖
const TF_MIN: usize = 10; // CJK 总词频
const DF_EN: usize = 2; // EN 专有名词放宽
const TF_EN: usize = 5;

/// 核心词表 df 阈值（§3.2 高频广覆盖：节级 df ≥ 30 → 182 候选）。
pub const CORE_DF_THRESHOLD: usize = 30;

// ---------- 噪声词表（§3.1 ①） ----------

const CJK_NOISE: &[&str] = &[
    "禁止", "必须", "避免", "正确", "返回", "本文", "持续", "保持", "超过", "任何", "方法", "生成", "优化",
    "检查", "写入", "导出", "达标", "难度", "优先级", "标签", "变更", "创建", "刷新", "归档", "样式", "预处理",
    "显示", "使用", "设置", "需要", "可以", "应该", "建议", "推荐", "请参", "参见", "详见", "如下", "所示",
    "以及", "其中", "是否", "然后", "同时", "提供", "支持", "可能", "一般", "常见", "主要", "相关", "当前",
    "进行", "通过", "属于", "视为", "作为", "无法", "不得", "允许", "应当", "尽量", "提升", "确保", "保证",
    "覆盖", "定义", "说明", "记录", "用于", "采用", "遵循", "规范", "满足", "达到", "控制", "降低", "增加",
    "减少", "输出", "输入", "处理", "执行", "完成", "发生", "存在", "相同", "不同", "直接", "间接", "默认",
    "初始", "最终", "本地",
];

const EN_NOISE: &[&str] = &[
    "Section", "And", "NOT", "NULL", "DEFAULT", "TEXT", "User", "Service", "Deployment", "Cloud", "Edge",
    "Backend", "SELECT", "FROM", "WHERE", "TABLE", "INDEX", "AND", "OR", "AS", "FOR", "WITH", "BY", "LEFT",
    "RIGHT", "INNER", "JOIN", "ON", "INSERT", "UPDATE", "DELETE", "INTO", "VALUES", "SET", "CREATE", "ALTER",
    "DROP", "KEY", "PRIMARY", "FOREIGN", "CONSTRAINTS", "Column", "Row", "Figure", "Chapter", "Appendix",
    "Reference", "Description", "Content", "Version", "Date", "Author", "Status", "ID",
];

/// 核心词表确定性筛选的通用/元语言词（不调模型）。
const GENERIC: &[&str] = &[
    "描述", "详细", "进行", "各种", "相关", "以及", "我们", "需要", "可以", "使用",
    "一个", "这个", "这些", "通过", "对于", "由于", "并且", "或者", "如果", "因为",
    "所以", "可能", "应该", "能够", "方式", "情况", "问题", "部分", "内容", "信息",
    "时候", "这样", "其他", "过程", "操作", "处理", "设置", "返回", "显示", "保存",
    "创建", "添加", "更新", "删除", "获取", "提供", "支持", "包含", "包括", "实现",
    "说明", "文档", "范围", "原则", "注意", "提醒", "警告", "错误", "例外",
];

// ---------- 模型 prompt ----------

const SYN_PROMPT: &str = "你是规范库拓展表构建器。为给定领域概念生成\"syn\"：用户查询时可能**互换表达**的词（真近义/中英对照/词形变体，可直接替换）。\n\
例：延迟→[\"时延\",\"耗时\",\"latency\"]；数据库→[\"data base\",\"DB\"]；存储→[\"储存\",\"storage\"]。\n\
⚠️ 缩写/技术名（HPA/K8s/OAuth2/GPU）不确定时不生成（宁缺毋滥）。\n\
\n\
[概念]\n\
{words}\n\
\n\
输出 JSON（严格，无 markdown fence）：\n\
{{\"延迟\": [\"时延\", \"耗时\"], \"数据库\": [\"data base\", \"DB\"]}}";

const LOWER_PROMPT: &str = "你是规范库拓展表构建器。为给定领域概念生成\"lower\"：该概念（上位泛概念）之下更具体的**子概念**（上下位，单向上→下，模糊查询扩展）。\n\
泛概念必填：技术→[\"技术栈\",\"技术路线\",\"编程语言\"]；服务→[\"微服务\",\"API服务\"]。\n\
具体概念（延迟/存储/数据库）可空 []。\n\
**只放概念下的直接下位子类**，不放同位词（技术栈 不 放 技术路线）；子概念的下位是另一段（如技术栈→[\"Java\",\"Python\"] 单独生成）。\n\
\n\
[概念]\n\
{words}\n\
\n\
输出 JSON（严格，无 markdown fence）：\n\
{{\"技术\": [\"技术栈\", \"技术路线\"], \"延迟\": []}}";

// ---------- 微模型 JSON 客户端（OpenAI-compatible，GLM 默认） ----------

/// 词表生成的轻量 LLM 客户端（单轮 prompt → JSON 输出；不强制 response_format，prompt 约束）。
/// 从 spec-config `llm` 节构造（endpoint/model/key_env）。
#[derive(Debug)]
pub struct LlmJsonClient {
    pub endpoint: String,
    pub model: String,
    pub api_key: Option<String>,
    pub timeout_secs: u64,
    pub retries: usize,
    // token 计量（原子：&self 累加 + 多线程共享；建库成本核算用）
    tokens_in: AtomicU64,
    tokens_out: AtomicU64,
    calls: AtomicU64,
}

impl Clone for LlmJsonClient {
    fn clone(&self) -> Self {
        Self {
            endpoint: self.endpoint.clone(),
            model: self.model.clone(),
            api_key: self.api_key.clone(),
            timeout_secs: self.timeout_secs,
            retries: self.retries,
            tokens_in: AtomicU64::new(self.tokens_in.load(Ordering::Relaxed)),
            tokens_out: AtomicU64::new(self.tokens_out.load(Ordering::Relaxed)),
            calls: AtomicU64::new(self.calls.load(Ordering::Relaxed)),
        }
    }
}

impl LlmJsonClient {
    /// 从 spec-config 构造；未设置 key_env 环境变量（如 GLM-API-KEY）→ None（词表生成降级为 --dry）。
    pub fn from_config() -> Option<LlmJsonClient> {
        let sc = spec_config::SpecConfig::load().unwrap_or_default();
        let llm = &sc.llm;
        let api_key = llm.api_key()?;
        Some(LlmJsonClient {
            endpoint: llm.endpoint.clone(),
            model: llm.model.clone(),
            api_key: Some(api_key),
            timeout_secs: 120, // AGG_PROMPT 70 词批实测 ~82s
            retries: 3,
            tokens_in: AtomicU64::new(0),
            tokens_out: AtomicU64::new(0),
            calls: AtomicU64::new(0),
        })
    }

    /// 累计 token 用量（输入/输出/调用次数），供建库成本核算。
    pub fn token_usage(&self) -> (u64, u64, u64) {
        (self.tokens_in.load(Ordering::Relaxed), self.tokens_out.load(Ordering::Relaxed), self.calls.load(Ordering::Relaxed))
    }

    fn accumulate_usage(&self, v: &Value) {
        if let Some(u) = v.pointer("/usage") {
            let tin = u.get("prompt_tokens").and_then(|x| x.as_u64()).unwrap_or(0);
            let tout = u.get("completion_tokens").and_then(|x| x.as_u64()).unwrap_or(0);
            self.tokens_in.fetch_add(tin, Ordering::Relaxed);
            self.tokens_out.fetch_add(tout, Ordering::Relaxed);
            self.calls.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn send(&self, messages: Vec<Value>) -> anyhow::Result<Value> {
        let body = json!({
            "model": self.model,
            "messages": messages,
            "temperature": 0.0,
            "stream": false,
        });
        let mut last_err = anyhow::anyhow!("未调用");
        for attempt in 0..self.retries {
            match self.try_complete(&body) {
                Ok(v) => {
                    self.accumulate_usage(&v);
                    return Ok(v);
                }
                Err(e) => {
                    last_err = e;
                    if attempt + 1 < self.retries {
                        std::thread::sleep(Duration::from_secs(3 * (attempt as u64 + 1)));
                    }
                }
            }
        }
        Err(last_err)
    }

    /// 单轮 user prompt（词表/拓展表生成用）。
    pub fn complete_json(&self, prompt: &str) -> anyhow::Result<Value> {
        self.send(vec![json!({"role": "user", "content": prompt})])
    }

    /// system + user（概述生成用：prompt v2 系统指令 + 节点内容）。
    pub fn complete_json_messages(&self, system: &str, user: &str) -> anyhow::Result<Value> {
        self.send(vec![
            json!({"role": "system", "content": system}),
            json!({"role": "user", "content": user}),
        ])
    }

    /// 联通测试：调用一次模型（文本响应，非 JSON），验证 endpoint + api_key + model 可用。
    pub fn ping(&self) -> anyhow::Result<String> {
        let body = json!({
            "model": self.model,
            "messages": [{"role": "user", "content": "Reply with the single word: ok"}],
            "temperature": 0.0,
            "stream": false,
            "max_tokens": 8,
        });
        let agent = ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(self.timeout_secs))
            .build();
        let mut req = agent.post(&self.endpoint);
        if let Some(key) = &self.api_key {
            req = req.set("Authorization", &format!("Bearer {}", key));
        }
        let resp = req
            .send_json(body)
            .map_err(|e| anyhow::anyhow!("联通请求失败: {}", e))?;
        let json: Value = resp
            .into_json()
            .map_err(|e| anyhow::anyhow!("联通响应解析失败: {}", e))?;
        json.pointer("/choices/0/message/content")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .ok_or_else(|| anyhow::anyhow!("联通响应缺少 content: {}", json))
    }

    fn try_complete(&self, body: &Value) -> anyhow::Result<Value> {
        let agent = ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(self.timeout_secs))
            .build();
        let mut req = agent.post(&self.endpoint);
        if let Some(key) = &self.api_key {
            req = req.set("Authorization", &format!("Bearer {}", key));
        }
        let resp = req
            .send_json(body.clone())
            .map_err(|e| anyhow::anyhow!("LLM 请求失败: {}", e))?;
        let json: Value = resp
            .into_json()
            .map_err(|e| anyhow::anyhow!("LLM 响应解析失败: {}", e))?;
        let content = json
            .pointer("/choices/0/message/content")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("LLM 响应缺少 content: {}", json))?;
        parse_model_json(content)
            .ok_or_else(|| anyhow::anyhow!("模型输出非 JSON: {}", content))
    }
}

/// 模型 JSON 解析（§5.3 鲁棒性）：剥 markdown 围栏 + 前后杂文取首个平衡 JSON 对象。
fn parse_model_json(content: &str) -> Option<Value> {
    let s = content.trim();
    let s = if let Some(rest) = s.strip_prefix("```") {
        let rest = rest.strip_prefix("json").unwrap_or(rest).trim();
        rest.strip_suffix("```").unwrap_or(rest).trim()
    } else {
        s
    };
    if let Ok(v) = serde_json::from_str::<Value>(s) {
        return Some(v);
    }
    let mut depth = 0i32;
    let mut start = None;
    for (i, ch) in s.char_indices() {
        match ch {
            '{' => {
                if depth == 0 {
                    start = Some(i);
                }
                depth += 1;
            }
            '}' => {
                depth -= 1;
                if depth == 0 {
                    if let Some(st) = start {
                        if let Ok(v) = serde_json::from_str::<Value>(&s[st..=i]) {
                            return Some(v);
                        }
                        start = None;
                    }
                }
            }
            _ => {}
        }
    }
    None
}

/// 并发批处理：N 个 worker 分批次（批元素类型泛化：String 词表 / usize 概述索引等）。
pub(crate) fn run_concurrent<I: Clone + Send + Sync, T: Send>(
    batches: Vec<Vec<I>>,
    workers: usize,
    job: impl Fn(Vec<I>) -> Option<T> + Sync,
) -> Vec<Option<T>> {
    if batches.is_empty() {
        return Vec::new();
    }
    let n = workers.max(1).min(batches.len());
    let results = std::sync::Mutex::new((0..batches.len()).map(|_| None).collect::<Vec<Option<T>>>());
    let job_ref = &job;
    let batches_ref = &batches;
    std::thread::scope(|s| {
        let mut handles = Vec::new();
        for w in 0..n {
            let results = &results;
            handles.push(s.spawn(move || {
                let mut idx = w;
                while idx < batches_ref.len() {
                    let out = job_ref(batches_ref[idx].clone());
                    results.lock().unwrap()[idx] = out;
                    idx += n;
                }
            }));
        }
        for h in handles {
            let _ = h.join();
        }
    });
    results.into_inner().unwrap_or_default()
}

// ---------- ① 确定性提取（§3.1） ----------

/// 节级 df：每词在 section 的 (name + overview + body) 中出现 ≥1 次计 1。
pub fn section_df(sections: &[Entry], words: &[String]) -> HashMap<String, usize> {
    let texts: Vec<String> = sections
        .iter()
        .map(|s| format!("{} {} {}", s.name, s.overview.as_deref().unwrap_or(""), s.body))
        .collect();
    let mut df = HashMap::new();
    for w in words {
        df.insert(w.clone(), texts.iter().filter(|t| t.contains(w.as_str())).count());
    }
    df
}

fn is_cjk(ch: char) -> bool {
    ('\u{4e00}'..='\u{9fff}').contains(&ch)
}

/// 术语提取 + 过滤去噪（§3.1 ①）：CJK n-gram（2-4 字）+ EN 专有名词，df/tf 阈值 + 噪声 + 去冗余。
/// 返回候选术语（tf 降序）。零 LLM。
pub fn extract_terms(sections: &[Entry]) -> Vec<String> {
    let sw = stopwords();
    let en_re = regex::Regex::new(
        r"[A-Z][A-Za-z0-9]*\.?[A-Za-z0-9]*|[a-z]+[A-Z][A-Za-z0-9]+|[A-Z]{2,}(?:\d+)?|[A-Za-z]+[0-9]+[A-Za-z]*",
    )
    .expect("EN regex");

    let mut cjk_df: HashMap<String, usize> = HashMap::new();
    let mut cjk_tf: HashMap<String, usize> = HashMap::new();
    let mut en_df: HashMap<String, usize> = HashMap::new();
    let mut en_tf: HashMap<String, usize> = HashMap::new();

    for s in sections {
        let b = &s.body;
        let mut seen_c: HashSet<String> = HashSet::new();
        let mut seen_e: HashSet<String> = HashSet::new();
        // CJK runs：连续 CJK 段的 n-gram（2-4 字）
        let mut run = String::new();
        let flush = |run: &str,
                     sw: &HashSet<&'static str>,
                     cjk_df: &mut HashMap<String, usize>,
                     cjk_tf: &mut HashMap<String, usize>,
                     seen_c: &mut HashSet<String>| {
            let chars: Vec<char> = run.chars().collect();
            if chars.len() < 2 {
                return;
            }
            for n in 2..=4usize {
                if chars.len() < n {
                    continue;
                }
                for i in 0..=chars.len() - n {
                    let ph: String = chars[i..i + n].iter().collect();
                    if sw.iter().any(|s| ph.contains(s)) {
                        continue;
                    }
                    *cjk_tf.entry(ph.clone()).or_default() += 1;
                    if seen_c.insert(ph.clone()) {
                        *cjk_df.entry(ph).or_default() += 1;
                    }
                }
            }
        };
        for ch in b.chars() {
            if is_cjk(ch) {
                run.push(ch);
            } else {
                flush(&run, &sw, &mut cjk_df, &mut cjk_tf, &mut seen_c);
                run.clear();
            }
        }
        flush(&run, &sw, &mut cjk_df, &mut cjk_tf, &mut seen_c);
        // EN 专有名词（负向断言：前一字符非字母数字——regex crate 无 lookbehind，手动检查）
        let bytes = b.as_bytes();
        for m in en_re.find_iter(b) {
            let prev_ok = m.start() == 0
                || !bytes[m.start() - 1].is_ascii_alphanumeric();
            if !prev_ok {
                continue;
            }
            let t = m.as_str().to_string();
            if t.chars().count() < 3 {
                continue;
            }
            *en_tf.entry(t.clone()).or_default() += 1;
            if seen_e.insert(t.clone()) {
                *en_df.entry(t).or_default() += 1;
            }
        }
    }

    // CJK 过滤：df≥3 + tf≥10 + 非噪声 + 去冗余（长短语留，短的被长包含则弃）
    let mut cjk: Vec<(String, usize)> = cjk_df
        .iter()
        .filter(|(p, &d)| d >= DF_MIN && cjk_tf.get(*p).copied().unwrap_or(0) >= TF_MIN && !CJK_NOISE.contains(&p.as_str()))
        .map(|(p, _)| (p.clone(), cjk_tf[p]))
        .collect();
    cjk.sort_by(|a, b| b.0.len().cmp(&a.0.len())); // 长度降序
    let mut keep: Vec<String> = Vec::new();
    for (p, _) in &cjk {
        if !keep.iter().any(|b| b.contains(p.as_str())) {
            keep.push(p.clone());
        }
    }
    let mut cjk_final: Vec<(String, usize)> = cjk.into_iter().filter(|(p, _)| keep.contains(p)).collect();

    // EN 过滤：df≥2 + tf≥5 + 非噪声
    let mut en: Vec<(String, usize)> = en_df
        .iter()
        .filter(|(t, &d)| d >= DF_EN && en_tf.get(*t).copied().unwrap_or(0) >= TF_EN && !EN_NOISE.contains(&t.as_str()))
        .map(|(t, _)| (t.clone(), en_tf[t]))
        .collect();

    // 候选排序：CJK tf 降序 + EN tf 降序
    cjk_final.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    en.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    cjk_final.into_iter().map(|(p, _)| p).chain(en.into_iter().map(|(t, _)| t)).collect()
}

// ---------- ③ 核心词表（§3.2：确定性，不调模型、不基于 term_base） ----------

/// 代码标识符（驼峰：PoseRequest）→ 不编目。
fn is_code_ident(w: &str) -> bool {
    w.as_bytes().windows(2).any(|p| p[0].is_ascii_lowercase() && p[1].is_ascii_uppercase())
}

/// 词形归一（简化 NFKC）：小写 + 去标点/空格/连字符。
fn normalize(w: &str) -> String {
    w.chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '-' | '_' | '/' | '.' | ':' | '：' | ',' | '，' | '、'))
        .flat_map(|c| c.to_lowercase())
        .collect()
}

/// 字符多重集（异序词检测：存储/储存 → 同 multiset）。
fn char_multiset(s: &str) -> String {
    let mut chars: Vec<char> = s.chars().collect();
    chars.sort();
    chars.into_iter().collect()
}

/// 核心词表确定性筛选（流程 v4 ①②③，去④模型）：
/// 候选 → 分流（GENERIC 噪声滤 + 剔代码）→ 节级 df≥30（高频广覆盖）→ 词形归一合并（存储/储存）。
/// 纯确定性，零 LLM，不基于 term_base。
pub fn deterministic_core_vocab(candidates: &[String], df_map: &HashMap<String, usize>) -> Vec<String> {
    let filtered: Vec<&String> = candidates
        .iter()
        .filter(|w| w.chars().count() >= 2 && !GENERIC.contains(&w.as_str()) && !is_code_ident(w))
        .collect();
    let high_df: Vec<&String> = filtered
        .iter()
        .filter(|w| df_map.get(w.as_str()).copied().unwrap_or(0) >= CORE_DF_THRESHOLD)
        .copied()
        .collect();
    // 词形归一 + 异序词合并
    let mut norm_groups: HashMap<String, Vec<&String>> = HashMap::new();
    for w in &high_df {
        norm_groups.entry(normalize(w)).or_default().push(w);
    }
    let mut by_ms: HashMap<String, Vec<&String>> = HashMap::new();
    for (_norm, ws) in norm_groups {
        let canon = ws.iter().max_by_key(|w| w.chars().count()).unwrap();
        by_ms.entry(char_multiset(&normalize(canon))).or_default().push(canon);
    }
    let mut out: Vec<String> = by_ms
        .into_values()
        .map(|ws| {
            let canon = ws.iter().max_by_key(|w| w.chars().count()).unwrap();
            (*canon).clone()
        })
        .collect();
    out.sort_by(|a, b| {
        df_map.get(b).copied().unwrap_or(0).cmp(&df_map.get(a).copied().unwrap_or(0))
            .then_with(|| a.cmp(b))
    });
    out
}

// ---------- ④ 拓展表（模型生成 syn / lower，§3.2 两轮分开） ----------

/// 概念 → syn（真近义）或 lower（下位）。mode = "syn" | "lower"。两轮分开（prompt 敏感）。
pub fn extension_generate(
    client: &LlmJsonClient,
    concepts: &[String],
    workers: usize,
    batch_size: usize,
    mode: &str,
) -> HashMap<String, Vec<String>> {
    let prompt_tmpl = if mode == "syn" { SYN_PROMPT } else { LOWER_PROMPT };
    let batches: Vec<Vec<String>> = concepts.chunks(batch_size).map(|c| c.to_vec()).collect();
    let results = run_concurrent(batches, workers, |batch| {
        let prompt = prompt_tmpl.replacen("{words}", &batch.join(", "), 1);
        client.complete_json(&prompt).ok()
    });
    let mut out: HashMap<String, Vec<String>> = HashMap::new();
    for r in results.iter().flatten() {
        if let Some(obj) = r.as_object() {
            for (c, v) in obj {
                if !concepts.contains(c) {
                    continue;
                }
                let vals: Vec<String> = v
                    .as_array()
                    .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
                    .unwrap_or_default();
                out.insert(c.clone(), vals);
            }
        }
    }
    out
}

// ---------- 落盘 ----------

/// 词表产物（落盘规范库目录，随规范库走）。
pub struct VocabOutput {
    /// 语料术语全集（确定性提取候选直出，每个候选即术语，不聚合、不维护）。
    pub term_base: Vec<String>,
    pub core: Vec<String>,
    pub extension_syn: HashMap<String, Vec<String>>,
    pub extension_lower: HashMap<String, Vec<String>>,
}

fn write_json(path: &Path, v: &Value) -> Result<()> {
    let s = serde_json::to_string_pretty(v)?;
    std::fs::write(path, s).map_err(|e| anyhow::anyhow!("写入 {} 失败: {}", path.display(), e))
}

/// 落盘 4 个词表文件到规范库目录（文件名与 spec-config vocab 默认一致）。
pub fn write_vocab_files(out_dir: &Path, out: &VocabOutput, df_map: &HashMap<String, usize>, model: &str) -> Result<()> {
    std::fs::create_dir_all(out_dir)?;
    // term_base.json：候选直出（groups {术语: [术语]}，无聚合）
    let term_groups: HashMap<String, Vec<String>> = out
        .term_base
        .iter()
        .map(|w| (w.clone(), vec![w.clone()]))
        .collect();
    write_json(
        &out_dir.join("term_base.json"),
        &json!({"groups": term_groups, "singletons": [],
                "n_candidates": out.term_base.len(), "model": model, "prompt_ver": "candidate-direct"}),
    )?;
    let core_groups: HashMap<String, Vec<String>> = out.core.iter().map(|w| (w.clone(), vec![w.clone()])).collect();
    let core_df: HashMap<String, usize> = out.core.iter().map(|w| (w.clone(), df_map.get(w).copied().unwrap_or(0))).collect();
    write_json(&out_dir.join("core_vocab.json"), &json!({"groups": core_groups, "df": core_df}))?;
    write_json(&out_dir.join("extension_syn.json"), &json!(out.extension_syn))?;
    write_json(&out_dir.join("extension_lower.json"), &json!(out.extension_lower))?;
    Ok(())
}

// ---------- 主流程 ----------

/// 词表生成摘要（供 CLI 打印）。
#[derive(Debug, Default)]
pub struct VocabSummary {
    pub candidates: usize,
    pub term_base_terms: usize,
    pub core: usize,
    pub extension_concepts: usize,
    pub ext_syn: usize,
    pub ext_lower: usize,
    pub dry: bool,
}

/// 完整词表生成：
///   extract（确定性）→ 术语全集（候选直出）→ 核心词表（确定性，§3.2 ①②③ 去模型）
///   → 拓展表（模型 syn/lower）。
/// `llm=None`（无 key）或 `dry=true` → 只跑确定性部分（术语全集 + 核心词表），不调模型、不落盘
/// 。
pub fn build_vocab(
    sections: &[Entry],
    out_dir: &Path,
    llm: Option<&LlmJsonClient>,
    workers: usize,
    dry: bool,
) -> Result<VocabSummary> {
    let cands = extract_terms(sections);
    let df_map = section_df(sections, &cands);
    // 核心词表（确定性：分流 → df≥30 → 词形归一），不调模型、不基于 term_base
    let core = deterministic_core_vocab(&cands, &df_map);
    let mut sum = VocabSummary {
        candidates: cands.len(),
        term_base_terms: cands.len(), // 术语全集 = 候选直出
        core: core.len(),
        dry,
        ..Default::default()
    };
    eprintln!("[vocab] 提取候选 {} · 术语全集（候选直出）{} · 确定性核心词表 {}", sum.candidates, sum.term_base_terms, sum.core);
    if dry || llm.is_none() {
        return Ok(sum);
    }
    let client = llm.expect("llm 已检查非 None");

    // 拓展表：候选里 df≥30 概念（含上位泛概念）→ syn + lower 两轮分开
    let mut ext_concepts: Vec<String> = cands
        .iter()
        .filter(|w| df_map.get(w.as_str()).copied().unwrap_or(0) >= CORE_DF_THRESHOLD)
        .cloned()
        .collect();
    ext_concepts.sort_by(|a, b| df_map.get(b).copied().unwrap_or(0).cmp(&df_map.get(a).copied().unwrap_or(0)).then_with(|| a.cmp(b)));
    sum.extension_concepts = ext_concepts.len();
    eprintln!("[vocab] 拓展概念源（候选 df≥30）: {} —— syn 轮", sum.extension_concepts);
    let ext_syn = extension_generate(client, &ext_concepts, workers, 40, "syn");
    eprintln!("[vocab] syn 完成: {} 概念 —— lower 轮", ext_syn.len());
    let ext_lower = extension_generate(client, &ext_concepts, workers, 40, "lower");
    sum.ext_syn = ext_syn.len();
    sum.ext_lower = ext_lower.len();
    eprintln!("[vocab] lower 完成: {} 概念", ext_lower.len());

    // 落盘（4 个词表文件，随规范库走）
    let model = client.model.clone();
    write_vocab_files(
        out_dir,
        &VocabOutput { term_base: cands, core, extension_syn: ext_syn, extension_lower: ext_lower },
        &df_map,
        &model,
    )?;
    Ok(sum)
}
