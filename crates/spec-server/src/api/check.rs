//! 增量检查 API（技术设计 4.4）— POST /api/check
//!
//! M2 规约级校验：读 architecture.yaml（合并 exemptions.yaml，M3）→ 规则引擎
//! validate（确定性 gate，零 LLM）→ 基线 diff 分 New（拦截）/ Known（存量技术债）。
//! 响应含 allow_candidates（LOCAL ALLOW 豁免候选，M3 规则编辑侧边栏裁决输入）。

use axum::{extract::Query, Json};
use serde_json::json;

use spec_domain::arch::load_arch_with_exemptions;
use spec_domain::baseline::Baseline;
use spec_domain::ir::{RuleScope, RuleType};
use spec_domain::rule_engine::{RuleEngine, Violation, ViolationLevel};

use crate::api;
use crate::api::spec::SpecParams;

/// 读取 architecture.yaml（合并豁免）→ 规则引擎校验 → (违规, 告警, 架构类型, 豁免候选)
pub(crate) fn load_and_validate(
    arch_path: &std::path::Path,
) -> Result<(Vec<Violation>, Vec<String>, Option<String>, Vec<(String, String, String)>), String> {
    let model = load_arch_with_exemptions(arch_path).map_err(|e| e.to_string())?;
    let result = RuleEngine::validate(
        &model.modules,
        &model.components,
        &model.relations,
        &model.rules,
        &model.exemptions,
    );
    // LOCAL ALLOW 豁免候选（M3 规则编辑侧边栏裁决输入）
    let candidates = model
        .rules
        .iter()
        .filter(|r| r.r#type == RuleType::Allow && r.scope == RuleScope::Local)
        .filter_map(|r| Some((r.id.clone(), r.from.clone()?, r.to.clone()?)))
        .collect();
    Ok((result.violations, result.warnings, model.architecture_type, candidates))
}

fn violation_out(v: &Violation) -> serde_json::Value {
    json!({
        "rule_id": v.rule_id,
        "from": v.from,
        "to": v.to,
        "level": match v.level {
            ViolationLevel::New => "New",
            ViolationLevel::Known => "Known",
        },
        "message": v.message,
    })
}

pub async fn check(Query(p): Query<SpecParams>) -> Json<serde_json::Value> {
    let arch_path = api::resolve_arch_path(p.arch_path);
    let (violations, warnings, arch_type, candidates) = match load_and_validate(&arch_path) {
        Ok(x) => x,
        Err(e) => return Json(json!({ "success": false, "error": e })),
    };
    let project_id = api::project_id_of(&arch_path);
    let baseline_path = api::default_baseline_for(&arch_path, &project_id);

    let base = match Baseline::load(&baseline_path) {
        Ok(b) => b,
        Err(e) => return Json(json!({ "success": false, "error": format!("基线读取失败: {}", e) })),
    };

    let data = match base {
        Some(base) => {
            let (new, known) = base.diff(&violations);
            let resolved = base.resolved_count(&violations);
            json!({
                "architecture_type": arch_type,
                "total": violations.len(),
                "new_count": new.len(),
                "known_count": known.len(),
                "resolved_count": resolved,
                "warnings": warnings,
                "new_violations": new.iter().map(violation_out).collect::<Vec<_>>(),
                "known_violations": known.iter().map(violation_out).collect::<Vec<_>>(),
                "baseline_commit": base.commit,
                "has_baseline": true,
                "allow_candidates": candidates.iter().map(|(id, f, t)| json!({ "rule_id": id, "from": f, "to": t })).collect::<Vec<_>>(),
            })
        }
        None => {
            json!({
                "architecture_type": arch_type,
                "total": violations.len(),
                "new_count": violations.len(),
                "known_count": 0,
                "resolved_count": 0,
                "warnings": warnings,
                "new_violations": violations.iter().map(violation_out).collect::<Vec<_>>(),
                "known_violations": Vec::<serde_json::Value>::new(),
                "baseline_commit": serde_json::Value::Null,
                "has_baseline": false,
                "allow_candidates": candidates.iter().map(|(id, f, t)| json!({ "rule_id": id, "from": f, "to": t })).collect::<Vec<_>>(),
            })
        }
    };
    Json(json!({ "success": true, "data": data }))
}
