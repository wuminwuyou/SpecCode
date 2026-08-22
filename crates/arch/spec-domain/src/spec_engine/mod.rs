//! 确定性规范引擎（原「规则引擎」，2026-08-22 更名）— 确定性规范（结构型）的统一校验核心
//!
//! 分层校验（对应技术设计 3.4 功能 + 1.5 关键架构决策）：
//!   - 结构层确定性校验（零 token）
//!   - 规则层结构化 gate（ALLOW/DENY 确定性）
//!   - 纯语义文本 LLM（可配置，M3 接入）
//!
//! ⚠️ 功能未完善：当前只实现架构 GLOBAL/LOCAL DENY + 基线 + 豁免判定前过滤；
//! ALLOW 未生效、SEMANTIC 跳过（M3）、六维结构型扩展待 harness 需求增补。
//!
//! M2 语义（对照 ArchUnit 冻结机制 + Unibridge 实测验证）：
//!   - **DENY 规则 → 违规**：GLOBAL DENY（module 对 ma→mb）聚合其下所有跨模块组件边，
//!     每个组件边计一条违规（组件粒度，from/to = component id，与前端 layout 节点 id 对齐）
//!   - **豁免判定前过滤**（ArchUnit ignoreDependency 语义）：被豁免的 (from,to) 边整体忽略
//!   - **ALLOW「豁免候选」不压制违规**：反向生成的 LOCAL ALLOW 是 M3 架构师裁决的候选输入，
//!     M2 只记录不生效（若生效会把跨模块边全豁免、违规归零）
//!   - **SEMANTIC 规则**：M2 跳过（M3 LLM/人工判定）
//!   - **空规则守卫**（ArchUnit failOnEmptyShould）：规则引用未知对象 → 记入 warnings，
//!     scope 拼错导致「永远通过」的空转规则必须显式暴露

use std::collections::{HashMap, HashSet};

use crate::ir::{Component, Exemption, Module, Relation, Rule, RuleScope, RuleType};

/// 校验结果级别
#[derive(Debug, Clone, PartialEq)]
pub enum ViolationLevel {
    /// 新增违规（阻断护栏 / CI）
    New,
    /// 存量违规（画布展示，不阻断）
    Known,
}

/// 单条违规
#[derive(Debug, Clone)]
pub struct Violation {
    pub rule_id: String,
    /// 规则定义指纹（hash(scope/type/from/to/description/text)）——
    /// 规则语义变更 → 指纹变 → 基线键失效 → 触发「再基线」决策（ArchUnit 用规则描述当 store key 的教训）
    pub fingerprint: String,
    pub from: String,
    pub to: String,
    pub level: ViolationLevel,
    pub message: String,
}

impl Violation {
    /// 唯一键（基线增量判定：ruleId + 规则指纹 + from + to）
    pub fn key(&self) -> String {
        format!("{}|{}|{}|{}", self.rule_id, self.fingerprint, self.from, self.to)
    }
}

/// 规则定义指纹（FNV-1a 64，纯函数，跨运行/机器稳定）
pub fn rule_fingerprint(rule: &Rule) -> String {
    let mut s = String::new();
    s.push_str(&format!("{:?}|{:?}|{:?}|{:?}|", rule.scope, rule.r#type, rule.from, rule.to));
    if let Some(d) = &rule.description {
        s.push_str(d);
    }
    s.push('|');
    if let Some(t) = &rule.text {
        s.push_str(t);
    }
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{:016x}", h)
}

/// 校验结果（violations + 配置告警）
#[derive(Debug, Clone, Default)]
pub struct ValidateResult {
    pub violations: Vec<Violation>,
    /// 规则配置告警（空规则守卫等，scope 拼错必须显式暴露）
    pub warnings: Vec<String>,
}

/// 规则引擎入口
pub struct SpecEngine;

impl SpecEngine {
    /// 校验规约（结构层 + 规则层）— 确定性 gate，零 LLM
    ///
    /// 返回违规（level 默认 New；是否存量由基线 diff 重打 Known）。
    pub fn validate(
        modules: &[Module],
        components: &[Component],
        relations: &[Relation],
        rules: &[Rule],
        exemptions: &[Exemption],
    ) -> ValidateResult {
        // component id → module id
        let mod_of: HashMap<String, String> = components
            .iter()
            .map(|c| (c.id.clone(), c.module_id.clone()))
            .collect();
        // 模块 id 集合（兼容关系直接引用模块 id 的规约 schema）
        let module_ids: HashSet<String> = modules.iter().map(|m| m.id.clone()).collect();
        // 豁免键集合（判定前过滤：被豁免边不算违规）
        let exempted: HashSet<(String, String)> = exemptions
            .iter()
            .map(|e| (e.from.clone(), e.to.clone()))
            .collect();

        let mut violations = Vec::new();
        let mut warnings = Vec::new();

        for rule in rules {
            if rule.r#type != RuleType::Deny {
                continue; // ALLOW 候选不压制；SEMANTIC 后置
            }
            let from = match &rule.from {
                Some(f) => f.clone(),
                None => continue,
            };
            let to = match &rule.to {
                Some(t) => t.clone(),
                None => continue,
            };
            let fingerprint = rule_fingerprint(rule);
            let message = rule.description.clone().unwrap_or_else(|| {
                format!("{} 不能依赖 {}（规则 {}）", from, to, rule.id)
            });

            match rule.scope {
                RuleScope::Global => {
                    // 空规则守卫：from/to 必须解析到已知模块
                    if !module_ids.contains(&from) || !module_ids.contains(&to) {
                        warnings.push(format!(
                            "规则 {}（GLOBAL DENY {}→{}）引用了未知模块——空规则守卫",
                            rule.id, from, to
                        ));
                    }
                    for rel in relations {
                        if exempted.contains(&(rel.from.clone(), rel.to.clone())) {
                            continue;
                        }
                        let src_mod = mod_of
                            .get(&rel.from)
                            .cloned()
                            .or_else(|| module_ids.get(&rel.from).cloned());
                        let tgt_mod = mod_of
                            .get(&rel.to)
                            .cloned()
                            .or_else(|| module_ids.get(&rel.to).cloned());
                        if let (Some(sm), Some(tm)) = (src_mod, tgt_mod) {
                            if sm == from && tm == to {
                                violations.push(Violation {
                                    rule_id: rule.id.clone(),
                                    fingerprint: fingerprint.clone(),
                                    from: rel.from.clone(),
                                    to: rel.to.clone(),
                                    level: ViolationLevel::New,
                                    message: message.clone(),
                                });
                            }
                        }
                    }
                }
                RuleScope::Local => {
                    // 空规则守卫：from/to 必须解析到已知组件/模块
                    if !mod_of.contains_key(&from) && !module_ids.contains(&from) {
                        warnings.push(format!(
                            "规则 {}（LOCAL DENY {}→{}）引用了未知组件——空规则守卫",
                            rule.id, from, to
                        ));
                    }
                    if !mod_of.contains_key(&to) && !module_ids.contains(&to) {
                        warnings.push(format!(
                            "规则 {}（LOCAL DENY {}→{}）引用了未知组件——空规则守卫",
                            rule.id, from, to
                        ));
                    }
                    for rel in relations {
                        if exempted.contains(&(rel.from.clone(), rel.to.clone())) {
                            continue;
                        }
                        if rel.from == from && rel.to == to {
                            violations.push(Violation {
                                rule_id: rule.id.clone(),
                                fingerprint: fingerprint.clone(),
                                from: rel.from.clone(),
                                to: rel.to.clone(),
                                level: ViolationLevel::New,
                                message: message.clone(),
                            });
                        }
                    }
                }
            }
        }
        ValidateResult { violations, warnings }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::{Component, Module, Relation, Rule};

    fn sample() -> (Vec<Module>, Vec<Component>, Vec<Relation>, Vec<Rule>) {
        // 三层：application L0 / domain L1 / infrastructure L2
        let modules = vec![
            Module { id: "m-1".into(), name: "application".into(), level: Some(0), kind: "layer".into(), description: None },
            Module { id: "m-2".into(), name: "domain".into(), level: Some(1), kind: "layer".into(), description: None },
            Module { id: "m-3".into(), name: "infrastructure".into(), level: Some(2), kind: "layer".into(), description: None },
        ];
        let components = vec![
            Component { id: "c-1".into(), name: "App".into(), module_id: "m-1".into(), packages: vec![], description: None },
            Component { id: "c-2".into(), name: "Service".into(), module_id: "m-2".into(), packages: vec![], description: None },
            Component { id: "c-3".into(), name: "Repo".into(), module_id: "m-3".into(), packages: vec![], description: None },
            Component { id: "c-4".into(), name: "Dao".into(), module_id: "m-3".into(), packages: vec![], description: None },
        ];
        // domain → application 反向 2 条；domain → infrastructure 正常 1 条
        let relations = vec![
            Relation { id: "r-1".into(), from: "c-2".into(), to: "c-1".into(), weight: 1 },
            Relation { id: "r-2".into(), from: "c-2".into(), to: "c-1".into(), weight: 1 },
            Relation { id: "r-3".into(), from: "c-2".into(), to: "c-3".into(), weight: 1 },
        ];
        let rules = vec![
            Rule { id: "r-g-001".into(), scope: RuleScope::Global, r#type: RuleType::Deny, from: Some("m-2".into()), to: Some("m-1".into()), description: Some("m-2 不能依赖 m-1".into()), text: None },
            Rule { id: "r-g-002".into(), scope: RuleScope::Global, r#type: RuleType::Deny, from: Some("m-3".into()), to: Some("m-2".into()), description: Some("m-3 不能依赖 m-2".into()), text: None },
        ];
        (modules, components, relations, rules)
    }

    #[test]
    fn global_deny_aggregates_component_edges() {
        let (m, c, r, rules) = sample();
        let res = SpecEngine::validate(&m, &c, &r, &rules, &[]);
        // domain→application 2 条（命中 r-g-001）；domain→infrastructure 正常不报
        assert_eq!(res.violations.len(), 2);
        assert!(res.violations.iter().all(|v| v.rule_id == "r-g-001" && v.from == "c-2" && v.to == "c-1"));
        assert!(res.warnings.is_empty());
    }

    #[test]
    fn allow_does_not_suppress_deny_in_m2() {
        let (m, c, r, mut rules) = sample();
        // 加一条覆盖 c-2→c-1 的 LOCAL ALLOW「豁免候选」——M2 不应压制
        rules.push(Rule {
            id: "r-l-001".into(), scope: RuleScope::Local, r#type: RuleType::Allow,
            from: Some("c-2".into()), to: Some("c-1".into()), description: Some("豁免候选".into()), text: None,
        });
        let res = SpecEngine::validate(&m, &c, &r, &rules, &[]);
        assert_eq!(res.violations.len(), 2);
    }

    #[test]
    fn exemption_filters_before_deny() {
        let (m, c, r, rules) = sample();
        // 豁免 c-2→c-1：命中后该边不算违规 → 只剩 0 条（2 条 domain→app 都被豁免）
        let exemptions = vec![Exemption { id: "e-1".into(), from: "c-2".into(), to: "c-1".into(), reason: Some("架构师裁决".into()) }];
        let res = SpecEngine::validate(&m, &c, &r, &rules, &exemptions);
        assert_eq!(res.violations.len(), 0);
    }

    #[test]
    fn empty_rule_guard_warns_on_unknown_module() {
        let (m, c, r, mut rules) = sample();
        rules.push(Rule {
            id: "r-g-099".into(), scope: RuleScope::Global, r#type: RuleType::Deny,
            from: Some("m-999".into()), to: Some("m-1".into()), description: None, text: None,
        });
        let res = SpecEngine::validate(&m, &c, &r, &rules, &[]);
        assert!(res.warnings.iter().any(|w| w.contains("m-999")));
        // 未知模块的规则不产生违规
        assert_eq!(res.violations.len(), 2);
    }

    #[test]
    fn key_includes_fingerprint() {
        let (m, c, r, rules) = sample();
        let res = SpecEngine::validate(&m, &c, &r, &rules, &[]);
        let key = res.violations[0].key();
        assert!(key.starts_with("r-g-001|"));
        assert!(key.contains("|c-2|c-1"));
        // 指纹稳定：同一规则两次生成指纹一致
        assert_eq!(rule_fingerprint(&rules[0]), rule_fingerprint(&rules[0]));
    }
}
