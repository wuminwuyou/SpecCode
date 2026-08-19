//! SpecCode 规约库（阶段二）——《SpecCode 规约库设计.md》
//! 独立于项目的规约存储/索引/共享层：文件系统 + SQLite 薄索引（壳）+ 两级图 + 三通道检索。

pub mod index;
pub mod install;
pub mod model;
pub mod parser;

pub use index::SpecIndex;
pub use install::{install, InstallResult, LockEntry, ProjectRefs, SpecRef};
pub use model::*;
