//! spec-scan — 内核·基础设施：AST 扫描（tree-sitter 适配器）
//!
//! 源码 → FileDependency[]。外部能力（AST 解析）通过适配器接入，满足依赖反转（技术设计 1.1）。
//! 对应技术设计 1.2 内核层「AST 扫描」。

use serde::Serialize;

/// 单个源文件信息
#[derive(Debug, Clone, Serialize)]
pub struct FileInfo {
    pub path: String,
    /// 语言（java/ts/...）
    pub language: String,
}

/// 文件级依赖（from → to）
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct FileDependency {
    pub from: String,
    pub to: String,
}

/// 扫描结果（供 spec-algo 消费）
#[derive(Debug, Clone)]
pub struct ScanResult {
    pub files: Vec<FileInfo>,
    pub dependencies: Vec<FileDependency>,
    /// 外部依赖被筛除计数（v0.54 机制，骨架先行，实现随 M1 落地）
    pub external_filtered: usize,
}

/// 扫描适配器接口（依赖反转：实现由具体语言 grammar 提供）
pub trait Scanner {
    /// 扫描源码根，产出文件级依赖
    fn scan(&self, source_root: &str) -> anyhow::Result<ScanResult>;
}

pub mod java_tree;
pub mod rust_tree;
pub mod scan;
pub mod ts_tree;
