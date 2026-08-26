//! 辅助节降级（§8 aux 标记）+ 解析关联性1 回归（对照 Python `tests/test_parse.py`）。
//! aux 规则：节名剥编号后命中 变更记录/文档目的/附录/术语定义/关联文档/执行摘要/概述 → priority='aux'。

use spec_library::parse::{is_aux_section, parse_markdown};
use std::path::Path;

fn write_md(name: &str, md: &str) -> String {
    let dir = std::env::temp_dir().join("spec_library_parse_test");
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(name);
    std::fs::write(&p, md).unwrap();
    p.to_string_lossy().into_owned()
}

#[test]
fn aux_section_detection() {
    assert!(is_aux_section("变更记录"));
    assert!(is_aux_section("1. 变更记录"));
    assert!(is_aux_section("3.1 变更记录"));
    assert!(is_aux_section("2. 文档目的"));
    assert!(is_aux_section("附录 A"));
    assert!(is_aux_section("术语定义"));
    assert!(is_aux_section("5. 关联文档"));
    assert!(is_aux_section("执行摘要"));
    assert!(is_aux_section("1. 概述"));
    assert!(is_aux_section("1.3 模块概述")); // X概述
    assert!(!is_aux_section("3.1 K8s 资源限制"));
    assert!(!is_aux_section("架构设计"));
    assert!(!is_aux_section("1. 省电机制"));
}

#[test]
fn parse_marks_aux_priority() {
    let md = "# Doc\n\n## 变更记录\n\nv1 更新\n\n## 架构设计\n\n主体内容\n\n## 概述\n\n导读\n";
    let p = write_md("aux_test.md", md);
    let (doc, sections) = parse_markdown(Path::new(&p), 2, 0); // chunk_tokens=0 保留全树
    let _ = doc;
    let by_name: std::collections::HashMap<&str, &spec_library::model::Entry> = sections
        .iter()
        .map(|s| (s.name.as_str(), s))
        .collect();
    assert_eq!(
        by_name.get("变更记录").unwrap().priority.as_deref(),
        Some("aux"),
        "变更记录应标 aux"
    );
    assert_eq!(
        by_name.get("概述").unwrap().priority.as_deref(),
        Some("aux"),
        "概述应标 aux"
    );
    assert_eq!(
        by_name.get("架构设计").unwrap().priority,
        None,
        "实质节不应标 aux"
    );
    std::fs::remove_file(&p).ok();
}

#[test]
fn parse_assoc1_sibling_order_still_holds() {
    // 回归：关联性1 兄弟序不因 aux 改动破坏（对应 test_parse.py test_assoc1_sibling_order）
    let md = "# Doc\n\n## 1. A\n\ncontent a\n\n## 2. B\n\n## 3. C\n\n### 3.1 C1\n\ninside\n\n## 4. D\n";
    let p = write_md("assoc_test.md", md);
    let (doc, sections) = parse_markdown(Path::new(&p), 2, 0);
    let by: std::collections::HashMap<String, &spec_library::model::Entry> = sections
        .iter()
        .map(|s| (s.name.split(' ').nth(1).unwrap_or("").to_string(), s))
        .collect();
    let (a, b, c, d) = (by["A"], by["B"], by["C"], by["D"]);
    assert!(a.prev.is_none() && a.next.as_deref() == Some(b.id.as_str()));
    assert!(b.prev.as_deref() == Some(a.id.as_str()) && b.next.as_deref() == Some(c.id.as_str()));
    assert!(c.prev.as_deref() == Some(b.id.as_str()) && c.next.as_deref() == Some(d.id.as_str()));
    assert!(d.prev.as_deref() == Some(c.id.as_str()) && d.next.is_none());
    let c1 = by["C1"];
    assert!(c1.parent.as_deref() == Some(c.id.as_str()) && c1.prev.is_none() && c1.next.is_none());
    assert_eq!(a.level, 2);
    assert_eq!(c1.level, 3);
    assert_eq!(a.anchor.as_deref(), Some("1-A"));
    assert_eq!(a.parent.as_deref(), Some(doc.id.as_str()));
    std::fs::remove_file(&p).ok();
}
