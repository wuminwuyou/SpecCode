//! 关联发现（对应建库方案 §2 阶段④ 关联性2，两种引用粒度）。
//! 确定性：containment（父→子，structure）+ 引用解析（explicit，doc/section 两级 + hint）。

use crate::model::{Entry, Granularity, Ref};
use regex::Regex;
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq)]
pub struct Edge {
    pub from: String,
    pub to: String,
    pub ty: String,          // contains | references | related
    pub source: String,      // structure | explicit | shared_terms
    pub granularity: String, // doc | section
    pub hint: Option<String>,
}

fn leading_number(name: &str) -> Option<String> {
    let re = Regex::new(r"^\s*(\d+(?:\.\d+)*)").unwrap();
    re.captures(name).map(|c| c[1].to_string())
}

fn belongs_to(section_id: &str, target_doc: &str) -> bool {
    section_id
        .rsplit_once(":s")
        .map(|(prefix, _)| prefix == target_doc)
        .unwrap_or(false)
}

fn norm(s: &str) -> String {
    let re = Regex::new(r"[^0-9a-zA-Z\u{4e00}-\u{9fff}\u{3400}-\u{4dbf}]").unwrap();
    re.replace_all(s, "").to_string().to_ascii_lowercase()
}

fn normalize_name(name: &str) -> String {
    let re = Regex::new(r"\s+").unwrap();
    re.replace_all(name, "").to_string().to_ascii_lowercase()
}

fn resolve_section(
    target_doc: &str,
    r: &Ref,
    anchor_index: &HashMap<String, String>,
    sections: &[Entry],
) -> Option<String> {
    let mut number = r.number.clone();
    // 1) 锚点精确
    if let Some(anchor) = &r.anchor {
        if let Some(sec_id) = anchor_index.get(anchor) {
            return Some(sec_id.clone());
        }
        // 1b) 锚点归一化
        let an = norm(anchor);
        for s in sections {
            if belongs_to(&s.id, target_doc)
                && s.anchor.as_ref().map(|a| norm(a) == an).unwrap_or(false)
            {
                return Some(s.id.clone());
            }
        }
        // 1c) 锚点是纯数字 → 当序号
        let re = Regex::new(r"^\d+(?:[.\-]\d+)*").unwrap();
        if re.is_match(anchor) {
            number = Some(anchor.replace('-', "."));
        }
    }
    // 2) 序号
    if let Some(num) = &number {
        for s in sections {
            if belongs_to(&s.id, target_doc) && leading_number(&s.name) == Some(num.clone()) {
                return Some(s.id.clone());
            }
        }
    }
    // 3) 提示文本
    if let Some(hint) = &r.hint {
        for s in sections {
            if belongs_to(&s.id, target_doc) && s.name.contains(hint) {
                return Some(s.id.clone());
            }
        }
    }
    None
}

/// 隐式引用边（§3.4/§5.4）：模型 implicit_refs 候选 → target 解析到已有文档（evidence 子串校验
/// 已在语义提炼阶段做过）→ 隐式 references 边（source=llm）。同文档引用丢弃。
pub fn discover_implicit_edges(docs: &[Entry], sections: &[Entry], threshold: f64) -> Vec<Edge> {
    // doc_index：文档标题 + 文件名 stem（模型 target 常是文件名，如 Edge-AI-Pipeline-Architecture）
    let mut doc_index: HashMap<String, String> = HashMap::new();
    for d in docs {
        doc_index.insert(normalize_name(&d.name), d.id.clone());
        let base = d
            .path
            .trim_end_matches(['/', '\\'])
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or("")
            .to_string();
        let stem = base.strip_suffix(".md").unwrap_or(&base).to_string();
        doc_index.entry(normalize_name(&stem)).or_insert_with(|| d.id.clone());
    }
    let mut edges: Vec<Edge> = Vec::new();
    for sec in sections {
        for r in &sec.implicit_refs {
            if r.confidence < threshold {
                continue;
            }
            let from_doc = crate::classify::doc_of(&sec.id);
            if let Some(target) = doc_index.get(&normalize_name(&r.target)) {
                if *target != from_doc {
                    edges.push(Edge {
                        from: sec.id.clone(),
                        to: target.clone(),
                        ty: "references".into(),
                        source: "llm".into(),
                        granularity: "doc".into(),
                        hint: Some(r.target.clone()),
                    });
                }
            }
        }
    }
    edges
}

/// 返回 (edges, unresolved_refs)。edges 按 (from,to,ty,source,granularity) 去重、优先保留带 hint。
pub fn discover_edges(docs: &[Entry], sections: &[Entry]) -> (Vec<Edge>, Vec<Ref>) {
    let mut edges: Vec<Edge> = Vec::new();
    // 1. containment（父 → 子章节）
    for sec in sections {
        if let Some(p) = &sec.parent {
            edges.push(Edge { from: p.clone(), to: sec.id.clone(), ty: "contains".into(), source: "structure".into(), granularity: "doc".into(), hint: None });
        }
    }
    // 2. 引用解析
    let mut doc_index: HashMap<String, String> = HashMap::new();
    for d in docs {
        doc_index.insert(normalize_name(&d.name), d.id.clone());
        let base = d
            .path
            .trim_end_matches(['/', '\\'])
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or("")
            .to_string();
        let stem = base.strip_suffix(".md").unwrap_or(&base).to_string();
        doc_index.entry(normalize_name(&stem)).or_insert_with(|| d.id.clone());
    }
    let mut anchor_index: HashMap<String, String> = HashMap::new();
    for s in sections {
        if let Some(a) = &s.anchor {
            anchor_index.insert(a.clone(), s.id.clone());
        }
    }

    let mut unresolved: Vec<Ref> = Vec::new();
    for doc in docs {
        for r in &doc.refs {
            let target_doc = doc_index.get(&normalize_name(&r.doc)).cloned();
            let Some(target_doc) = target_doc else { continue };
            if target_doc == doc.id { continue; }
            if r.granularity == Granularity::Doc {
                edges.push(Edge { from: doc.id.clone(), to: target_doc.clone(), ty: "references".into(), source: "explicit".into(), granularity: "doc".into(), hint: None });
                continue;
            }
            match resolve_section(&target_doc, r, &anchor_index, sections) {
                Some(sec_id) => edges.push(Edge { from: doc.id.clone(), to: sec_id, ty: "references".into(), source: "explicit".into(), granularity: "section".into(), hint: r.hint.clone() }),
                None => {
                    edges.push(Edge { from: doc.id.clone(), to: target_doc.clone(), ty: "references".into(), source: "explicit".into(), granularity: "doc".into(), hint: r.hint.clone() });
                    unresolved.push(r.clone());
                }
            }
        }
    }
    // 去重（同 from/to/ty/granularity 保留带 hint）+ 排序
    let mut seen: HashMap<(String, String, String, String), usize> = HashMap::new();
    let mut out: Vec<Edge> = Vec::new();
    for e in edges {
        let key = (e.from.clone(), e.to.clone(), e.ty.clone(), e.granularity.clone());
        match seen.get(&key) {
            Some(&i) => {
                if e.hint.is_some() && out[i].hint.is_none() {
                    out[i].hint = e.hint;
                }
            }
            None => {
                seen.insert(key, out.len());
                out.push(e);
            }
        }
    }
    out.sort_by(|a, b| (&a.from, &a.to, &a.ty, &a.granularity).cmp(&(&b.from, &b.to, &b.ty, &b.granularity)));
    (out, unresolved)
}
