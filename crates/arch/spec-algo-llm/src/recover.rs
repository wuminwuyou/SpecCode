//! LLM 版结构逆向主流程（§9 阶段 1+2，代码隔离）
//!
//! 阶段 1（确定性）：evidence::extract 提取未分组证据；
//! 阶段 2（LLM）：Prompt Contract → LLM 自由判断 → YAML 解析；
//! 组装：LLM 模块/组件 → IR（Module/Component/Relation/Rule），relations/rules 独立实现
//!（不依赖 spec-algo 的 assemble——§9.7 代码隔离，只复用确定性事实层）。
//!
//! 蓝图硬约束：模块/组件的 packages 必须能匹配输入包结构（evidence.object_pkgs），
//! 否则该模块包视为无效（防幻觉）。

use std::collections::HashMap;

use spec_domain::ir::{Component, Module, Relation, Rule, RuleScope, RuleType};
use spec_llm::LlmClient;
use spec_scan::scan::ScanResult;

use crate::evidence::{self, Evidence};
use crate::llm_yaml::{self, LlmOutput};
use crate::{prompt, ArchitectureIR};

/// 模块/组件归属的默认系统提示（严格遵循输出契约）
const SYSTEM_PROMPT: &str =
    "You are a senior software architect. Output ONLY valid YAML. No markdown fences, no comments, no explanations outside the YAML.";

/// 完整 LLM 版结构逆向：evidence → prompt → LLM → YAML → IR
pub fn recover_llm(
    project: &str,
    scan: &ScanResult,
    client: &dyn LlmClient,
) -> anyhow::Result<ArchitectureIR> {
    let ev = evidence::extract(project, scan);
    let prompt_text = prompt::build_prompt(&ev);
    let raw = client.complete(SYSTEM_PROMPT, &prompt_text)?;
    let out = llm_yaml::parse(&raw)?;
    Ok(assemble(&out, &ev, scan))
}

/// 组装 LLM 输出 → 规约 IR
pub fn assemble(out: &LlmOutput, ev: &Evidence, scan: &ScanResult) -> ArchitectureIR {
    // ── 模块（LLM 输出顺序 → level 递增，保持架构判断顺序）──
    let mut modules: Vec<Module> = Vec::new();
    let mut module_of: HashMap<String, String> = HashMap::new(); // object_id → module_id
    let mut module_pkgs: HashMap<String, Vec<String>> = HashMap::new(); // module_id → 归属类全名
    for (i, m) in out.l2_modules.iter().enumerate() {
        let id = format!("m-{}", i + 1);
        // 对象归属：顶层包 ∈ 模块 packages，或 rel_pkg 以模块 package 为前缀
        for (obj_id, pkg_segs) in &ev.object_pkgs {
            if obj_matches_pkg(pkg_segs, &ev.prefix_segs, &m.packages) {
                module_of.insert(obj_id.clone(), id.clone());
                module_pkgs.entry(id.clone()).or_default().push(obj_id.clone());
            }
        }
        let kind = if out.architecture_type.to_lowercase().contains("layered") {
            "layer"
        } else {
            "module"
        };
        modules.push(Module {
            id: id.clone(),
            name: m.name.clone(),
            level: Some(i as i32),
            kind: kind.to_string(),
            description: Some(format!(
                "LLM 归属（confidence {:.2}）：{}",
                m.confidence, out.reason
            )),
        });
    }
    // 未归属对象 → 兜底模块（<other>，防丢对象）
    let mut other_ids: Vec<String> = Vec::new();
    for (obj_id, _) in &ev.object_pkgs {
        if !module_of.contains_key(obj_id) {
            other_ids.push(obj_id.clone());
        }
    }
    if !other_ids.is_empty() {
        let id = format!("m-{}", modules.len() + 1);
        modules.push(Module {
            id: id.clone(),
            name: "<other>".to_string(),
            level: Some(modules.len() as i32),
            kind: "module".to_string(),
            description: Some(format!("LLM 未归属的 {} 个对象", other_ids.len())),
        });
        for o in &other_ids {
            module_of.insert(o.clone(), id.clone());
        }
    }

    // ── 组件（LLM L3，嵌套在 L2 模块内；packages 用归属类全名或 LLM 包名）──
    let mut components: Vec<Component> = Vec::new();
    let mut comp_of: HashMap<String, String> = HashMap::new(); // object_id → component_id
    let mut cid = 0usize;
    for (i, m) in out.l2_modules.iter().enumerate() {
        let module_id = format!("m-{}", i + 1);
        // 模块内对象：rel_pkg 以组件 package 最长匹配
        for c in &m.components {
            cid += 1;
            let c_id = format!("c-{}", cid);
            let mut members: Vec<String> = Vec::new();
            for (obj_id, pkg_segs) in &ev.object_pkgs {
                if module_of.get(obj_id).map(|s| s.as_str()) == Some(module_id.as_str())
                    && obj_matches_pkg(pkg_segs, &ev.prefix_segs, &c.packages)
                {
                    members.push(obj_id.clone());
                    comp_of.insert(obj_id.clone(), c_id.clone());
                }
            }
            let pkgs = if members.is_empty() {
                c.packages.clone() // 无精确类归属 → 保留 LLM 包名（防空）
            } else {
                members.clone()
            };
            components.push(Component {
                id: c_id,
                name: c.name.clone(),
                module_id: module_id.clone(),
                packages: pkgs,
                description: None,
            });
        }
    }
    // 模块内未归组件的对象 → 模块兜底组件
    for (module_id, objs) in &module_pkgs {
        let unassigned: Vec<String> = objs
            .iter()
            .filter(|o| !comp_of.contains_key(*o))
            .cloned()
            .collect();
        if !unassigned.is_empty() {
            cid += 1;
            components.push(Component {
                id: format!("c-{}", cid),
                name: format!("{} 其余", module_name_of(module_id, &modules)),
                module_id: module_id.clone(),
                packages: unassigned,
                description: None,
            });
        }
    }

    // ── relations：跨组件依赖聚合（组件级，独立实现对齐 spec-algo assemble）──
    let mut rel_counter: HashMap<(String, String), u32> = HashMap::new();
    for &(f, t, w) in &scan.deps {
        if f < scan.objects.len() && t < scan.objects.len() {
            let fid = &scan.objects[f].id;
            let tid = &scan.objects[t].id;
            if let (Some(fc), Some(tc)) = (comp_of.get(fid), comp_of.get(tid)) {
                if fc != tc {
                    *rel_counter.entry((fc.clone(), tc.clone())).or_insert(0) += w;
                }
            }
        }
    }
    let mut rel_pairs: Vec<((String, String), u32)> = rel_counter.into_iter().collect();
    rel_pairs.sort();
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

    // ── rules：反向分层 DENY + 跨模块直连 ALLOW（对齐 assemble 语义）──
    let module_level: HashMap<&String, i32> =
        modules.iter().filter_map(|m| m.level.map(|l| (&m.id, l))).collect();
    let comp_module: HashMap<&String, &String> =
        components.iter().map(|c| (&c.id, &c.module_id)).collect();
    let mut module_deps: HashMap<(String, String), u32> = HashMap::new();
    for ((fc, tc), w) in &rel_pairs {
        if let (Some(fm), Some(tm)) = (comp_module.get(fc), comp_module.get(tc)) {
            if fm != tm {
                *module_deps.entry((fm.to_string(), tm.to_string())).or_insert(0) += w;
            }
        }
    }
    let mut rules: Vec<Rule> = Vec::new();
    let mut gid = 0usize;
    for ((fm, tm), _) in &module_deps {
        let fl = module_level.get(fm).copied();
        let tl = module_level.get(tm).copied();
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
    let mut lid = 0usize;
    for ((fc, tc), _) in &rel_pairs {
        if let (Some(fm), Some(tm)) = (comp_module.get(fc), comp_module.get(tc)) {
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
    }

    ArchitectureIR {
        modules,
        components,
        relations,
        rules,
        ambiguities: out
            .ambiguous
            .iter()
            .map(|a| {
                format!(
                    "scope={} | evidence={} | confidence={:.2}",
                    a.scope, a.evidence, a.confidence
                )
            })
            .collect(),
        architecture_type: out.architecture_type.clone(),
        reason: out.reason.clone(),
    }
}

/// 对象包段是否匹配任一 LLM 包名（蓝图硬约束：packages ∈ 输入包结构）
///
/// 匹配语义：LLM 包名是「相对公共前缀的包路径」（如 `web.rest`）。
/// 对象相对包段（去公共前缀后）以该包名为段级前缀即命中；
/// LLM 用 `root`/`(root)` 表示模块根直属类（相对段为空）。
fn obj_matches_pkg(rel_segs: &[String], prefix_segs: &[String], llm_pkgs: &[String]) -> bool {
    // 对象相对包段：去公共前缀
    let rel: Vec<String> = rel_segs
        .iter()
        .skip(prefix_segs.len().min(rel_segs.len()))
        .cloned()
        .collect();
    for p in llm_pkgs {
        let p = p.trim();
        if p == "(root)" || p == "root" || p.is_empty() {
            if rel.is_empty() {
                return true;
            }
            continue;
        }
        let p_segs: Vec<&str> = p.split('.').filter(|s| !s.is_empty()).collect();
        if rel.len() >= p_segs.len() && rel.iter().zip(p_segs.iter()).all(|(a, b)| a == b) {
            return true;
        }
    }
    false
}

fn module_name_of(id: &str, modules: &[Module]) -> String {
    modules
        .iter()
        .find(|m| m.id == id)
        .map(|m| m.name.clone())
        .unwrap_or_else(|| id.to_string())
}
