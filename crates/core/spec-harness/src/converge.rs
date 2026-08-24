//! A4 converge（写后 gap 分析，确定性简化版）。

use crate::event::{Event, Report};

/// 从规约卡片/计划提取关键词（去停用词 + 去长度<2）。
fn extract_keywords(text: &str) -> Vec<String> {
    use spec_library::text::stopwords;
    let sw = stopwords();
    spec_library::text::tokenize(text, true)
        .into_iter()
        .filter(|t| t.chars().count() >= 2 && !sw.contains(t.as_str()))
        .collect::<Vec<_>>()
}

/// A4：写后 gap——written 内容覆盖了哪些教规约的关键词。返回 (covered_spec_keywords, missing)。
/// 简化确定性版：把全部教卡片拼接 → 提取关键词 → 检查每个关键词是否出现在任何 written 内容里。
pub fn converge(report: &Report) -> (Vec<String>, Vec<String>) {
    let mut teach_text = String::new();
    for e in &report.events {
        if let Event::Teach { specs, .. } = e {
            teach_text.push_str(&specs.join(" "));
        }
        if let Event::Plan { content } = e {
            teach_text.push(' ');
            teach_text.push_str(content);
        }
    }
    let written_all: String = report
        .written_files
        .iter()
        .map(|(_, c)| c.clone())
        .collect::<Vec<_>>()
        .join(" ");
    let keywords = extract_keywords(&teach_text);
    let mut covered = Vec::new();
    let mut missing = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for kw in keywords {
        if seen.insert(kw.clone()) {
            if written_all.contains(&kw) {
                covered.push(kw);
            } else {
                missing.push(kw);
            }
        }
    }
    (covered, missing)
}
