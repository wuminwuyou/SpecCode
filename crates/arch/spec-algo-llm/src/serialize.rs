//! 规约序列化 — LLM 版 ArchitectureIR → architecture.yaml
//!
//! 输出格式对齐 `spec-server/src/bin/gen-arch.rs` 的 serialize_arch（布局引擎
//! parse_arch 消费 modules/components/relations），system 元信息补 LLM 的
//! architecture_type + reason + ambiguous（§9 阶段 2 产出，架构师裁决输入）。

use std::collections::HashMap;

use crate::ArchitectureIR;

/// 序列化 LLM 版规约（规范格式：modules 嵌套 components + relations + rules + system）
pub fn serialize_arch(ir: &ArchitectureIR, source_root: &str) -> String {
    let mut mod_components: HashMap<String, Vec<serde_json::Value>> = HashMap::new();
    for c in &ir.components {
        mod_components
            .entry(c.module_id.clone())
            .or_default()
            .push(serde_json::json!({
                "id": c.id,
                "name": c.name,
                "description": c.description.clone().unwrap_or_default(),
                "packages": c.packages,
            }));
    }
    let modules: Vec<serde_json::Value> = ir
        .modules
        .iter()
        .map(|m| {
            let comps = mod_components.get(&m.id).cloned().unwrap_or_default();
            let desc = m
                .description
                .clone()
                .unwrap_or_else(|| format!("包含 {} 个组件", comps.len()));
            serde_json::json!({
                "id": m.id,
                "name": m.name,
                "level": m.level,
                "kind": m.kind,
                "description": desc,
                "components": comps,
            })
        })
        .collect();
    let relations: Vec<serde_json::Value> = ir
        .relations
        .iter()
        .map(|r| {
            serde_json::json!({
                "id": r.id, "from": r.from, "to": r.to, "weight": r.weight, "type": "DEPENDS_ON",
            })
        })
        .collect();
    let rules: Vec<serde_json::Value> = ir
        .rules
        .iter()
        .map(|r| {
            serde_json::json!({
                "id": r.id,
                "scope": format!("{:?}", r.scope).to_uppercase(),
                "type": format!("{:?}", r.r#type).to_uppercase(),
                "from": r.from,
                "to": r.to,
                "description": r.description,
                "text": r.text,
            })
        })
        .collect();

    let arch = serde_json::json!({
        "version": "1.0",
        "projectId": "recovered-llm",
        "system": {
            "name": format!("LLM 恢复架构（{}）", ir.architecture_type),
            "type": ir.architecture_type,
            "description": ir.reason,
        },
        "modules": modules,
        "relations": relations,
        "rules": rules,
        "recovery": {
            "mode": "llm",
            "architecture_type": ir.architecture_type,
            "reason": ir.reason,
            "ambiguities": ir.ambiguities,
            "source": source_root,
        },
    });
    serde_yaml::to_string(&arch).unwrap_or_default()
}
