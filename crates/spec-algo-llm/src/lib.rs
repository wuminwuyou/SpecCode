//! spec-algo-llm — 内核·领域：LLM 版结构逆向（与 spec-algo 纯算法完全隔离）
//!
//! 对应《架构恢复算法改进审查.md》§9「LLM 反映实际架构」：算法提取「未分组证据」
//! （包结构 + 命名角色 + 依赖方向）→ LLM 凭预训练先验自由判断实际架构
//! （Prompt Contract 7 字段 + 蓝图硬约束防幻觉）→ 架构师裁决 ambiguous。
//!
//! ⚠️ 代码隔离（§9.7 硬约束）：本 crate 是**算法转向**，非 spec-algo 纯算法的改进。
//! - 不复用 spec-algo 的「意图推断层」（候选生成/评分/视点判定）；
//! - 只复用 spec-scan 的「确定性事实层」（扫描/依赖/包结构/命名角色）；
//! - LLM 输出（architecture_type + L2 模块 + L3 组件 + ambiguous）直接经 YAML 解析进 IR。

pub mod evidence;
pub mod prompt;
pub mod llm_yaml;
pub mod recover;
pub mod serialize;

pub use recover::recover_llm;
pub use serialize::serialize_arch;
pub use spec_domain::ir::{Component, Module, Relation, Rule};

/// 结构逆向产物：规约 IR（供确认流程与保存使用，与 spec-algo 的 ArchitectureIR 同构）
#[derive(Debug, Clone)]
pub struct ArchitectureIR {
    pub modules: Vec<Module>,
    pub components: Vec<Component>,
    pub relations: Vec<Relation>,
    pub rules: Vec<Rule>,
    /// LLM 标注的歧义（架构师裁决输入，对应 §9 阶段 3）
    pub ambiguities: Vec<String>,
    /// LLM 判断的架构类型 + reason（L1 元信息来源）
    pub architecture_type: String,
    pub reason: String,
}
