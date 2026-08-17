//! spec-server — 服务层 App Server（库入口）
//!
//! 布局引擎（LayoutEngine）作为库导出，供 bin（gen-arch / gen-arch-llm）复用：
//! architecture.yaml → layout.yaml 的翻译统一走服务层实现，避免 bin 重复实现。

pub mod eval;
pub mod layout;
pub mod teach;
