//! Stage 3 组装 — 组件 → 关系边 + 规则（S4）
//!
//! 聚类输出组件后照常组装：跨组件依赖聚合为 Relation；按模块/组件关系生成规则结构候选。
//! rules 为三层管线（§6.6）：本实现为**算法层**（纯拓扑结构候选 + 数据特征启发），
//! LLM 语义补充与架构师裁决留 S5/后续。
//! 对应《SpecCode架构恢复算法开发.md》§6.6 + 技术设计 4.1 IR→规约映射。

use std::collections::HashMap;

use spec_domain::ir::{Component, Module, Relation, Rule, RuleScope, RuleType};

use super::skeleton::SkeletonInput;

/// 组装（S4 算法层）：
/// - relations：组件间依赖聚合（跨组件边，weight 累加）
/// - rules：算法层结构候选——
///   * GLOBAL DENY：反向模块依赖（from 模块 level > to 模块 level = 下层依赖上层）
///   * LOCAL ALLOW：跨模块组件直连依赖（豁免候选，type/text 待 LLM/架构师确认）
pub fn assemble_ir(
    input: &SkeletonInput,
    modules: &[Module],
    components: &[Component],
) -> (Vec<Relation>, Vec<Rule>) {
    // 对象 → 组件 id
    let mut obj_component: HashMap<String, String> = HashMap::new();
    for c in components {
        for p in &c.packages {
            obj_component.insert(p.clone(), c.id.clone());
        }
    }
    // 组件间依赖聚合（跨组件边，weight 累加）
    let mut rel_counter: HashMap<(String, String), u32> = HashMap::new();
    for &(f, t, w) in &input.deps {
        if let (Some(fc), Some(tc)) = (
            obj_component.get(&input.objects[f].id),
            obj_component.get(&input.objects[t].id),
        ) {
            if fc != tc {
                *rel_counter.entry((fc.clone(), tc.clone())).or_insert(0) += w;
            }
        }
    }
    let mut rel_pairs: Vec<((String, String), u32)> = rel_counter.into_iter().collect();
    rel_pairs.sort_by(|a, b| a.0.cmp(&b.0));
    let relations: Vec<Relation> = rel_pairs
        .iter()
        .enumerate()
        .map(|(i, ((from, to), w))| Relation {
            id: format!("rel-{}", i + 1),
            from: from.clone(),
            to: to.clone(),
            weight: *w,
        })
        .collect();

    // 组件 → 模块，模块 → level
    let mut comp_module: HashMap<&String, &String> = HashMap::new();
    for c in components {
        comp_module.insert(&c.id, &c.module_id);
    }
    let module_level: HashMap<&String, Option<i32>> =
        modules.iter().map(|m| (&m.id, m.level)).collect();

    // 聚合组件级依赖 → 模块对依赖
    let mut module_deps: HashMap<(String, String), u32> = HashMap::new();
    for ((fc, tc), w) in &rel_pairs {
        let fm = comp_module[fc];
        let tm = comp_module[tc];
        if fm != tm {
            *module_deps.entry((fm.clone(), tm.clone())).or_insert(0) += w;
        }
    }

    let mut rules: Vec<Rule> = Vec::new();
    // 1. GLOBAL DENY：反向分层依赖（下层依赖上层）
    let mut gid = 0usize;
    for ((fm, tm), _) in &module_deps {
        let fl = module_level.get(fm).and_then(|l| *l);
        let tl = module_level.get(tm).and_then(|l| *l);
        if let (Some(fl), Some(tl)) = (fl, tl) {
            if fl > tl {
                gid += 1;
                rules.push(Rule {
                    id: format!("r-g-{:03}", gid),
                    scope: RuleScope::Global,
                    r#type: RuleType::Deny,
                    from: Some(fm.clone()),
                    to: Some(tm.clone()),
                    description: Some(format!("{} 不能依赖 {}（反向分层）", fm, tm)),
                    text: None,
                });
            }
        }
    }
    // 2. LOCAL ALLOW：跨模块组件直连（豁免候选，语义待 LLM/架构师）
    let mut lid = 0usize;
    for ((fc, tc), _) in &rel_pairs {
        let fm = comp_module[fc];
        let tm = comp_module[tc];
        if fm != tm {
            lid += 1;
            rules.push(Rule {
                id: format!("r-l-{:03}", lid),
                scope: RuleScope::Local,
                r#type: RuleType::Allow,
                from: Some(fc.clone()),
                to: Some(tc.clone()),
                description: Some(format!("跨模块直连 {} → {}（豁免候选）", fc, tc)),
                text: None,
            });
        }
    }

    (relations, rules)
}

/// 组装（管线兼容入口，基于 spec-scan）⚠️ 占位：M1 接入。
pub fn assemble(_components: &[Component], _scan: &spec_scan::ScanResult) -> (Vec<Relation>, Vec<Rule>) {
    (Vec::new(), Vec::new())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skeleton::SkelObject;

    fn obj(id: &str) -> SkelObject {
        SkelObject { id: id.into(), path: id.into(), lang: "java".into() }
    }

    #[test]
    fn test_assemble_relations_and_deny() {
        // 模块 m1（level 0，表示）：A→B；模块 m2（level 1，领域）：C→D
        // 跨模块：B→C（m1 依赖 m2 = 正向，不 DENY）；C→A（m2 依赖 m1 = 反向 → GLOBAL DENY）
        let objects = vec![obj("pkg.A"), obj("pkg.B"), obj("domain.C"), obj("domain.D")];
        let deps = vec![(0, 1, 1), (1, 2, 1), (2, 0, 1), (2, 3, 1)];
        let input = SkeletonInput { objects, deps };
        let modules = vec![
            Module { id: "m1".into(), name: "presentation".into(), level: Some(0), kind: "layer".into(), description: None },
            Module { id: "m2".into(), name: "domain".into(), level: Some(1), kind: "layer".into(), description: None },
        ];
        // 组件：m1 一个组件（A,B），m2 一个组件（C,D）
        let components = vec![
            Component { id: "c1".into(), name: "pres".into(), module_id: "m1".into(), packages: vec!["pkg.A".into(), "pkg.B".into()], description: None },
            Component { id: "c2".into(), name: "dom".into(), module_id: "m2".into(), packages: vec!["domain.C".into(), "domain.D".into()], description: None },
        ];
        let (relations, rules) = assemble_ir(&input, &modules, &components);
        // 跨组件关系：B→C（c1→c2）、C→A（c2→c1）
        assert_eq!(relations.len(), 2);
        // GLOBAL DENY：m2 依赖 m1（level 1 > 0）= 反向 → DENY
        assert!(rules.iter().any(|r| r.scope == RuleScope::Global && r.r#type == RuleType::Deny
            && r.from.as_deref() == Some("m2") && r.to.as_deref() == Some("m1")));
        // LOCAL：跨模块组件直连
        assert!(rules.iter().any(|r| r.scope == RuleScope::Local));
    }
}
