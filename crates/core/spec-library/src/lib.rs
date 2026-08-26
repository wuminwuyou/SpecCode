//! spec-library：规约库建库（对应建库方案契约，2026-08-22 从零重建）。
//!
//! 管线：discover → parse_markdown（切分+关联性1）→ classify（六维）→ discover_edges（关联性2+hint）
//!       → build_index（library.db + FTS5 + build_hash）→ report.md。
//! 规约库本体 = git 仓库文件（真源）；library.db 是派生索引（git 跟踪，可确定性重建）。

pub mod build;
pub mod classify;
pub mod cluster;
pub mod config;
pub mod edges;
pub mod index;
pub mod metrics;
pub mod model;
pub mod overview;
pub mod parse;
pub mod retrieve;
pub mod stage0;
pub mod text;
pub mod thesaurus;
pub mod v6;
pub mod vocab;
