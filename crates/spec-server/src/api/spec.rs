//! 规约管理 API（M3）— GET/PUT /api/spec + POST /api/spec/edit
//!
//! - GET /api/spec：读 architecture.yaml + hash（供 Monaco 编辑 + 冲突检测）
//! - PUT /api/spec：写回（base_hash ≠ 当前 → conflict 冲突）
//! - POST /api/spec/edit：结构化编辑（rename/delete/move 组件/模块，画布操作 → 服务端改规约）

use axum::{extract::Query, Json};
use serde::Deserialize;
use serde_json::json;

use crate::api;

#[derive(Deserialize)]
pub struct SpecParams {
    #[serde(default)]
    pub arch_path: Option<String>,
}

fn hash_of(s: &str) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    format!("{:x}", h.finish())
}

/// GET /api/spec → { yaml, hash }
pub async fn get_spec(Query(p): Query<SpecParams>) -> Json<serde_json::Value> {
    let arch_path = api::resolve_arch_path(p.arch_path);
    match std::fs::read_to_string(&arch_path) {
        Ok(yaml) => Json(json!({
            "success": true,
            "data": { "yaml": yaml, "hash": hash_of(&yaml), "path": arch_path.display().to_string() }
        })),
        Err(e) => Json(json!({ "success": false, "error": format!("读取 {} 失败: {}", arch_path.display(), e) })),
    }
}

#[derive(Deserialize)]
pub struct SaveSpecRequest {
    pub yaml: String,
    #[serde(default)]
    pub base_hash: Option<String>,
}

/// PUT /api/spec → 写回规约 + 返回新 hash；base_hash 冲突 → conflict（前端弹覆盖/重新加载）
pub async fn save_spec(
    Query(p): Query<SpecParams>,
    Json(req): Json<SaveSpecRequest>,
) -> Json<serde_json::Value> {
    let arch_path = api::resolve_arch_path(p.arch_path);
    if let Some(base) = &req.base_hash {
        if let Ok(cur) = std::fs::read_to_string(&arch_path) {
            if hash_of(&cur) != *base {
                return Json(json!({
                    "success": false,
                    "conflict": true,
                    "current_hash": hash_of(&cur),
                    "error": "规约已被修改（hash 不匹配）——覆盖或重新加载"
                }));
            }
        }
    }
    if let Some(parent) = arch_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    match std::fs::write(&arch_path, &req.yaml) {
        Ok(_) => Json(json!({
            "success": true,
            "data": { "hash": hash_of(&req.yaml), "path": arch_path.display().to_string() }
        })),
        Err(e) => Json(json!({ "success": false, "error": format!("保存失败: {}", e) })),
    }
}

// ---------- 画布结构化编辑（B2：rename / delete / move 组件/模块） ----------

#[derive(Deserialize)]
pub struct EditSpecRequest {
    #[serde(default)]
    pub arch_path: Option<String>,
    #[serde(default)]
    pub rename: Option<RenameOp>,
    #[serde(default)]
    pub delete: Option<DeleteOp>,
    #[serde(default)]
    pub r#move: Option<MoveOp>,
}

#[derive(Deserialize)]
pub struct RenameOp {
    pub id: String,
    pub new_name: String,
}
#[derive(Deserialize)]
pub struct DeleteOp {
    pub id: String,
}
#[derive(Deserialize)]
pub struct MoveOp {
    pub id: String,
    pub target_module: String,
}

/// POST /api/spec/edit → 服务端结构化编辑 architecture.yaml，返回新 yaml
pub async fn edit_spec(Json(req): Json<EditSpecRequest>) -> Json<serde_json::Value> {
    let arch_path = api::resolve_arch_path(req.arch_path);
    let yaml = match std::fs::read_to_string(&arch_path) {
        Ok(y) => y,
        Err(e) => return Json(json!({ "success": false, "error": format!("读取失败: {}", e) })),
    };
    let mut doc: serde_yaml::Value = match serde_yaml::from_str(&yaml) {
        Ok(v) => v,
        Err(e) => return Json(json!({ "success": false, "error": format!("YAML 解析失败: {}", e) })),
    };
    if let Some(op) = &req.rename {
        apply_rename(&mut doc, op);
    }
    if let Some(op) = &req.delete {
        apply_delete(&mut doc, op);
    }
    if let Some(op) = &req.r#move {
        apply_move(&mut doc, op);
    }
    let out = match serde_yaml::to_string(&doc) {
        Ok(s) => s,
        Err(e) => return Json(json!({ "success": false, "error": format!("序列化失败: {}", e) })),
    };
    match std::fs::write(&arch_path, &out) {
        Ok(_) => Json(json!({ "success": true, "data": { "yaml": out } })),
        Err(e) => Json(json!({ "success": false, "error": format!("保存失败: {}", e) })),
    }
}

fn modules_mut(doc: &mut serde_yaml::Value) -> Option<&mut Vec<serde_yaml::Value>> {
    doc.as_mapping_mut()?
        .get_mut("modules")?
        .as_sequence_mut()
}

/// 重命名：匹配 module 或 component 的 id → 改 name
fn apply_rename(doc: &mut serde_yaml::Value, op: &RenameOp) {
    let Some(modules) = modules_mut(doc) else { return };
    for m in modules.iter_mut() {
        if m.get("id").and_then(|v| v.as_str()) == Some(op.id.as_str()) {
            m["name"] = serde_yaml::Value::String(op.new_name.clone());
            return;
        }
        if let Some(comps) = m.get_mut("components").and_then(|c| c.as_sequence_mut()) {
            for c in comps.iter_mut() {
                if c.get("id").and_then(|v| v.as_str()) == Some(op.id.as_str()) {
                    c["name"] = serde_yaml::Value::String(op.new_name.clone());
                    return;
                }
            }
        }
    }
}

/// 删除：移除组件/模块 + 相关 relation/rule（from/to 引用该 id 的）
fn apply_delete(doc: &mut serde_yaml::Value, op: &DeleteOp) {
    let Some(modules) = modules_mut(doc) else { return };
    modules.retain(|m| m.get("id").and_then(|v| v.as_str()) != Some(op.id.as_str()));
    for m in modules.iter_mut() {
        if let Some(comps) = m.get_mut("components").and_then(|c| c.as_sequence_mut()) {
            comps.retain(|c| c.get("id").and_then(|v| v.as_str()) != Some(op.id.as_str()));
        }
    }
    remove_rel_rule(doc, &op.id);
}

/// 归属移动：组件 → 目标模块
fn apply_move(doc: &mut serde_yaml::Value, op: &MoveOp) {
    let Some(modules) = modules_mut(doc) else { return };
    let mut comp: Option<serde_yaml::Value> = None;
    for m in modules.iter_mut() {
        if let Some(comps) = m.get_mut("components").and_then(|c| c.as_sequence_mut()) {
            if let Some(i) = comps
                .iter()
                .position(|c| c.get("id").and_then(|v| v.as_str()) == Some(op.id.as_str()))
            {
                comp = Some(comps.remove(i));
                break;
            }
        }
    }
    if let Some(c) = comp {
        for m in modules.iter_mut() {
            if m.get("id").and_then(|v| v.as_str()) == Some(op.target_module.as_str()) {
                if m.get("components").is_none() {
                    m["components"] = serde_yaml::Value::Sequence(vec![]);
                }
                if let Some(s) = m.get_mut("components").and_then(|c| c.as_sequence_mut()) {
                    s.push(c);
                }
                break;
            }
        }
    }
}

/// 删除组件/模块时：清理相关 relation / rule（from 或 to 引用该 id）
fn remove_rel_rule(doc: &mut serde_yaml::Value, id: &str) {
    let m = match doc.as_mapping_mut() {
        Some(m) => m,
        None => return,
    };
    if let Some(rels) = m.get_mut("relations").and_then(|r| r.as_sequence_mut()) {
        rels.retain(|r| {
            r.get("from").and_then(|v| v.as_str()) != Some(id)
                && r.get("to").and_then(|v| v.as_str()) != Some(id)
        });
    }
    if let Some(rules) = m.get_mut("rules").and_then(|r| r.as_sequence_mut()) {
        rules.retain(|r| {
            r.get("from").and_then(|v| v.as_str()) != Some(id)
                && r.get("to").and_then(|v| v.as_str()) != Some(id)
        });
    }
}
