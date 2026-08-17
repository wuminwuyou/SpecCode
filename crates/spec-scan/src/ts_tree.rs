//! tree-sitter TypeScript AST 提取器（多语言 AST 里程碑 Phase 1）
//!
//! 参照 java_tree.rs 模式：AST 精确提取（注释/字符串天然排除）→ 结构化引用。
//! 依赖目标（相对路径）由消费方 resolver 解析（resolve_ts_import 已回流）。

use tree_sitter::{Node, Parser};

pub use crate::java_tree::{TypeDecl, TypeRef};

/// TS/TSX 文件的结构化引用
#[derive(Debug, Clone, Default)]
pub struct TsRefs {
    /// import 目标（from 路径，去引号：`./x` / `pkg`）
    pub imports: Vec<String>,
    /// class/interface 名
    pub types: Vec<TypeDecl>,
    /// extends 子句的类型
    pub extends: Vec<TypeRef>,
    /// implements 子句的类型
    pub implements: Vec<TypeRef>,
    /// 调用（function 字段）
    pub calls: Vec<TypeRef>,
}

fn text(node: &Node, src: &str) -> String {
    node.utf8_text(src.as_bytes()).unwrap_or("").to_string()
}

fn type_ref(node: &Node, src: &str) -> Option<TypeRef> {
    let t = text(node, src);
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

fn walk(node: &Node, src: &str, out: &mut TsRefs) {
    match node.kind() {
        "import_statement" => {
            // source 字段 = from 路径（'./x' / 'pkg'），去引号
            if let Some(s) = node.child_by_field_name("source") {
                let p = text(&s, src);
                out.imports.push(p.trim_matches(['\'', '"']).to_string());
            }
        }
        "class_declaration" => {
            if let Some(name) = node.child_by_field_name("name") {
                out.types.push(TypeDecl {
                    name: text(&name, src),
                });
            }
            // class_heritage 子节点：extends_clause / implements_clause
            let mut cursor = node.walk();
            for child in node.named_children(&mut cursor) {
                if child.kind() == "class_heritage" {
                    let mut sub = child.walk();
                    for h in child.named_children(&mut sub) {
                        if h.kind() == "extends_clause" {
                            if let Some(v) = h.child_by_field_name("value") {
                                if let Some(r) = type_ref(&v, src) {
                                    out.extends.push(r);
                                }
                            }
                        } else if h.kind() == "implements_clause" {
                            let mut sub2 = h.walk();
                            for t in h.named_children(&mut sub2) {
                                if let Some(r) = type_ref(&t, src) {
                                    out.implements.push(r);
                                }
                            }
                        }
                    }
                }
            }
        }
        "interface_declaration" => {
            if let Some(name) = node.child_by_field_name("name") {
                out.types.push(TypeDecl {
                    name: text(&name, src),
                });
            }
            // interface extends：extends_type_clause 子节点
            let mut cursor = node.walk();
            for child in node.named_children(&mut cursor) {
                if child.kind() == "extends_type_clause" {
                    let mut sub = child.walk();
                    for t in child.named_children(&mut sub) {
                        if let Some(r) = type_ref(&t, src) {
                            out.extends.push(r);
                        }
                    }
                }
            }
        }
        "call_expression" => {
            if let Some(f) = node.child_by_field_name("function") {
                if let Some(r) = type_ref(&f, src) {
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

/// 解析 TS/TSX 源码 → 结构化引用
pub fn parse_ts(source: &str) -> TsRefs {
    let mut out = TsRefs::default();
    let language: tree_sitter::Language = tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into();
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
    fn imports() {
        let refs = parse_ts(
            "import { Canvas } from './canvas/Canvas';\nimport React from 'react';\nimport './index.css';\n",
        );
        assert_eq!(refs.imports.len(), 3, "imports: {:?}", refs.imports);
        assert_eq!(refs.imports[0], "./canvas/Canvas");
        assert_eq!(refs.imports[1], "react");
        assert_eq!(refs.imports[2], "./index.css");
    }

    #[test]
    fn class_and_interface() {
        let refs = parse_ts(
            "class CurvedEdge extends BaseEdge implements Edge {}\ninterface Props extends BaseProps {}\n",
        );
        let names: Vec<&str> = refs.types.iter().map(|t| t.name.as_str()).collect();
        assert!(names.contains(&"CurvedEdge"));
        assert!(names.contains(&"Props"));
        assert!(refs.extends.iter().any(|e| e.simple == "BaseEdge"), "extends: {:?}", refs.extends);
        assert!(refs.implements.iter().any(|e| e.simple == "Edge"), "implements: {:?}", refs.implements);
    }

    #[test]
    fn calls() {
        let refs = parse_ts(
            "import { fetchLayout } from './api';\nexport function App() { const data = fetchLayout(); data.map(x => x.id); }\n",
        );
        assert!(refs.imports.iter().any(|i| i == "./api"));
        let calls: Vec<&str> = refs.calls.iter().map(|t| t.simple.as_str()).collect();
        assert!(calls.contains(&"fetchLayout"), "calls: {:?}", calls);
    }

    #[test]
    fn comments_excluded() {
        let refs = parse_ts(
            "// import { X } from './hidden';\n/* import Y from './block' */\nimport { Real } from './real';\n",
        );
        assert_eq!(refs.imports.len(), 1, "注释中的 import 不应被抓: {:?}", refs.imports);
        assert_eq!(refs.imports[0], "./real");
    }
}
