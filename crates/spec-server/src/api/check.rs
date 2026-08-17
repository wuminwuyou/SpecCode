//! 增量检查 API（技术设计 4.4）— POST /api/check
//!
//! M2 规约级校验：读 architecture.yaml → 规则引擎 validate（确定性 gate，零 LLM）
//! → 基线 diff 分 New（拦截）/ Known（存量技术债）。不重扫代码；
//! git changed-file 代码级增量扫描映射延 M4。

use axum::Json;
use serde_json::json;

use spec_domain::arch::parse_arch_yaml;
use spec_domain::baseline::Baseline;
use spec_domain::rule_engine::{RuleEngine, Violation, ViolationLevel};

use crate::api;

/// 读取默认 architecture.yaml → 规则引擎校验 → (违规, 告警, 架构类型)
pub(crate) fn load_and_validate() -> Result<(Vec<Violation>, Vec<String>, Option<String>), String> {
    let arch_path = api::default_arch();
    let yaml = std::fs::read_to_string(&arch_path)
        .map_err(|e| format!("读取 {} 失败: {}", arch_path.display(), e))?;
    let model = parse_arch_yaml(&yaml).map_err(|e| e.to_string())?;
    let result = RuleEngine::validate(
        &model.modules,
        &model.components,
        &model.relations,
        &model.rules,
        &model.exemptions,
    );
    Ok((result.violations, result.warnings, model.architecture_type))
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

pub async fn check() -> Json<serde_json::Value> {
    let (violations, warnings, arch_type) = match load_and_validate() {
        Ok(x) => x,
        Err(e) => return Json(json!({ "success": false, "error": e })),
    };
    let arch_path = api::default_arch();
    let project_id = api::project_id_of(&arch_path);
    let baseline_path = api::default_baseline_for(&arch_path, &project_id);

    match Baseline::load(&baseline_path) {
        Ok(Some(base)) => {
            let (new, known) = base.diff(&violations);
            let resolved = base.resolved_count(&violations);
            Json(json!({
                "success": true,
                "data": {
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
                }
            }))
        }
        Ok(None) => {
            // 无基线 → 全部 New（提示先建基线）
            Json(json!({
                "success": true,
                "data": {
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
                }
            }))
        }
        Err(e) => Json(json!({ "success": false, "error": format!("基线读取失败: {}", e) })),
    }
}
