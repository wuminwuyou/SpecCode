//! 节点解析器（壳提取，确定性，零 LLM）——《规约库设计》§5.4
//! 从规约文件提取"壳"（ID/强度/优先级/摘要），核（正文）保留原文。

pub mod markdown;

use anyhow::{anyhow, Result};

use crate::model::SpecNode;

/// 解析规约文件 → 文档节点 + 子条目节点（壳）
/// 返回 (文档节点, 子节点列表)
pub fn parse_file(dimension: &str, path: &str, content: &str) -> Result<(SpecNode, Vec<SpecNode>)> {
    let ext = path
        .split('.')
        .next_back()
        .unwrap_or("")
        .to_lowercase();
    match ext.as_str() {
        "md" | "markdown" => markdown::parse(dimension, path, content),
        "yaml" | "yml" => parse_yaml(dimension, path, content),
        _ => {
            // 未知格式：至少产出文档节点（T0 原始文档）
            let name = file_stem(path);
            Ok((SpecNode::document(dimension, &name, path), vec![]))
        }
    }
}

/// 结构化 YAML 规约（modules.yaml / interfaces.yaml / tech-rules.yaml）
/// 条目：`- id: ARCH-001\n  name: ...\n  description: ...`
fn parse_yaml(dimension: &str, path: &str, content: &str) -> Result<(SpecNode, Vec<SpecNode>)> {
    let name = file_stem(path);
    let doc = SpecNode::document(dimension, &name, path);
    let mut children = Vec::new();
    // 顶层 sequence 或 map 下的 sequence
    let root: serde_yaml::Value = serde_yaml::from_str(content)
        .map_err(|e| anyhow!("YAML 解析失败 {}: {}", path, e))?;
    let seqs = match &root {
        serde_yaml::Value::Sequence(s) => Some(s.clone()),
        serde_yaml::Value::Mapping(m) => m
            .get(serde_yaml::Value::String("items".into()))
            .and_then(|v| v.as_sequence())
            .cloned(),
        _ => None,
    };
    if let Some(items) = seqs {
        for (i, it) in items.iter().enumerate() {
            let id = it
                .get("id")
                .and_then(|v| v.as_str())
                .unwrap_or(&format!("{}-{:03}", dimension, i + 1))
                .to_string();
            let name = it
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or(&id)
                .to_string();
            let strength = it
                .get("strength")
                .and_then(|v| v.as_str())
                .map(String::from);
            let priority = it
                .get("priority")
                .and_then(|v| v.as_str())
                .map(String::from);
            let summary = it
                .get("description")
                .or_else(|| it.get("summary"))
                .and_then(|v| v.as_str())
                .map(|s| truncate(s, 200))
                .map(String::from);
            let status = it
                .get("status")
                .and_then(|v| v.as_str())
                .map(String::from);
            children.push(SpecNode {
                id,
                kind: "item".into(),
                dimension: dimension.into(),
                name,
                path: path.into(),
                parent: Some(doc.id.clone()),
                spec_type: None,
                strength,
                priority,
                summary,
                status,
            });
        }
    }
    Ok((doc, children))
}

pub fn file_stem(path: &str) -> String {
    std::path::Path::new(path)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_string())
}

fn truncate(s: &str, n: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= n {
        s.to_string()
    } else {
        chars[..n].iter().collect::<String>() + "…"
    }
}
