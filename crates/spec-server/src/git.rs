//! Git 边界助手 — 基线 commit / 变更文件
//!
//! M2 用 current_commit 记录基线 commit；changed_files（变更文件 → 违规的增量扫描映射）
//! 为 M4 预留。零新依赖（git CLI），非 git 仓库回退：is_repo=false → commit="no-git"。

use std::path::Path;
use std::process::Command;

/// 目录是否为 git 工作树
pub fn is_repo(dir: &Path) -> bool {
    Command::new("git")
        .arg("rev-parse")
        .arg("--is-inside-work-tree")
        .current_dir(dir)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// 当前 HEAD commit（非 git 仓库返回 None → 调用方回退 "no-git"）
pub fn current_commit(dir: &Path) -> Option<String> {
    if !is_repo(dir) {
        return None;
    }
    Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(dir)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
}

/// base 之后变更的文件（相对项目根的路径列表）；M4 增量扫描用
pub fn changed_files(dir: &Path, base: &str) -> Vec<String> {
    if !is_repo(dir) {
        return Vec::new();
    }
    let out = Command::new("git")
        .args(["diff", "--name-only", base])
        .current_dir(dir)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .unwrap_or_default();
    out.lines().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
}
