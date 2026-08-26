//! 配置：HarnessConfig + ExemptMode（豁免审批模式）。
//! 对应技术设计阶段2-6 的 Agent 运行时配置；ExemptMode::Ask 供交互外壳（TUI/前端）注入审批回调。

use std::sync::Arc;

/// 豁免审批模式（MVP D3：agent 不能自豁免，架构师决定）。
/// - Prompt：headless CLI，stdin 问架构师 y/n
/// - Approve / Reject：测试/自动化
/// - Ask：交互外壳注入的架构师审批回调（TUI 弹窗等），返回 true=批准
#[derive(Clone)]
pub enum ExemptMode {
    Prompt,
    Approve,
    Reject,
    Ask(Arc<dyn Fn(&str, &str) -> bool + Send + Sync>),
}

impl std::fmt::Debug for ExemptMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ExemptMode::Prompt => write!(f, "ExemptMode::Prompt"),
            ExemptMode::Approve => write!(f, "ExemptMode::Approve"),
            ExemptMode::Reject => write!(f, "ExemptMode::Reject"),
            ExemptMode::Ask(_) => write!(f, "ExemptMode::Ask(<callback>)"),
        }
    }
}

/// Agent 运行时配置。
#[derive(Debug, Clone)]
pub struct HarnessConfig {
    pub max_turns: usize,
    pub library_path: Option<String>,
    pub arch_path: Option<String>,
    pub max_teach: usize,
    pub dry_run: bool,          // true = 不实际写磁盘（测试用）
    pub project_root: Option<String>, // 写路径防逃逸（工具自约束）
    pub knowledge_threshold: usize,  // 计划门禁：制定 plan 前累计知识命中阈值（教 + query 工具）
    pub require_plan: bool,    // 计划门禁：write 前置 plan 硬门禁（未 plan_accepted 就 write → 拦）
    pub research_required: bool, // 计划门禁：plan 要求 ≥1 次主动检索（query/read 工具调用），防靠壳幻觉
    pub stage0: bool,            // 阶段 0：任务意图拆解 + 方向指导（微模型，需 GLM key；corrected_task 硬信号）
    pub exempt_mode: ExemptMode,     // 豁免审批模式（MVP D3：agent 不能自豁免，架构师决定）
}

impl Default for HarnessConfig {
    fn default() -> Self {
        HarnessConfig {
            max_turns: 6,
            library_path: None,
            arch_path: None,
            max_teach: 10,
            dry_run: false,
            project_root: None,
            knowledge_threshold: 1,
            require_plan: true,
            research_required: true,
            stage0: false,
            exempt_mode: ExemptMode::Prompt,
        }
    }
}
