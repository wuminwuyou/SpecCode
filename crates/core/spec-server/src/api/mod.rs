//! API 路由模块（对应技术设计 1.2 服务层 API）

use std::path::{Path, PathBuf};

use serde::Deserialize;

pub mod reverse;
pub mod check;
pub mod guard;
pub mod arch;
pub mod file;
pub mod layout;
pub mod baseline;
pub mod exemptions;
pub mod projects;
pub mod tree;
pub mod harness;
pub mod spec_library;

/// 公共查询参数：arch_path（项目切换，M3 D 决策）——缺省用默认项目；project=项目文件夹（无架构项目用）
#[derive(Deserialize)]
pub struct SpecParams {
    #[serde(default)]
    pub arch_path: Option<String>,
    #[serde(default)]
    pub project: Option<String>,
}

/// project 参数 → 项目文件夹（相对 ArchitectPilot 根或绝对）；无 project 返回 None
pub fn project_dir_from(project: Option<&str>) -> Option<PathBuf> {
    let root = root();
    project
        .filter(|s| !s.is_empty())
        .map(|s| {
            let p = Path::new(s);
            if p.is_absolute() {
                p.to_path_buf()
            } else {
                root.join(s)
            }
        })
}

/// ArchitectPilot 根（crate 位于 ArchitectPilot/SpecCode/crates/core/spec-server → nth(4)）
pub fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(4)
        .unwrap()
        .to_path_buf()
}

/// 默认架构规约（dogfooding：SpecCode 管理自己架构；M2 校验输入）
pub fn default_arch() -> PathBuf {
    root().join("SpecCode/.speccode/.architecture/architecture.yaml")
}

/// 默认布局（外壳渲染输入）
pub fn default_layout() -> PathBuf {
    root().join("SpecCode/.speccode/.architecture/layout.yaml")
}

/// 解析 arch_path（query/body 参数覆盖默认）——项目切换支持（M3 D 决策）
pub fn resolve_arch_path(arch_path: Option<String>) -> PathBuf {
    match arch_path {
        Some(p) if !p.is_empty() => PathBuf::from(p),
        _ => default_arch(),
    }
}

/// 项目根目录（由 architecture.yaml 路径推导：<project>/.speccode/.architecture/architecture.yaml）
pub fn project_dir_of(arch_path: &Path) -> PathBuf {
    arch_path
        .parent()                    // .architecture
        .and_then(|p| p.parent())    // .speccode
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
