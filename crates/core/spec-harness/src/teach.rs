//! 教（阶段2：规约库查询注入）。
//! 任务原文直接作查询注入规约库卡片（壳+摘要），模型据此选择性 read(id) 精读核。

use rusqlite::Connection;
use spec_library::config::QueryConfig;
use spec_library::retrieve::retrieve as lib_retrieve;

/// 按 id 取条目正文——**不截断**，返回完整 body。
///
/// 体量为空的节点（文档容器 / 被「超阈值细分」拆成子节的父章节）递归聚合其下整个子树
/// 的 section 正文，让模型按 id 精读能读到实质内容，而不是空读烧轮次。
/// id 容错：模型偶尔省略 `doc:` 前缀（query 壳返回 `[doc:X:sN]`，read 时却写 `X:sN`），
/// 逐一尝试候选 id，命中非空即返回。
pub(crate) fn entry_body(conn: &Connection, id: &str) -> String {
    let mut candidates: Vec<String> = vec![id.to_string()];
    if let Some(stripped) = id.strip_prefix("doc:") {
        candidates.push(stripped.to_string());
    } else {
        candidates.push(format!("doc:{id}"));
    }
    for cand in &candidates {
        let body = entry_body_exact(conn, cand);
        if !body.is_empty() {
            return body;
        }
    }
    String::new()
}

/// 精确 id 取正文：
/// - 叶子节：自身 body
/// - 有子节的节点（父节被切分/有子标题）：自身 body + 递归聚合全部子节——读取才完整，
///   避免 Agent 读父节只拿到简介/空壳（2 被切成 2.1/2.2 后父节只剩标题）而浪费轮次
fn entry_body_exact(conn: &Connection, id: &str) -> String {
    let raw: String = conn
        .query_row("SELECT body FROM nodes WHERE id=?1", [id], |r| r.get(0))
        .unwrap_or_default();
    let has_children = conn
        .query_row(
            "SELECT 1 FROM nodes WHERE parent=?1 AND kind='section' LIMIT 1",
            [id],
            |_| Ok(()),
        )
        .is_ok();
    if !has_children {
        return raw;
    }
    let subtree = collect_subtree(conn, id);
    if raw.is_empty() {
        return subtree;
    }
    if subtree.is_empty() {
        return raw;
    }
    format!("{}\n\n{}", raw, subtree)
}

/// 递归收集 parent 下的所有 section 后代（含更深层），按 id 序拼接为 `【name】body`。
/// 文档容器与拆分出的父章节（body 空、子节有正文）都走这里。
/// 节正文 → 短简介（薄索引用，帮模型判断相关性，避免标题误导而全读）：
/// 取第一个非表格/非代码块/非标题行，去 markdown 符号，截断 ~30 字符。
fn section_blurb(body: &str) -> String {
    for line in body.lines() {
        let t = line.trim();
        if t.is_empty()
            || t.starts_with('|')
            || t.starts_with("```")
            || t.starts_with('#')
            || t.starts_with('┌')
            || t.starts_with('└')
            || t.starts_with('│')
            || t.chars().all(|c| c == '-' || c == '*' || c == '=' || c == ' ')
        {
            continue; // 表格 / 代码块 / 标题 / 框线图 / 分隔线
        }
        let clean: String = t.chars().filter(|c| *c != '*' && *c != '`' && *c != '>').collect();
        let truncated: String = clean.chars().take(30).collect();
        if !truncated.is_empty() {
            return truncated;
        }
    }
    String::new()
}

/// 低信息密度节判定（整文档/父节聚合时剥离，防低价值内容进上下文浪费 token）：
/// 1) 节名黑名单：变更记录/审批签字/数据埋点/GWT 测试场景/附录等（语料命名一致，按 name 匹配非正文正则）
/// 2) 表格密度启发式：body 大量是表格/代码块且几乎没有散文 → 纯表节
fn is_low_value_section(name: &str, body: &str) -> bool {
    const BLACKLIST: [&str; 9] = [
        "变更记录", "变更历史", "审批签字", "数据埋点", "附录", "GWT", "测试场景", "测试用例", "参考",
    ];
    if BLACKLIST.iter().any(|k| name.contains(k)) {
        return true;
    }
    // 表格密度：>60% 行是表格/代码块，且散文（非表行）字符 < 50 → 纯表节
    let mut table_lines = 0usize;
    let mut prose_chars = 0usize;
    for ln in body.lines() {
        let t = ln.trim();
        if t.is_empty() {
            continue;
        }
        if t.starts_with('|') || t.starts_with("```") || t.starts_with("---") || t.starts_with("**") {
            table_lines += 1;
        } else {
            prose_chars += t.len();
        }
    }
    let total = table_lines + if prose_chars > 0 { 1 } else { 0 };
    if total > 0 && table_lines * 5 > total * 3 && prose_chars < 50 {
        return true;
    }
    false
}

fn collect_subtree(conn: &Connection, root: &str) -> String {
    fn walk(conn: &Connection, parent: &str, out: &mut Vec<(String, String)>) {
        if let Ok(mut st) = conn.prepare(
            "SELECT id, name, body FROM nodes WHERE parent=?1 AND kind='section' ORDER BY id",
        ) {
            if let Ok(rows) = st.query_map([parent], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            }) {
                for r in rows.flatten() {
                    // 剥离低信息密度节（变更记录/审批签字/纯表节等），防污染上下文
                    if is_low_value_section(&r.1, &r.2) {
                        continue; // 低密度节整体跳过（含其子树）
                    }
                    if !r.2.is_empty() {
                        out.push((r.1, r.2));
                    }
                    walk(conn, &r.0, out); // 递归子节（树可深 2-3 层）
                }
            }
        }
    }
    let mut parts: Vec<(String, String)> = Vec::new();
    walk(conn, root, &mut parts);
    parts
        .into_iter()
        .map(|(name, body)| format!("【{name}】{body}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// 关联壳：给定条目 id，返回其关联（引用关联 + 上下文关联）的其它条目壳。
///
/// 渐进式读取的导航依据——模型读到一条后据此判断信息是否完整、顺哪些关联深入读，
/// 而不是无脑读整文档。引用关联 = references 边（入+出，含 hint）；
/// 上下文关联 = 所属文档（section 时）+ 同文档兄弟节。
pub(crate) fn related_shells(conn: &Connection, id: &str, limit: usize) -> Vec<String> {
    use std::collections::HashSet;
    // 与 entry_body 一致：先解析规范 id（容忍省略 doc: 前缀），否则关联查不到
    let id = canonical_id(conn, id);
    let mut out: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    let mut push = |rid: &str, name: String, tag: String, out: &mut Vec<String>| {
        if out.len() >= limit {
            return;
        }
        out.push(format!("- [{}] {} {}", rid, name, tag));
    };

    // 上下文关联 1：所属文档（仅 section 条目）——提示模型同文档还有哪些可读
    if let Some(parent) = conn
        .query_row("SELECT parent FROM nodes WHERE id=?1 AND kind='section'", [&id], |r| r.get::<_, String>(0))
        .ok()
    {
        if parent != id && parent.starts_with("doc:") && seen.insert(parent.clone()) {
            if let Some(name) = node_name(conn, &parent) {
                push(&parent, name, "（所属文档）".to_string(), &mut out);
            }
        }
    }

    // 引用关联：references 出边 + 入边（含 hint）
    let sql = "SELECT to_id, hint FROM edges WHERE from_id=?1 AND type='references'
               UNION SELECT from_id, hint FROM edges WHERE to_id=?1 AND type='references'";
    if let Ok(mut st) = conn.prepare(sql) {
        if let Ok(rows) = st.query_map([&id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))
        }) {
            for r in rows.flatten() {
                let (rid, hint) = r;
                if rid == id || !seen.insert(rid.clone()) {
                    continue;
                }
                let name = node_name(conn, &rid).unwrap_or_default();
                let tag = match hint {
                    Some(h) if !h.is_empty() => format!("（{}）", h),
                    _ => String::new(),
                };
                push(&rid, name, tag, &mut out);
            }
        }
    }

    // 上下文关联 2：同文档兄弟节（父=同一文档）——限剩余名额，避免刷屏
    if let Some(parent) = conn
        .query_row("SELECT parent FROM nodes WHERE id=?1 AND kind='section'", [&id], |r| r.get::<_, String>(0))
        .ok()
    {
        let budget = limit.saturating_sub(out.len());
        if budget > 0 {
            if let Ok(mut st) = conn.prepare(
                "SELECT id, name FROM nodes WHERE parent=?1 AND kind='section' AND id!=?2 ORDER BY id LIMIT ?3",
            ) {
                if let Ok(rows) = st.query_map(rusqlite::params![parent, id, budget as i64], |r| {
                    Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
                }) {
                    for r in rows.flatten() {
                        if !seen.insert(r.0.clone()) {
                            continue;
                        }
                        push(&r.0, r.1, "（同文档）".to_string(), &mut out);
                    }
                }
            }
        }
    }
    out
}

fn node_name(conn: &Connection, id: &str) -> Option<String> {
    conn.query_row("SELECT name FROM nodes WHERE id=?1", [id], |r| r.get(0))
        .ok()
}

fn node_exists(conn: &Connection, id: &str) -> bool {
    conn.query_row("SELECT 1 FROM nodes WHERE id=?1", [id], |_| Ok(()))
        .is_ok()
}

/// 解析规范 id：优先原样；原样不存在时补/去 `doc:` 前缀（与 entry_body 同容错）。
pub(crate) fn canonical_id(conn: &Connection, id: &str) -> String {
    if node_exists(conn, id) {
        return id.to_string();
    }
    if let Some(stripped) = id.strip_prefix("doc:") {
        if node_exists(conn, stripped) {
            return stripped.to_string();
        }
    } else if node_exists(conn, &format!("doc:{id}")) {
        return format!("doc:{id}");
    }
    id.to_string()
}

/// 薄索引：按任务过滤的文档级导航（doc → 章节），模型快速定位信息位置，免发现型 query。
/// 相关性由任务 query 检索保证——只列命中相关文档的章节结构（非全库静态目录）。
pub(crate) fn thin_index(
    conn: &Connection,
    task: &str,
    top_docs: usize,
    max_sections: usize,
) -> String {
    let (hits, _missing, _clarify) =
        lib_retrieve(conn, task, &QueryConfig::default()).unwrap_or_default();
    // 1) 从命中收集相关文档（按命中顺序去重，限 top_docs 个）
    let mut docs: Vec<String> = Vec::new();
    for h in &hits {
        let d = doc_of(&h.id);
        if !docs.contains(&d) && docs.len() < top_docs {
            docs.push(d);
        }
    }
    if docs.is_empty() {
        return String::new();
    }
    // 2) 每个相关文档列出其顶层章节（id + 短名）
    let mut out = String::from(
        "## 库导航（薄索引 · 按任务相关文档）\n\
         读某节用 {\"tool\":\"read\",\"id\":\"<文档id>:s<节号>\"}\n",
    );
    for d in &docs {
        let name = node_name(conn, d).unwrap_or_default();
        let dim: String = conn
            .query_row("SELECT dimension FROM nodes WHERE id=?1", [d], |r| r.get(0))
            .unwrap_or_default();
        out.push_str(&format!("- [{}] {} · {}\n    ", d, dim, name));
        // 按章节数字排序（s4 < s12），使显示顺序 = 文档实际章节顺序
        if let Ok(mut st) = conn.prepare(
            "SELECT id, name, body FROM nodes WHERE parent=?1 AND kind='section'
             ORDER BY CAST(substr(id, instr(id, ':s')+2) AS INTEGER) LIMIT ?2",
        ) {
            if let Ok(rows) = st.query_map(rusqlite::params![d, max_sections as i64], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            }) {
                let parts: Vec<String> = rows
                    .flatten()
                    // 低密度节不进索引，模型看不到就不会去读
                    .filter(|(_, sn, sb)| !is_low_value_section(sn, sb))
                    .map(|(sid, sname, sb)| {
                        // sid 形如 doc:X:sN → 取 :sN 后缀
                        let suffix = sid.rsplit_once(":s").map(|(_, n)| n).unwrap_or(&sid);
                        // 去名称前导章节号（"1. 概述" → "概述"），避免 "s1 1. 概述" 冗余
                        let short = match sname.split_once(' ') {
                            Some((num, rest))
                                if !num.is_empty()
                                    && num
                                        .trim_end_matches('.')
                                        .chars()
                                        .all(|c| c.is_ascii_digit()) =>
                            {
                                rest.trim().to_string()
                            }
                            _ => sname,
                        };
                        // 附短简介（非表行首句）——模型据此判断相关性，不必全读
                        let blurb = section_blurb(&sb);
                        if blurb.is_empty() {
                            format!("s{} {}", suffix, short)
                        } else {
                            format!("s{} {} — {}", suffix, short, blurb)
                        }
                    })
                    .collect();
                out.push_str(&parts.join(" | "));
            }
        }
        out.push('\n');
    }
    out
}

/// 条目 id → 所属文档 id（`doc:X:sN` → `doc:X`；文档 id 原样）。
fn doc_of(id: &str) -> String {
    if let Some(idx) = id.find(":s") {
        id[..idx].to_string()
    } else {
        id.to_string()
    }
}

/// 教：任务原文检索规约库 → 返回（卡片列表, 注入文本）。
pub(crate) fn teach(conn: &Connection, task: &str, max_teach: usize) -> (Vec<String>, String) {
    let (hits, _missing, _clarify) = lib_retrieve(conn, task, &QueryConfig::default()).unwrap_or_default();
    let cards: Vec<String> = hits
        .iter()
        .take(max_teach)
        .map(|h| {
            // top-N 候选带摘要，模型挑读更准（少读错 = 更省 token）
            let summary = if h.summary.is_empty() {
                String::new()
            } else {
                format!(" — {}", h.summary)
            };
            format!(
                "- [{}] {} · {}{}",
                h.id,
                h.dimension.as_deref().unwrap_or("∅"),
                h.name,
                summary
            )
        })
        .collect();
    let block = if cards.is_empty() {
        "(no matching spec in library - if constraints unclear, ask the user; do not assume)".to_string()
    } else {
        cards.join("\n")
    };
    (cards, block)
}
