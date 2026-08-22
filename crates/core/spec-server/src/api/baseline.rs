//! 基线管理 API — POST /api/baseline（建基线）/ POST /api/rebase（更新基线）
//!
//! 建基线 = 当前违规快照为已知（存量技术债）；rebase = 覆盖为当前状态（逐步收敛）。

use axum::Json;
use serde_json::json;

use spec_domain::baseline::Baseline;

use crate::api;
use crate::git;

pub async fn create_baseline() -> Json<serde_json::Value> {
    build_baseline().await
}

pub async fn rebase() -> Json<serde_json::Value> {
    build_baseline().await
}

async fn build_baseline() -> Json<serde_json::Value> {
    let (violations, _warnings, _arch_type, _candidates) =
        match crate::api::check::load_and_validate(&crate::api::default_arch()) {
        Ok(x) => x,
        Err(e) => return Json(json!({ "success": false, "error": e })),
    };
    let arch_path = api::default_arch();
    let project_dir = api::project_dir_of(&arch_path);
    let project_id = api::project_id_of(&arch_path);
    let commit = git::current_commit(&project_dir).unwrap_or_else(|| "no-git".to_string());
    let path = api::default_baseline_for(&arch_path, &project_id);

    let mut baseline = Baseline::build(&violations, &project_id, &commit);
    // 时序统一：rebase 时对比旧基线生成变更事件（ADDED/REMOVED），随基线保存（审计轨迹）
    let mut new_keys: Vec<String> = violations.iter().map(|v| v.key()).collect();
    new_keys.sort();
    new_keys.dedup();
    match Baseline::load(&path) {
        Ok(Some(old)) => {
            let mut events = old.events.clone();
            events.extend(old.diff_events(&new_keys, &commit));
            baseline.events = events;
        }
        _ => {
            // 首次建基线：快照，不产生变更事件
            baseline.events = Vec::new();
        }
    }

    match baseline.save(&path) {
        Ok(_) => Json(json!({
            "success": true,
            "data": {
                "project_id": project_id,
                "commit": commit,
                "known_count": baseline.known_violations.len(),
                "events_count": baseline.events.len(),
                "path": path.display().to_string(),
            }
        })),
        Err(e) => Json(json!({ "success": false, "error": format!("基线保存失败: {}", e) })),
    }
}
