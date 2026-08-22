//! 引擎 v2：ArchUnit 式规则 DSL（选择器 + 条件 + 描述）
//!
//! M2 的 `spec_engine::validate()` 保持为底层判定（DENY 聚合 + 豁免 + 空守卫）；
//! 本模块提供 DSL 门面——规则可声明式表达（selector + condition + description）并在规约模型上评估。
//! 目标：为 M3 语义规则、M4 代码级检查提供统一的规则表达；`ModuleOnlyDependOn`（白名单）直接支撑白名单专题。

use std::collections::HashMap;

use crate::arch::ArchModel;
use crate::ir::{Component, Module};
use crate::spec_engine::{Violation, ViolationLevel};

/// 选择器：从规约选出要检查的对象
pub enum Selector<'a> {
    /// 所有模块
    AllModules,
    /// 满足谓词的模块
    Modules(Box<dyn Fn(&Module) -> bool + 'a>),
    /// 满足谓词的组件
    Components(Box<dyn Fn(&Component) -> bool + 'a>),
}

/// 条件：对象必须满足什么
pub enum Condition {
    /// 模块不得依赖目标模块（GLOBAL DENY，黑名单）
    ModuleNotDependOn { target: String },
    /// 模块只能依赖允许集合内的模块（白名单，ArchUnit 论证黑名单漏"绕过"）
    ModuleOnlyDependOn { allowed: Vec<String> },
}

/// 规则 = 选择器 + 条件 + 描述（ArchUnit 四元组骨架的规约版）
pub struct Rule<'a> {
    pub selector: Selector<'a>,
    pub condition: Condition,
    pub description: String,
}

impl<'a> Rule<'a> {
    pub fn new(selector: Selector<'a>, condition: Condition, description: &str) -> Self {
        Rule {
            selector,
            condition,
            description: description.to_string(),
        }
    }
}

/// 规则引擎 DSL 门面
pub struct Engine<'a> {
    arch: &'a ArchModel,
}

impl<'a> Engine<'a> {
    pub fn new(arch: &'a ArchModel) -> Self {
        Engine { arch }
    }

    /// 评估规则 → 违规（组件粒度：每个违规组件边一条，与 M2 一致）
    pub fn evaluate(&self, rule: &Rule) -> Vec<Violation> {
        let mod_of: HashMap<String, String> = self
            .arch
            .components
            .iter()
            .map(|c| (c.id.clone(), c.module_id.clone()))
            .collect();

        let selected: Vec<String> = match &rule.selector {
            Selector::AllModules => self.arch.modules.iter().map(|m| m.id.clone()).collect(),
            Selector::Modules(pred) => self
                .arch
                .modules
                .iter()
                .filter(|m| pred(m))
                .map(|m| m.id.clone())
                .collect(),
            Selector::Components(pred) => self
                .arch
                .components
                .iter()
                .filter(|c| pred(c))
                .map(|c| c.module_id.clone())
                .collect(),
        };

        let mut violations = Vec::new();
        for rel in &self.arch.relations {
            let (Some(sm), Some(tm)) = (mod_of.get(&rel.from), mod_of.get(&rel.to)) else {
                continue;
            };
            if !selected.contains(sm) {
                continue;
            }
            let hit = match &rule.condition {
                Condition::ModuleNotDependOn { target } => tm == target,
                Condition::ModuleOnlyDependOn { allowed } => !allowed.contains(tm),
            };
            if hit {
                violations.push(Violation {
                    rule_id: rule.description.clone(),
                    fingerprint: String::new(),
                    from: rel.from.clone(),
                    to: rel.to.clone(),
                    level: ViolationLevel::New,
                    message: format!(
                        "{}（{} → {}）",
                        rule.description, sm, tm
                    ),
                });
            }
        }
        violations
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::{Module, RuleType};
    use crate::ir::Rule as ArchRule;

    fn sample_arch() -> ArchModel {
        ArchModel {
            modules: vec![
                Module { id: "m-1".into(), name: "application".into(), level: Some(0), kind: "layer".into(), description: None },
                Module { id: "m-2".into(), name: "domain".into(), level: Some(1), kind: "layer".into(), description: None },
                Module { id: "m-3".into(), name: "infrastructure".into(), level: Some(2), kind: "layer".into(), description: None },
            ],
            components: vec![
                Component { id: "c-1".into(), name: "App".into(), module_id: "m-1".into(), packages: vec![].into(), description: None },
                Component { id: "c-2".into(), name: "Service".into(), module_id: "m-2".into(), packages: vec![].into(), description: None },
                Component { id: "c-3".into(), name: "Repo".into(), module_id: "m-3".into(), packages: vec![].into(), description: None },
            ],
            relations: vec![
                crate::ir::Relation { id: "r-1".into(), from: "c-2".into(), to: "c-1".into(), weight: 1 },
                crate::ir::Relation { id: "r-2".into(), from: "c-3".into(), to: "c-1".into(), weight: 1 },
            ],
            rules: vec![
                ArchRule { id: "r-g-001".into(), scope: crate::ir::RuleScope::Global, r#type: RuleType::Deny, from: Some("m-3".into()), to: Some("m-2".into()), description: Some("infrastructure 不能依赖 domain".into()), text: None },
            ],
            exemptions: vec![],
            architecture_type: Some("layered".into()),
            project_id: "demo".into(),
        }
    }

    #[test]
    fn module_not_depend_on_deny() {
        let arch = sample_arch();
        let engine = Engine::new(&arch);
        // domain 不得依赖 application → 命中 c-2→c-1
        let rule = Rule::new(
            Selector::Modules(Box::new(|m: &Module| m.id == "m-2")),
            Condition::ModuleNotDependOn { target: "m-1".into() },
            "domain must not depend on application",
        );
        let vs = engine.evaluate(&rule);
        assert_eq!(vs.len(), 1);
        assert_eq!(vs[0].from, "c-2");
        assert_eq!(vs[0].to, "c-1");
    }

    #[test]
    fn module_only_depend_on_whitelist() {
        let arch = sample_arch();
        let engine = Engine::new(&arch);
        // domain 只能依赖 application（白名单）→ c-2→c-1 允许；infrastructure→application 不允许（不在白名单）
        let rule = Rule::new(
            Selector::Modules(Box::new(|m: &Module| m.id == "m-3")),
            Condition::ModuleOnlyDependOn { allowed: vec!["m-2".into()] },
            "infrastructure may only depend on domain",
        );
        let vs = engine.evaluate(&rule);
        // c-3→c-1（infrastructure→application）不在白名单 → 违规
        assert_eq!(vs.len(), 1);
        assert_eq!(vs[0].from, "c-3");
        assert_eq!(vs[0].to, "c-1");
    }
}
