//! 基线（Baseline）— Git 边界增量判定
//!
//! 基线以 Git 为边界：diff(工作区, 基线 commit) → 变更文件 → 检查 → 按唯一键
//! (ruleId + from + to) 区分新增/已知违规。存量违规 CI/PR 不阻断、画布展示为存量技术债。
//!
//! 对应技术设计 3.3 基线存储。MVP 骨架，实现随 M4 增量检查落地。

/// 基线存储路径（对应技术设计 1.4 数据文件：架构业务域内）
pub const BASELINE_DIR: &str = ".SpecCode/.architecture/baselines";

/// 基线快照（骨架）
#[derive(Debug, Clone)]
pub struct Baseline {
    /// 基线 commit id（Git 边界）
    pub commit: String,
    /// 已知违规键集合（ruleId + from + to）
    pub known_violations: Vec<String>,
}
