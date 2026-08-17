//! API 路由模块（对应技术设计 1.2 服务层 API）

use std::path::{Path, PathBuf};

pub mod reverse;
pub mod check;
pub mod guard;
pub mod spec;
pub mod layout;
pub mod baseline;

/// ArchitectPilot 根（crate 位于 ArchitectPilot/SpecCode/crates/spec-server）
pub fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .unwrap()
        .to_path_buf()
}

/// 默认架构规约（M2 校验输入；测试项目 MVP 固定 UnibridgeBackend）
pub fn default_arch() -> PathBuf {
    root().join("test/UnibridgeBackend/.SpecCode/.architecture/architecture.yaml")
}

/// 默认布局（外壳渲染输入）
pub fn default_layout() -> PathBuf {
    root().join("test/UnibridgeBackend/.SpecCode/.architecture/layout.yaml")
}

/// 项目根目录（由 architecture.yaml 路径推导：<project>/.SpecCode/.architecture/architecture.yaml）
pub fn project_dir_of(arch_path: &Path) -> PathBuf {
    arch_path
        .parent()                    // .architecture
        .and_then(|p| p.parent())    // .SpecCode
        .and_then(|p| p.parent())    // <project>
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| root().join("test"))
}

/// 项目 id（目录名，如 UnibridgeBackend）
pub fn project_id_of(arch_path: &Path) -> String {
    project_dir_of(arch_path)
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "project".to_string())
}

/// 基线文件路径：<arch 目录>/baselines/baseline-<projectId>.json
pub fn default_baseline_for(arch_path: &Path, project_id: &str) -> PathBuf {
    let dir = arch_path
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| {
            default_arch()
                .parent()
                .map(|p| p.to_path_buf())
                .unwrap_or_else(|| root())
        });
    dir.join(format!("baselines/baseline-{}.json", project_id))
}
