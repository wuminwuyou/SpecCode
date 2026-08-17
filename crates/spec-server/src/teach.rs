//! teach — 「教」的薄索引确定性派生（Agent 约束层 §3.2.1）
//!
//! 架构规约 architecture.yaml（YAML 单一真相源）→ 常驻薄索引 rules-thin.yaml
//! + 路由表 routes.yaml。**零 LLM、程序派生**，保证薄索引永不与规约漂移。
//!
//! gen-teach-index 与 speccode init 共用；其余接入件（skill/hook/settings/CLAUDE.md）
//! 是手写模板，由 speccode init 生成（见 crates/spec-server/templates/）。

use spec_domain::arch::ArchModel;
use spec_domain::ir::{RuleScope, RuleType};

/// rules-thin.yaml 内容：模块边界表 + GLOBAL DENY 约束摘要（常驻上下文用）
pub fn thin_index_yaml(model: &ArchModel) -> String {
    let mut s = String::new();
    s.push_str("# SpecCode thin index (always-on context). Full rules via guard-query (YAML slices).\n");
    s.push_str("modules:\n");
    for m in &model.modules {
        s.push_str(&format!(
            "  - id: {}\n    name: {}\n    level: {}\n    kind: {}\n",
            m.id,
            m.name,
            m.level.map(|l| l.to_string()).unwrap_or_else(|| "-".into()),
            m.kind
        ));
    }
    let denies: Vec<_> = model
        .rules
        .iter()
        .filter(|r| r.r#type == RuleType::Deny && r.scope == RuleScope::Global)
        .collect();
    s.push_str("constraints:\n");
    if denies.is_empty() {
        s.push_str("  [] # 无 GLOBAL DENY 约束（如 modular-domains 平级）\n");
    }
    for r in &denies {
        let from = r.from.as_deref().unwrap_or("");
        let to = r.to.as_deref().unwrap_or("");
        let from_name = model
            .modules
            .iter()
            .find(|m| m.id == from)
            .map(|m| m.name.as_str())
            .unwrap_or(from);
        let to_name = model
            .modules
            .iter()
            .find(|m| m.id == to)
            .map(|m| m.name.as_str())
            .unwrap_or(to);
        s.push_str(&format!(
            "  - id: {}\n    from: {} ({})\n    to: {} ({})\n    rule: DENY\n",
            r.id, from_name, from, to_name, to
        ));
    }
    let allow_count = model
        .rules
        .iter()
        .filter(|r| r.r#type == RuleType::Allow)
        .count();
    if allow_count > 0 {
        s.push_str(&format!(
            "# note: {} ALLOW 'exemption candidate' edges exist (not constraints, pending adjudication)\n",
            allow_count
        ));
    }
    s
}

/// routes.yaml 内容：意图正则 → skill 路由表
pub fn routes_yaml() -> String {
    "skills:\n  specguard:\n    description: 加载架构约束、自检、回答依赖是否允许\n    routes:\n      - pattern: \"(架构|约束|依赖.*允许|allowed|constraint|before writing|guard)\"\n  gen-rules:\n    description: 重新生成规则上下文/薄索引\n    routes:\n      - pattern: \"(重新生成.*规则|regenerate.*rules|refresh.*constraints)\"\n".to_string()
}
