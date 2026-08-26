//! Markdown 壳解析：原始 md → 文档条目 + 章节条目（对应建库方案 §2 阶段①）。
//! 处理「原始工程文档」：无 YAML frontmatter，有 `# 标题`、`> **K**：V` 元数据、`##` 章节、跨文档引用。

use crate::model::{Entry, Granularity, Ref};
use crate::text::token_count;
use regex::Regex;
use std::collections::HashSet;
use std::path::Path;

// ---------- 壳字段辅助 ----------

pub fn slugify(name: &str) -> String {
    let re = Regex::new(r"[^0-9a-zA-Z\u{4e00}-\u{9fff}\u{3400}-\u{4dbf}]+").unwrap();
    let s = re.replace_all(name, "-").trim_matches('-').to_string();
    let s = s.chars().take(60).collect::<String>();
    if s.is_empty() { "untitled".into() } else { s }
}

/// 辅助节判定（§8 辅助节降级，2026-08-25 定）：节名剥编号后命中
/// `变更记录/文档目的/附录/术语定义/关联文档/执行摘要/概述(含 X概述)` → priority='aux'。
/// 查询期对 aux 节降权（v6 检索 aux_weight=0.3），但概述类 aux 保留判真材料。
pub fn is_aux_section(name: &str) -> bool {
    let mut n = name.trim();
    // 剥编号前缀："1. 变更记录" / "3.1 术语定义" / "1.1.2 X概述"
    let cut = n
        .char_indices()
        .find(|(_, c)| !(c.is_ascii_digit() || *c == '.' || c.is_whitespace()))
        .map(|(i, _)| i)
        .unwrap_or(n.len());
    n = n[cut..].trim();
    if n.is_empty() {
        return false;
    }
    const AUX_KW: &[&str] = &[
        "变更记录", "变更历史", "更新记录", "修订记录", "版本历史", "changelog",
        "文档目的", "附录", "术语定义", "关联文档", "执行摘要", "概述",
    ];
    AUX_KW.iter().any(|kw| n.contains(kw))
}

fn detect_strength(body: &str) -> Option<String> {
    let must = Regex::new(r"\bMUST\b|\bSHALL\b|必须|禁止|不允许|务必|绝不允许|不得|严禁").unwrap();
    let should = Regex::new(r"\bSHOULD\b|应该|建议|推荐|尽量|宜").unwrap();
    let may = Regex::new(r"\bMAY\b|可以|可选|允许").unwrap();
    if must.is_match(body) { return Some("MUST".into()); }
    if should.is_match(body) { return Some("SHOULD".into()); }
    if may.is_match(body) { return Some("MAY".into()); }
    None
}

fn first_para(text: &str, max_chars: usize) -> String {
    for ln in text.split('\n') {
        let s = ln.trim();
        if !s.is_empty() && !s.starts_with('#') && !s.starts_with('>') {
            return s.chars().take(max_chars).collect();
        }
    }
    text.chars().take(max_chars).collect()
}

// ---------- 元数据（块引 `> **K**：V`） ----------

fn extract_meta(lines: &[String]) -> Vec<(String, String)> {
    let kv = Regex::new(r"^\s*>\s*\*\*([^*]+)\*\*[:：]\s*(.*?)\s*$").unwrap();
    let mut meta: Vec<(String, String)> = Vec::new();
    for ln in lines {
        if let Some(cap) = kv.captures(ln) {
            meta.push((cap[1].trim().to_string(), cap[2].trim().to_string()));
        } else if ln.trim_start().starts_with('>') && !meta.is_empty() && ln.trim() != ">" {
            let last = meta.len() - 1;
            let cont = ln.trim_start().trim_start_matches('>').trim();
            if !cont.is_empty() {
                meta[last].1.push(' ');
                meta[last].1.push_str(cont);
            }
        } else {
            break;
        }
    }
    meta
}

// ---------- 引用提取（确定性，两种粒度，跳过外链） ----------

const EXTERNAL_SCHEMES: [&str; 5] = ["http://", "https://", "ftp://", "mailto:", "www."];

fn clean_ref_target(path: &str) -> Option<String> {
    let p = path.trim().trim_matches(|c| c == '<' || c == '>');
    if p.is_empty() { return None; }
    let lower = p.to_ascii_lowercase();
    if EXTERNAL_SCHEMES.iter().any(|s| lower.starts_with(s)) { return None; }
    let p = p.split('#').next().unwrap_or("").to_string();
    if !p.to_ascii_lowercase().ends_with(".md") { return None; }
    let base = p
        .trim_end_matches('/')
        .trim_end_matches('\\')
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .to_string();
    let stem = base.trim_end_matches(".md").trim_end_matches(".MD").trim().to_string();
    if stem.is_empty() { None } else { Some(stem) }
}

fn unique_refs(refs: Vec<Ref>) -> Vec<Ref> {
    let mut seen = HashSet::new();
    refs.into_iter()
        .filter(|r| {
            let key = (r.doc.clone(), r.granularity == Granularity::Section,
                       r.anchor.clone(), r.number.clone(), r.hint.clone());
            seen.insert(key)
        })
        .collect()
}

/// 确定性提取两种粒度引用（§2.4）。名称解析到「已存在文档」由 edges 完成。
pub fn extract_refs(text: &str) -> Vec<Ref> {
    let md_link = Regex::new(r"\[[^\]]*\]\(([^)]*)\)").unwrap();
    let md_ref = Regex::new(r"([0-9a-zA-Z\u{4e00}-\u{9fff}\u{3400}-\u{4dbf}][\w\-\u{4e00}-\u{9fff}\u{3400}-\u{4dbf}/]*?\.md)").unwrap();
    let book_ref = Regex::new(r"《([^》]+?)(?:\.md)?》").unwrap();
    let rel_line = Regex::new(r"关联(?:文档)?[:：]\s*([^\n]+)").unwrap();
    let section_hint = Regex::new(r"Section\s+([\d.]+)\s*\(([^)]+)\)").unwrap();

    let mut found: Vec<Ref> = Vec::new();
    for line in text.split('\n') {
        // ① Markdown 链接 [text](target)
        for cap in md_link.captures_iter(line) {
            let (path, _, anchor) = partition_hash(&cap[1]);
            let doc = clean_ref_target(&path);
            let Some(doc) = doc else { continue };
            let hint = section_hint.captures(&line[cap.get(0).unwrap().end()..]);
            if !anchor.is_empty() {
                found.push(Ref { doc, granularity: Granularity::Section, anchor: Some(anchor), number: None, hint: None });
            } else if let Some(h) = hint {
                found.push(Ref { doc, granularity: Granularity::Section, number: Some(h[1].to_string()), hint: Some(h[2].to_string()), anchor: None });
            } else {
                found.push(Ref { doc, granularity: Granularity::Doc, anchor: None, number: None, hint: None });
            }
        }
        // ② 裸 X.md（模拟负向断言 (?<![\w\[])）
        let bytes = line.as_bytes();
        for cap in md_ref.captures_iter(line) {
            let start = cap.get(0).unwrap().start();
            let prev_ok = start == 0
                || {
                    let pc = bytes[start - 1] as char;
                    !(pc == '[' || pc.is_ascii_alphanumeric())
                };
            if !prev_ok { continue; }
            // 排除位于外链 URL 内（匹配起点前 40 字符内有 `://`）
            let before = &line[..start];
            let cut = before.len().saturating_sub(40);
            let cut = before
                .char_indices()
                .map(|(i, _)| i)
                .find(|&i| i >= cut)
                .unwrap_or(before.len());
            let tail = &before[cut..];
            if tail.contains("://") { continue; }
            let Some(doc) = clean_ref_target(&cap[1]) else { continue };
            found.push(Ref { doc, granularity: Granularity::Doc, anchor: None, number: None, hint: None });
        }
        // ③ 《X》
        for cap in book_ref.captures_iter(line) {
            found.push(Ref { doc: cap[1].trim().to_string(), granularity: Granularity::Doc, anchor: None, number: None, hint: None });
        }
        // ④ 关联/关联文档 行
        for cap in rel_line.captures_iter(line) {
            for sub in cap[1].split(|c: char| c.is_whitespace() || matches!(c, '、' | ',' | '，' | ';' | '；')) {
                let sub = sub.trim().trim_matches('《').trim_matches('》').trim().trim_end_matches(".md");
                if !sub.is_empty() && !EXTERNAL_SCHEMES.iter().any(|s| sub.starts_with(s)) {
                    found.push(Ref { doc: sub.to_string(), granularity: Granularity::Doc, anchor: None, number: None, hint: None });
                }
            }
        }
    }
    unique_refs(found)
}

fn partition_hash(s: &str) -> (String, String, String) {
    match s.find('#') {
        Some(i) => (s[..i].to_string(), String::new(), s[i + 1..].to_string()),
        None => (s.to_string(), String::new(), String::new()),
    }
}

// ---------- 递归阈值切分（§2.1 粗到细） ----------

struct MdNode {
    id: String,
    kind: &'static str,
    name: String,
    path: String,
    level: u8,
    body: String,
    summary: String,
    overview: Option<String>,
    line: usize,
    anchor: String,
    parent: Option<String>,
    children: Vec<usize>,
    // 关联性1
    prev: Option<String>,
    next: Option<String>,
    parent_shell: Option<String>,
    prev_shell: Option<String>,
    next_shell: Option<String>,
}

fn subtree_tokens(tree: &[MdNode], idx: usize) -> usize {
    let mut total = token_count(&tree[idx].body);
    for &c in &tree[idx].children {
        total += subtree_tokens(tree, c);
    }
    total
}

fn merge_subtree(tree: &[MdNode], idx: usize) -> String {
    let mut parts = vec![tree[idx].body.clone()];
    for &c in &tree[idx].children {
        let marker = "#".repeat(tree[c].level.max(1) as usize);
        parts.push(format!("{} {}\n\n{}", marker, tree[c].name, merge_subtree(tree, c)));
    }
    parts
        .into_iter()
        .filter(|p| !p.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn split_paragraphs(body: &str, max_tokens: usize) -> Vec<String> {
    let re = Regex::new(r"\n\s*\n").unwrap();
    let paras: Vec<String> = re
        .split(body)
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect();
    let mut parts: Vec<String> = Vec::new();
    let mut cur: Vec<String> = Vec::new();
    let mut cur_t = 0usize;
    for p in paras {
        let t = token_count(&p);
        if !cur.is_empty() && cur_t + t > max_tokens {
            parts.push(cur.join("\n\n"));
            cur.clear();
            cur_t = 0;
        }
        cur_t += t;
        cur.push(p);
    }
    if !cur.is_empty() {
        parts.push(cur.join("\n\n"));
    }
    parts
}

fn apply_threshold(tree: &mut Vec<MdNode>, idx: usize, chunk_tokens: usize) {
    if tree[idx].children.is_empty() {
        if token_count(&tree[idx].body) > chunk_tokens {
            let parts = split_paragraphs(&tree[idx].body, chunk_tokens);
            if parts.len() > 1 {
                let base_id = tree[idx].id.clone();
                let base_name = tree[idx].name.clone();
                let base_level = tree[idx].level;
                let path = tree[idx].path.clone();
                let mut new_children = Vec::new();
                for (i, p) in parts.iter().enumerate() {
                    let name = format!("{}.{}", base_name, i + 1);
                    new_children.push(MdNode {
                        id: format!("{}.{}", base_id, i + 1),
                        kind: "section",
                        name,
                        path: path.clone(),
                        level: base_level + 1,
                        body: p.clone(),
                        summary: String::new(),   // 阈值切分条目标题 summary 为空
                        overview: None,
                        line: 0,
                        anchor: slugify(&format!("{}.{}", base_name, i + 1)),
                        parent: Some(base_id.clone()),
                        children: Vec::new(),
                        prev: None, next: None, parent_shell: None, prev_shell: None, next_shell: None,
                    });
                }
                let start = tree.len();
                tree.extend(new_children);
                tree[idx].children = (start..tree.len()).collect();
                tree[idx].body = String::new();
            }
        }
        return;
    }
    if subtree_tokens(tree, idx) <= chunk_tokens {
        tree[idx].body = merge_subtree(tree, idx);
        tree[idx].children.clear();
    } else {
        let kids = tree[idx].children.clone();
        for k in kids {
            apply_threshold(tree, k, chunk_tokens);
        }
    }
}

fn rebuild_siblings(tree: &mut [MdNode], idx: usize) {
    let kids = tree[idx].children.clone();
    for (i, &kid) in kids.iter().enumerate() {
        let prev = if i > 0 { Some(tree[kids[i - 1]].id.clone()) } else { None };
        let next = if i + 1 < kids.len() { Some(tree[kids[i + 1]].id.clone()) } else { None };
        tree[kid].prev = prev.clone();
        tree[kid].next = next.clone();
        tree[kid].parent_shell = Some(tree[idx].name.clone());
        tree[kid].prev_shell = prev.as_ref().map(|_| tree[kids[i - 1]].name.clone());
        tree[kid].next_shell = next.as_ref().map(|_| tree[kids[i + 1]].name.clone());
    }
    for &kid in kids.iter() {
        rebuild_siblings(tree, kid);
    }
}

fn flatten(tree: &[MdNode], idx: usize, out: &mut Vec<Entry>) {
    for &c in &tree[idx].children {
        let n = &tree[c];
        out.push(Entry {
            id: n.id.clone(),
            kind: n.kind,
            name: n.name.clone(),
            path: n.path.clone(),
            dimension: None,
            summary: n.summary.clone(),
            body: n.body.clone(),
            refs: Vec::new(),
            strength: detect_strength(&n.body),
            priority: if is_aux_section(&n.name) {
                Some("aux".into())
            } else {
                None
            },
            keywords: String::new(),
            overview: n.overview.clone(),
            dimension_soft: None,
            implicit_refs: Vec::new(),
            parent: n.parent.clone(),
            confidence: 0.0,
            classified_by: "deterministic".into(),
            line: n.line,
            level: n.level,
            prev: n.prev.clone(),
            next: n.next.clone(),
            parent_shell: n.parent_shell.clone(),
            prev_shell: n.prev_shell.clone(),
            next_shell: n.next_shell.clone(),
            anchor: if n.anchor.is_empty() { None } else { Some(n.anchor.clone()) },
            children: Vec::new(),
        });
        flatten(tree, c, out);
    }
}

/// 解析单个 md：标题栈单次遍历，产出关联性1，递归阈值切分（§2.1.1/§4.2）。
/// 返回 (doc_entry, [section_entries])。
pub fn parse_markdown(path: &Path, min_section_level: u8, chunk_tokens: usize) -> (Entry, Vec<Entry>) {
    let raw = std::fs::read_to_string(path).expect("read md");
    let raw = raw.strip_prefix('\u{feff}').unwrap_or(&raw); // utf-8-sig
    let lines: Vec<String> = raw.split('\n').map(|s| s.to_string()).collect();

    let meta = extract_meta(&lines);
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let slug = slugify(&stem);
    let doc_id = format!("doc:{}", slug);

    // 文档标题：第一个 # 行，否则文件名
    let heading = Regex::new(r"^#\s+(.+?)\s*$").unwrap();
    let mut doc_title = slug.clone();
    for ln in &lines {
        if let Some(cap) = heading.captures(ln) {
            doc_title = cap[1].trim().to_string();
            break;
        }
    }

    let meta_map: std::collections::HashMap<String, String> = meta.iter().cloned().collect();
    let summary = meta_map
        .get("定位")
        .or_else(|| meta_map.get("版本"))
        .cloned()
        .unwrap_or_default();
    let mut doc = Entry::new_document(doc_id.clone(), doc_title.clone(), path.to_string_lossy().into_owned(), summary);
    if let Some(st) = meta_map.get("状态") {
        doc.priority = Some(st.clone());
    }
    doc.strength = detect_strength(&raw);
    // 文档条目 body 为空（正文归章节条目）

    // 树构建：arena + 标题栈（stack = 父节点索引）
    let mut tree: Vec<MdNode> = vec![MdNode {
        id: doc_id.clone(), kind: "document", name: doc_title, path: path.to_string_lossy().into_owned(),
        level: 1, body: String::new(), summary: String::new(), overview: None,
        line: 1, anchor: slug.clone(), parent: None,
        children: Vec::new(), prev: None, next: None, parent_shell: None, prev_shell: None, next_shell: None,
    }];
    let mut stack: Vec<usize> = vec![0];
    let mut cur: Option<usize> = None;
    let mut cur_text: Vec<String> = Vec::new();
    let heading_all = Regex::new(r"^(#{1,6})\s+(.+?)\s*#*\s*$").unwrap();

    let close_cur = |tree: &mut Vec<MdNode>, cur: &mut Option<usize>, cur_text: &mut Vec<String>| {
        if let Some(idx) = cur.take() {
            let body = cur_text.join("\n").trim().to_string();
            tree[idx].body = body.clone();
            tree[idx].summary = first_para(&body, 200);
        }
        cur_text.clear();
    };

    for (i, ln) in lines.iter().enumerate() {
        if let Some(cap) = heading_all.captures(ln) {
            close_cur(&mut tree, &mut cur, &mut cur_text);
            let level = cap[1].len() as u8;
            let title = cap[2].trim().to_string();
            if level == 1 && title == tree[0].name { continue; }
            if level >= min_section_level {
                while stack.len() > 1 && tree[*stack.last().unwrap()].level >= level {
                    stack.pop();
                }
                let parent = *stack.last().unwrap();
                let idx = tree.len();
                tree.push(MdNode {
                    id: format!("{}:s{}", doc_id, idx),
                    kind: "section",
                    name: title.clone(),
                    path: path.to_string_lossy().into_owned(),
                    level,
                    body: String::new(),
                    summary: String::new(),
                    overview: None,
                    line: i + 1,
                    anchor: slugify(&title),
                    parent: Some(tree[parent].id.clone()),
                    children: Vec::new(),
                    prev: None, next: None, parent_shell: None, prev_shell: None, next_shell: None,
                });
                tree[parent].children.push(idx);
                stack.push(idx);
                cur = Some(idx);
            }
        } else if cur.is_some() && !ln.trim_start().starts_with('>') {
            cur_text.push(ln.clone());
        }
    }
    close_cur(&mut tree, &mut cur, &mut cur_text);

    rebuild_siblings(&mut tree, 0);
    apply_threshold(&mut tree, 0, chunk_tokens);
    rebuild_siblings(&mut tree, 0);

    let mut sections = Vec::new();
    flatten(&tree, 0, &mut sections);
    doc.refs = extract_refs(&raw);
    (doc, sections)
}
