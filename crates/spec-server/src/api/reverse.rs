//! 结构逆向 API（技术设计 4.1）— POST /api/reverse
//!
//! 输入源码根 → 轻量扫描（spec-scan）→ 结构逆向（spec-algo recover，自动视点）→ 返回规约 IR。

use axum::Json;
use serde::{Deserialize, Serialize};
use spec_algo::recover;
use spec_algo::skeleton::{SkeletonInput, SkelObject};
use spec_domain::ir::{Component, Module, Relation, Rule};
use spec_scan::scan::{scan_lite, ScanConfig};

#[derive(Deserialize)]
pub struct ReverseReq {
    pub source_root: String,
    #[serde(default)]
    pub roots: Vec<String>,
    #[serde(default)]
    pub excludes: Vec<String>,
}

#[derive(Serialize)]
pub struct ReverseResponse {
    pub modules: Vec<Module>,
    pub components: Vec<Component>,
    pub relations: Vec<Relation>,
    pub rules: Vec<Rule>,
    pub uncertainties: Vec<String>,
}

pub async fn reverse(Json(req): Json<ReverseReq>) -> Json<ReverseResponse> {
    let roots = if req.roots.is_empty() {
        vec!["src/main/java".to_string(), "java".to_string(), "src".to_string(), "app".to_string()]
    } else {
        req.roots
    };
    let cfg = ScanConfig { roots, excludes: req.excludes };

    let scan = match scan_lite(std::path::Path::new(&req.source_root), &cfg) {
        Ok(s) => s,
        Err(e) => {
            return Json(ReverseResponse {
                modules: vec![],
                components: vec![],
                relations: vec![],
                rules: vec![],
                uncertainties: vec![format!("scan error: {}", e)],
            })
        }
    };
    let input = SkeletonInput {
        objects: scan
            .objects
            .iter()
            .map(|o| SkelObject { id: o.id.clone(), path: o.rel_path.clone(), lang: o.lang.clone() })
            .collect(),
        deps: scan.deps.clone(),
    };
    let ir = recover(&input);
    Json(ReverseResponse {
        modules: ir.modules,
        components: ir.components,
        relations: ir.relations,
        rules: ir.rules,
        uncertainties: ir.uncertainties,
    })
}
