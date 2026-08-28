//! 文本处理：CJK 分词（bigram）+ ASCII 词 + 停用词 + token 计数。
//! 对应建库方案 §5.3：FTS5 unicode61 不切中文，需预切后空格连接。

use std::collections::HashSet;

/// CJK 区间：一(U+4E00)-鿿(U+9FFF)，㐀(U+3400)-䶿(U+4DBF)
pub fn is_cjk(ch: char) -> bool {
    ('\u{4e00}'..='\u{9fff}').contains(&ch) || ('\u{3400}'..='\u{4dbf}').contains(&ch)
}

pub fn cjk_bigrams(run: &str) -> Vec<String> {
    let cleaned: String = run.chars().filter(|c| !c.is_whitespace()).collect();
    let chars: Vec<char> = cleaned.chars().collect();
    if chars.len() == 1 {
        return vec![chars[0].to_string()];
    }
    (0..chars.len() - 1)
        .map(|i| chars[i].to_string() + &chars[i + 1].to_string())
        .collect()
}

pub fn stopwords() -> HashSet<&'static str> {
    "的 了 是 在 和 与 及 或 等 为 以 对 于 到 也 中 之 上 下 个 一 不 会 将 并 而 被 把 这 那 有 用 该 此 从 按 如 可 需 要 请 让 我们 文档 实现 设计 进行 通过 其中 一个 以及 对于 这些 那些 这个 那个 可以 需要 应该 因为 所以 但是 然而 如果 则 就 都 还 又 已经 正在 目前 当前 相关 内容 部分 信息 如下 所示 参见 见 详见 以及 其中"
        .split_whitespace()
        .collect()
}

/// 词元列表（bigram：cjk=True 中文走重叠 bigram；cjk=False 中文整串一个 token）。
pub fn tokenize(text: &str, cjk: bool) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut cjk_run = String::new();
    let mut ascii_run = String::new();
    let mut flushing_cjk = false;

    let flush = |tokens: &mut Vec<String>, flushing_cjk: &mut bool, cjk_run: &mut String, ascii_run: &mut String| {
        if *flushing_cjk {
            if !cjk_run.is_empty() {
                if cjk {
                    tokens.extend(cjk_bigrams(cjk_run));
                } else {
                    tokens.push(std::mem::take(cjk_run));
                }
            }
            cjk_run.clear();
        } else if !ascii_run.is_empty() {
            tokens.extend(
                ascii_run
                    .to_ascii_lowercase()
                    .split(|c: char| !c.is_ascii_alphanumeric())
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string()),
            );
            ascii_run.clear();
        }
    };

    for ch in text.chars() {
        if is_cjk(ch) {
            if !flushing_cjk && !ascii_run.is_empty() {
                flush(&mut tokens, &mut flushing_cjk, &mut cjk_run, &mut ascii_run);
            }
            flushing_cjk = true;
            cjk_run.push(ch);
        } else {
            if flushing_cjk && !cjk_run.is_empty() {
                flush(&mut tokens, &mut flushing_cjk, &mut cjk_run, &mut ascii_run);
            }
            flushing_cjk = false;
            ascii_run.push(ch);
        }
    }
    flush(&mut tokens, &mut flushing_cjk, &mut cjk_run, &mut ascii_run);
    tokens
}

/// 字符 n-gram 集（P4 倒排索引 + 查询词定位，§4.2 计算量优化）：
/// CJK 单字符 + CJK 相邻 2 字 + ASCII 相邻 2 字符（小写）。
/// 节点命中查询词 q（子串）→ q 的 n-gram ⊆ 节点 n-gram → 倒排候选等价 cover>0。
pub fn ngrams_of(text: &str) -> std::collections::HashSet<String> {
    use std::collections::HashSet;
    let mut out = HashSet::new();
    let chars: Vec<char> = text.chars().collect();
    for i in 0..chars.len() {
        let c = chars[i];
        if is_cjk(c) {
            out.insert(c.to_string());
            if i + 1 < chars.len() && is_cjk(chars[i + 1]) {
                out.insert(format!("{}{}", c, chars[i + 1]));
            }
        } else if c.is_ascii_alphanumeric() {
            if i + 1 < chars.len() && chars[i + 1].is_ascii_alphanumeric() {
                let pair = format!(
                    "{}{}",
                    c.to_ascii_lowercase(),
                    chars[i + 1].to_ascii_lowercase()
                );
                out.insert(pair);
            }
        }
    }
    out
}

/// FTS 预切：token 空格连接（过滤停用词）。
pub fn preprocess_for_fts(text: &str, cjk: bool) -> String {
    let sw = stopwords();
    tokenize(text, cjk)
        .into_iter()
        .filter(|t| !t.is_empty() && !sw.contains(t.as_str()))
        .collect::<Vec<_>>()
        .join(" ")
}

/// token 计数：CJK 1 token/字，ASCII 4 字符/token（固定计数，防跨方案漂移）。
pub fn token_count(text: &str) -> usize {
    let cjk = text.chars().filter(|c| is_cjk(*c)).count();
    let ascii_alnum = text
        .chars()
        .filter(|c| c.is_ascii() && c.is_ascii_alphanumeric())
        .count();
    cjk + ascii_alnum.div_ceil(4)
}

/// UTF-8 字节数（`s.len()`）——真实存储/带宽/负载（CJK 1 字 = 3 字节；RAG 系统用 KB 报检索返回量）。
pub fn byte_len(s: &str) -> usize {
    s.len()
}

/// 字节 → KB（RAG 可比指标：检索返回片段 / 注入上下文负载）。
pub fn kb(s: &str) -> f64 {
    s.len() as f64 / 1024.0
}

pub fn unique_keep_order(items: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    items
        .into_iter()
        .filter(|it| seen.insert(it.clone()))
        .collect()
}
