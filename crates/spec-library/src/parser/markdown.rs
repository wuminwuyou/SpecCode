//! Markdown 语义规约解析器（壳提取）——《规约库设计》§5.4
//! 参考 OpenSpec：命名 header 当主键（`### Requirement: <名>`）+ frontmatter 壳 + GWT 场景骨架。
//! 文档节点 = 维护单位；条目节点（Requirement/Feature 等）= 检索/关系单位。

use anyhow::Result;

use crate::model::SpecNode;
use crate::parser::file_stem;

/// 从 Markdown 提取强度词（RFC 2119）
fn strength_of(text: &str) -> Option<String> {
    let up = text.to_uppercase();
    if up.contains("MUST NOT") || up.contains("SHALL NOT") {
        Some("MUST-NOT".into())
    } else if up.contains("MUST") || up.contains("SHALL") {
        Some("MUST".into())
    } else if up.contains("SHOULD") {
        Some("SHOULD".into())
    } else if up.contains("MAY") {
        Some("MAY".into())
    } else {
        None
    }
}

/// 提取 frontmatter（--- key: value ---）
fn frontmatter(content: &str) -> (serde_yaml::Value, &str) {
    if let Some(rest) = content.strip_prefix("---") {
        if let Some(end) = rest.find("\n---") {
            let fm = &rest[..end];
            let body = &rest[end + 4..];
            if let Ok(v) = serde_yaml::from_str::<serde_yaml::Value>(fm) {
                return (v, body);
            }
        }
    }
    (serde_yaml::Value::Null, content)
}

/// 解析 Markdown → (文档节点, 子条目节点)
pub fn parse(dimension: &str, path: &str, content: &str) -> Result<(SpecNode, Vec<SpecNode>)> {
    let (fm, body) = frontmatter(content);
    let name = fm
        .get("name")
        .and_then(|v| v.as_str())
        .map(String::from)
        .unwrap_or_else(|| file_stem(path));
    let doc_id = fm
        .get("id")
        .and_then(|v| v.as_str())
        .map(String::from)
        .unwrap_or_else(|| format!("doc:{dimension}:{}", crate::model::slug(&name)));
    let doc_status = fm
        .get("status")
        .and_then(|v| v.as_str())
        .map(String::from);
    let spec_type = fm
        .get("type")
        .and_then(|v| v.as_str())
        .map(String::from);

    let mut doc = SpecNode::document(dimension, &name, path);
    doc.id = doc_id;
    doc.status = doc_status;
    doc.spec_type = spec_type.clone();

    // 提取子条目：命名 header 当主键（OpenSpec 模式）
    let mut children = Vec::new();
    let mut idx = 0;
    let mut current_requirement: Option<SpecNode> = None;
    for line in body.lines() {
        let trimmed = line.trim();
        // `### Requirement: <名>` → 新条目；`#### Scenario: <名>` / `- **WHEN**...` → 补场景到摘要
        if let Some(rest) = trimmed.strip_prefix("### Requirement:") {
            if let Some(c) = current_requirement.take() {
                children.push(c);
            }
            idx += 1;
            let req_name = rest.trim().to_string();
            let id = format!("{dimension}:{}:REQ-{idx:03}", crate::model::slug(&req_name));
            current_requirement = Some(SpecNode {
                id,
                kind: "requirement".into(),
                dimension: dimension.into(),
                name: req_name,
                path: path.into(),
                parent: Some(doc.id.clone()),
                spec_type: spec_type.clone(),
                strength: None,
                priority: fm
                    .get("priority")
                    .and_then(|v| v.as_str())
                    .map(String::from),
                summary: None,
                status: None,
            });
        } else if let Some(rest) = trimmed.strip_prefix("### Feature:") {
            if let Some(c) = current_requirement.take() {
                children.push(c);
            }
            idx += 1;
            current_requirement = Some(SpecNode {
                id: format!("{dimension}:{}:FEAT-{idx:03}", crate::model::slug(rest.trim())),
                kind: "feature".into(),
                dimension: dimension.into(),
                name: rest.trim().to_string(),
                path: path.into(),
                parent: Some(doc.id.clone()),
                spec_type: spec_type.clone(),
                strength: None,
                priority: None,
                summary: None,
                status: None,
            });
        } else if let Some(c) = &mut current_requirement {
            // 填充当前条目的摘要/强度
            if c.summary.is_none() {
                let first = trimmed
                    .chars()
                    .filter(|ch| !ch.is_whitespace())
                    .take(3)
                    .collect::<String>();
                if !first.is_empty() && !first.starts_with("#") && !first.starts_with("-") {
                    let s = truncate(trimmed, 150);
                    c.summary = Some(s);
                }
            }
            if c.strength.is_none() {
                c.strength = strength_of(trimmed);
            }
        }
    }
    if let Some(c) = current_requirement.take() {
        children.push(c);
    }

    // 文档摘要：取正文第一段非空文字
    if doc.summary.is_none() {
        for line in body.lines() {
            let t = line.trim();
            if !t.is_empty() && !t.starts_with('#') && !t.starts_with('-') && t.len() > 4 {
                doc.summary = Some(truncate(t, 200));
                break;
            }
        }
    }

    Ok((doc, children))
}

fn truncate(s: &str, n: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= n {
        s.to_string()
    } else {
        chars[..n].iter().collect::<String>() + "…"
    }
}
