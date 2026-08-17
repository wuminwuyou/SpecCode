//! tree-sitter Java AST 提取器（扫描器统一优化里程碑 Phase 1）
//!
//! 用 tree-sitter 精确解析 Java 源码 → 结构化引用（JavaRefs）。
//! 相比正则（B3 版 extract_deps），tree-sitter：
//!   - 注释/字符串天然不在 AST 节点里，不误抓
//!   - 精确区分 extends / implements / 字段类型 / 方法调用 receiver
//!   - 泛型、嵌套类等结构正确处理
//!
//! **符号解析（simple → 全限定）留给消费方**：scan_lite 用全项目索引，
//! guard-validate 用 import 映射 / resolve_fqn。本提取器只产出原始结构。

use std::collections::HashSet;

use tree_sitter::{Node, Parser};

/// 类型引用：simple 名 + 若含 '.' 则 full（可直接用）
#[derive(Debug, Clone)]
pub struct TypeRef {
    pub simple: String,
    pub full: Option<String>,
}

/// 本文件声明的类型（消费方按文件名判断主类）
#[derive(Debug, Clone)]
pub struct TypeDecl {
    pub name: String,
}

/// Java 文件的结构化引用
#[derive(Debug, Clone, Default)]
pub struct JavaRefs {
    pub package: Option<String>,
    /// 全限定类名（通配 import 跳过）
    pub imports: Vec<String>,
    pub types: Vec<TypeDecl>,
    pub extends: Vec<TypeRef>,
    pub implements: Vec<TypeRef>,
    /// 文件所有类型引用（字段/局部变量/参数/返回类型等；extends/implements 基类重复——消费方去重）
    pub type_refs: Vec<TypeRef>,
    /// 方法调用 receiver（可靠子集：静态调用/类型 receiver；变量 receiver 由消费方过滤）
    pub calls: Vec<TypeRef>,
    /// 大写开头标识符（scan_lite 同包匹配用，去重）
    pub identifiers: Vec<String>,
}

fn text(node: &Node, src: &str) -> String {
    node.utf8_text(src.as_bytes()).unwrap_or("").to_string()
}

/// 类型节点 → TypeRef（generic_type 取基类；scoped 含 '.' 记 full；原始类型排除）
fn type_ref(node: &Node, src: &str) -> Option<TypeRef> {
    // 跳过原始类型节点（int/boolean/void 等，非类引用）
    if matches!(
        node.kind(),
        "integral_type" | "floating_point_type" | "boolean_type" | "void_type"
    ) {
        return None;
    }
    // 包裹节点（superclass：`extends` + 类型）取实际类型子节点
    let mut target = *node;
    if target.kind() == "superclass" {
        let mut cursor = target.walk();
        for c in target.named_children(&mut cursor) {
            target = c;
            break;
        }
    }
    let ty = if target.kind() == "generic_type" {
        let mut cursor = target.walk();
        let mut found = None;
        for c in target.named_children(&mut cursor) {
            if c.kind() == "type_identifier" || c.kind() == "scoped_type_identifier" {
                found = Some(c);
                break;
            }
        }
        found
    } else {
        Some(target)
    };
    let n = ty?;
    let t = text(&n, src);
    if t.is_empty() {
        return None;
    }
    if t.contains('.') {
        let simple = t.rsplit('.').next().unwrap_or(&t).to_string();
        Some(TypeRef {
            simple,
            full: Some(t),
        })
    } else {
        Some(TypeRef {
            simple: t,
            full: None,
        })
    }
}

fn walk(node: &Node, src: &str, out: &mut JavaRefs) {
    // 通用类型引用：所有 type 节点（字段/局部变量/参数/返回类型等；
    // extends/implements 基类重复无害，消费方 seen 去重）
    if matches!(
        node.kind(),
        "type_identifier" | "scoped_type_identifier" | "generic_type"
    ) && node.parent().map(|p| p.kind()) != Some("package_declaration")
    {
        if let Some(t) = type_ref(node, src) {
            out.type_refs.push(t);
        }
        if node.kind() == "scoped_type_identifier" {
            return; // 只收集最外层（完整 FQN），不递归内层（避免包前缀被误抓）
        }
    }
    match node.kind() {
        "package_declaration" => {
            // 无 fields：取第一个 named child（scoped_identifier / identifier）文本
            let mut cursor = node.walk();
            for c in node.named_children(&mut cursor) {
                out.package = Some(text(&c, src));
                break;
            }
        }
        "import_declaration" => {
            // 无 fields：从完整文本解析 import [static] <target> [.*]
            let full = text(node, src);
            let target = full.trim_start_matches("import").trim();
            if target.is_empty() || target.starts_with("static ") || target.contains('*') {
                return;
            }
            out.imports.push(target.trim_end_matches(';').trim().to_string());
        }
        "class_declaration" | "interface_declaration" | "enum_declaration" | "record_declaration" => {
            if let Some(name) = node.child_by_field_name("name") {
                out.types.push(TypeDecl {
                    name: text(&name, src),
                });
            }
            // class/enum/record：superclass（extends）+ interfaces（implements）
            if let Some(sc) = node.child_by_field_name("superclass") {
                if let Some(t) = type_ref(&sc, src) {
                    out.extends.push(t);
                }
            }
            if let Some(ifs) = node.child_by_field_name("interfaces") {
                // super_interfaces → type_list → [I1, I2]
                let mut cursor = ifs.walk();
                for child in ifs.named_children(&mut cursor) {
                    if child.kind() == "type_list" {
                        let mut sub = child.walk();
                        for t in child.named_children(&mut sub) {
                            if let Some(r) = type_ref(&t, src) {
                                out.implements.push(r);
                            }
                        }
                    } else if let Some(r) = type_ref(&child, src) {
                        out.implements.push(r);
                    }
                }
            }
            // interface：extends_interfaces 子节点（interface extends 接口列表）
            if node.kind() == "interface_declaration" {
                let mut cursor = node.walk();
                for child in node.named_children(&mut cursor) {
                    if child.kind() == "extends_interfaces" {
                        let mut sub = child.walk();
                        for iface in child.named_children(&mut sub) {
                            if let Some(t) = type_ref(&iface, src) {
                                out.extends.push(t);
                            }
                        }
                    }
                }
            }
        }
        "method_invocation" => {
            // object field = receiver（如 Type.method() 的 Type；foo.bar() 的 foo）
            if let Some(obj) = node.child_by_field_name("object") {
                if let Some(t) = type_ref(&obj, src) {
                    out.calls.push(t);
                }
            }
        }
        _ => {}
    }
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        walk(&child, src, out);
    }
}

/// 收集大写开头标识符（类名引用的近似，scan_lite 同包匹配用）
fn collect_identifiers(node: &Node, src: &str, out: &mut HashSet<String>) {
    if node.child_count() == 0 {
        let t = text(node, src);
        if !t.is_empty()
            && !t.contains('.')
            && t.chars().next().map(|c| c.is_ascii_uppercase()).unwrap_or(false)
            && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            out.insert(t);
        }
    }
    let mut cursor = node.walk();
    for c in node.named_children(&mut cursor) {
        collect_identifiers(&c, src, out);
    }
}

/// 解析 Java 源码 → 结构化引用
pub fn parse_java(source: &str) -> JavaRefs {
    let mut out = JavaRefs::default();
    let language: tree_sitter::Language = tree_sitter_java::LANGUAGE.into();
    let mut parser = Parser::new();
    if parser.set_language(&language).is_err() {
        return out;
    }
    let Some(tree) = parser.parse(source, None) else {
        return out;
    };
    let root = tree.root_node();
    walk(&root, source, &mut out);
    let mut ids = HashSet::new();
    collect_identifiers(&root, source, &mut ids);
    out.identifiers = ids.into_iter().collect();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic_package_import_type() {
        let refs = parse_java(
            "package com.demo.domain;\nimport com.demo.application.App;\npublic class Service {}\n",
        );
        assert_eq!(refs.package.as_deref(), Some("com.demo.domain"));
        assert_eq!(refs.imports, vec!["com.demo.application.App"]);
        assert_eq!(refs.types.len(), 1);
        assert_eq!(refs.types[0].name, "Service");
    }

    #[test]
    fn extends_and_implements() {
        let refs = parse_java(
            "package com.demo.domain;\npublic class A extends com.demo.application.Base implements I1, I2 {}\n",
        );
        assert_eq!(refs.extends.len(), 1);
        assert_eq!(refs.extends[0].simple, "Base");
        assert_eq!(refs.extends[0].full.as_deref(), Some("com.demo.application.Base"));
        assert_eq!(refs.implements.len(), 2);
        assert_eq!(refs.implements[0].simple, "I1");
        assert_eq!(refs.implements[1].simple, "I2");
    }

    #[test]
    fn type_refs_collected() {
        let refs = parse_java(
            "package com.demo.domain;\npublic class A { private com.demo.application.App app; private List<String> names; private int count; public void f() { com.demo.application.App a = null; } }\n",
        );
        let simples: Vec<&str> = refs.type_refs.iter().map(|t| t.simple.as_str()).collect();
        assert!(simples.contains(&"App"), "字段+局部变量类型含 App，实际 {:?}", simples);
        assert!(simples.contains(&"List"), "泛型取基类 List，实际 {:?}", simples);
        assert!(simples.contains(&"String"), "泛型参数 String 也收集（消费方过滤），实际 {:?}", simples);
        assert!(!simples.contains(&"int"), "原始类型应排除 int，实际 {:?}", simples);
    }

    #[test]
    fn calls_receiver() {
        let refs = parse_java(
            "package com.demo.domain;\npublic class A { public void f() { RateLimitService.check(); someVar.run(); } }\n",
        );
        let simples: Vec<&str> = refs.calls.iter().map(|t| t.simple.as_str()).collect();
        assert!(simples.contains(&"RateLimitService"), "静态调用 receiver，实际 {:?}", simples);
        assert!(simples.contains(&"someVar"), "变量 receiver 也收集（消费方过滤），实际 {:?}", simples);
    }

    #[test]
    fn comments_and_strings_not_extracted() {
        let refs = parse_java(
            "package com.demo.domain;\n// extends com.demo.application.Base (comment)\n/* implements com.demo.application.I (block) */\nString s = \"extends com.demo.application.X\";\npublic class A {}\n",
        );
        assert!(refs.extends.is_empty(), "注释/字符串中的 extends 不应被抓，实际 {:?}", refs.extends);
        assert!(refs.implements.is_empty(), "注释中的 implements 不应被抓");
    }

    #[test]
    fn wildcard_import_skipped() {
        let refs = parse_java("package com.demo.domain;\nimport com.demo.application.*;\npublic class A {}\n");
        assert!(refs.imports.is_empty(), "通配 import 应跳过，实际 {:?}", refs.imports);
    }
}
