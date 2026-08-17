//! tree-sitter Rust AST 提取器（多语言 AST 里程碑 Phase 1）
//!
//! 参照 java_tree.rs 模式：AST 精确提取（注释/字符串天然排除）→ 结构化引用。
//! 符号解析（crate/模块路径 → 对象）留给消费方（scan_lite / extract_deps）。

use tree_sitter::{Node, Parser};

pub use crate::java_tree::{TypeDecl, TypeRef};

/// Rust 文件的结构化引用
#[derive(Debug, Clone, Default)]
pub struct RustRefs {
    /// use 路径（完整，如 `crate::x::y` / `spec_llm::z` / `a::{b,c}`——消费方取首段）
    pub uses: Vec<String>,
    /// mod 声明名（mod foo; / mod foo {}）
    pub mods: Vec<String>,
    /// struct/enum/trait 名
    pub types: Vec<TypeDecl>,
    /// 类型/路径引用（impl 的 trait/type）
    pub type_refs: Vec<TypeRef>,
    /// 调用路径（scoped_identifier / field_expression 等）
    pub calls: Vec<TypeRef>,
}

fn text(node: &Node, src: &str) -> String {
    node.utf8_text(src.as_bytes()).unwrap_or("").to_string()
}

/// Rust 路径/类型引用 → TypeRef（`::` 分隔记 full，simple = 末段）
fn path_ref(node: &Node, src: &str) -> Option<TypeRef> {
    let t = text(node, src);
    if t.is_empty() {
        return None;
    }
    if t.contains("::") {
        let simple = t.rsplit("::").next().unwrap_or(&t).to_string();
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

fn walk(node: &Node, src: &str, out: &mut RustRefs) {
    match node.kind() {
        "use_declaration" => {
            // 全文解析（去掉 use / 分号）：`use crate::x::y` / `use a::{b,c}`
            let full = text(node, src);
            let path = full
                .trim_start_matches("use")
                .trim()
                .trim_end_matches(';')
                .trim();
            if !path.is_empty() && path != "use" {
                out.uses.push(path.to_string());
            }
        }
        "mod_item" => {
            if let Some(name) = node.child_by_field_name("name") {
                out.mods.push(text(&name, src));
            }
        }
        "struct_item" | "enum_item" | "trait_item" => {
            if let Some(name) = node.child_by_field_name("name") {
                out.types.push(TypeDecl {
                    name: text(&name, src),
                });
            }
        }
        "impl_item" => {
            // impl Trait for Type / impl Type
            if let Some(t) = node.child_by_field_name("trait") {
                if let Some(r) = path_ref(&t, src) {
                    out.type_refs.push(r);
                }
            }
            if let Some(t) = node.child_by_field_name("type") {
                if let Some(r) = path_ref(&t, src) {
                    out.type_refs.push(r);
                }
            }
        }
        "call_expression" => {
            if let Some(f) = node.child_by_field_name("function") {
                if let Some(r) = path_ref(&f, src) {
                    out.calls.push(r);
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

/// 解析 Rust 源码 → 结构化引用
pub fn parse_rust(source: &str) -> RustRefs {
    let mut out = RustRefs::default();
    let language: tree_sitter::Language = tree_sitter_rust::LANGUAGE.into();
    let mut parser = Parser::new();
    if parser.set_language(&language).is_err() {
        return out;
    }
    let Some(tree) = parser.parse(source, None) else {
        return out;
    };
    let root = tree.root_node();
    walk(&root, source, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn use_statements() {
        let refs = parse_rust(
            "use crate::spec_domain::arch::ArchModel;\nuse spec_llm::DeepSeekClient;\nuse std::collections::{HashMap, HashSet};\n",
        );
        assert_eq!(refs.uses.len(), 3, "uses: {:?}", refs.uses);
        assert!(refs.uses[0].starts_with("crate::"));
        assert!(refs.uses[1].starts_with("spec_llm"));
        assert!(refs.uses[2].starts_with("std::collections"));
    }

    #[test]
    fn mods_and_types() {
        let refs = parse_rust(
            "mod lib;\nmod engine {}\npub struct ArchModel {}\npub enum RuleType {}\npub trait Scanner {}\n",
        );
        assert_eq!(refs.mods, vec!["lib", "engine"]);
        let names: Vec<&str> = refs.types.iter().map(|t| t.name.as_str()).collect();
        assert!(names.contains(&"ArchModel"));
        assert!(names.contains(&"RuleType"));
        assert!(names.contains(&"Scanner"));
    }

    #[test]
    fn impl_and_calls() {
        let refs = parse_rust(
            "impl LlmClient for DeepSeekClient {}\npub fn f() { spec_llm::client::new(); Foo::run(); bar(); }\n",
        );
        let impls: Vec<&str> = refs.type_refs.iter().map(|t| t.simple.as_str()).collect();
        assert!(impls.contains(&"LlmClient"), "impl trait: {:?}", impls);
        assert!(impls.contains(&"DeepSeekClient"));
        let calls: Vec<&str> = refs.calls.iter().map(|t| t.simple.as_str()).collect();
        assert!(calls.contains(&"new") || calls.contains(&"run"), "calls: {:?}", calls);
    }

    #[test]
    fn comments_excluded() {
        let refs = parse_rust(
            "// use crate::hidden::X\n/* use spec_llm::Hidden */\nuse spec_llm::Real;\n",
        );
        assert_eq!(refs.uses.len(), 1, "注释中的 use 不应被抓: {:?}", refs.uses);
        assert!(refs.uses[0].starts_with("spec_llm"));
    }
}
