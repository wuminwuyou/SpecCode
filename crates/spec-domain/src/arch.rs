//! architecture.yaml 加载器 — 规约文件 → 领域 IR（M2 校验输入）
//!
//! 规约 schema：modules 嵌套 components（L2 模块内嵌 L3 组件）+ relations + rules + system。
//! 加载器把嵌套 schema 扁平化为领域 IR（Module/Component/Relation/Rule），供规则引擎校验。
//!
//! M3 豁免（2026-08-17）：豁免支持**独立文件** `<arch 同目录>/exemptions.yaml`（顶层数组），
//! `load_arch_with_exemptions` 加载时合并——架构师裁决写独立文件，不动 architecture.yaml
//! （规约本体是恢复产物，豁免是运行时裁决，分离避免破坏规约格式/注释）。

use std::path::Path;

use crate::ir::{Component, Exemption, Module, Relation, Rule};

/// 加载后的架构模型（规则引擎校验输入）
#[derive(Debug, Clone, Default)]
pub struct ArchModel {
    pub modules: Vec<Module>,
    pub components: Vec<Component>,
    pub relations: Vec<Relation>,
    pub rules: Vec<Rule>,
    /// 豁免（依赖级，判定前过滤；M3 架构师裁决写入）
    pub exemptions: Vec<Exemption>,
    /// 架构类型（system.type，如 layered / modular-domains）— 响应透传用
    pub architecture_type: Option<String>,
    pub project_id: String,
}

/// 从 architecture.yaml 文本解析为 ArchModel（仅规约驱动，不重扫代码）
pub fn parse_arch_yaml(yaml: &str) -> anyhow::Result<ArchModel> {
    let doc: ArchDoc = serde_yaml::from_str(yaml)
        .map_err(|e| anyhow::anyhow!("architecture.yaml 解析失败: {}", e))?;

    let mut modules = Vec::new();
    let mut components = Vec::new();
    for m in doc.modules {
        let module = Module {
            id: m.id.clone(),
            name: m.name,
            level: m.level,
            kind: m.kind,
            description: m.description,
        };
        for c in m.components {
            components.push(Component {
                id: c.id,
                name: c.name,
                module_id: module.id.clone(),
                packages: c.packages,
                description: c.description,
            });
        }
        modules.push(module);
    }

    Ok(ArchModel {
        modules,
        components,
        relations: doc.relations,
        rules: doc.rules,
        exemptions: doc.exemptions,
        architecture_type: doc.system.and_then(|s| s.r#type),
        project_id: doc.project_id.unwrap_or_else(|| "recovered".to_string()),
    })
}

/// 解析独立豁免文件（顶层数组：`- id / from / to / reason`）
pub fn parse_exemptions_yaml(yaml: &str) -> anyhow::Result<Vec<Exemption>> {
    serde_yaml::from_str(yaml).map_err(|e| anyhow::anyhow!("exemptions.yaml 解析失败: {}", e))
}

/// 合并豁免到模型（去重：同 from/to 不重复加）
pub fn merge_exemptions(model: &mut ArchModel, extra: Vec<Exemption>) {
    for e in extra {
        if !model.exemptions.contains(&e) {
            model.exemptions.push(e);
        }
    }
}

/// 加载规约 + 合并同目录 exemptions.yaml（M3 豁免裁决的加载入口）
///
/// 用途：guard-validate / eval / api/check 统一从这里加载，保证架构师裁决
/// 的豁免在代码级（hook/pre-commit）与规约级（/api/check）同时生效。
pub fn load_arch_with_exemptions(arch_path: &Path) -> anyhow::Result<ArchModel> {
    let yaml = std::fs::read_to_string(arch_path)
        .map_err(|e| anyhow::anyhow!("读取 {} 失败: {}", arch_path.display(), e))?;
    let mut model = parse_arch_yaml(&yaml)?;
    if let Some(dir) = arch_path.parent() {
        let ex_path = dir.join("exemptions.yaml");
        if ex_path.exists() {
            if let Ok(y) = std::fs::read_to_string(&ex_path) {
                if let Ok(extra) = parse_exemptions_yaml(&y) {
                    merge_exemptions(&mut model, extra);
                }
            }
        }
    }
    Ok(model)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_arch_with_exemptions_merges_file() {
        let dir = std::env::temp_dir().join("specode_arch_exempt_test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let arch_path = dir.join("architecture.yaml");
        let ex_path = dir.join("exemptions.yaml");
        std::fs::write(
            &arch_path,
            "system: { type: layered }\nproject_id: demo\nmodules: []\nrelations: []\nrules: []\n",
        )
        .unwrap();
        std::fs::write(
            &ex_path,
            "- id: e-1\n  from: c-1\n  to: c-2\n  reason: r\n",
        )
        .unwrap();
        let model = load_arch_with_exemptions(&arch_path).unwrap();
        assert_eq!(model.exemptions.len(), 1, "exemptions.yaml 应合并进模型");
        assert_eq!(model.exemptions[0].from, "c-1");
        assert_eq!(model.exemptions[0].to, "c-2");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

// ─── 内部 schema（承接「modules 嵌套 components」结构） ─────────

#[derive(serde::Deserialize)]
struct ArchDoc {
    #[serde(default)]
    modules: Vec<ArchModule>,
    #[serde(default)]
    relations: Vec<Relation>,
    #[serde(default)]
    rules: Vec<Rule>,
    #[serde(default)]
    exemptions: Vec<Exemption>,
    system: Option<SystemInfo>,
    #[serde(default)]
    project_id: Option<String>,
}

#[derive(serde::Deserialize)]
struct ArchModule {
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    level: Option<i32>,
    #[serde(default = "default_kind")]
    kind: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    components: Vec<ArchComponent>,
}

fn default_kind() -> String {
    "layer".to_string()
}

#[derive(serde::Deserialize)]
struct ArchComponent {
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    packages: Vec<String>,
    #[serde(default)]
    description: Option<String>,
}

#[derive(serde::Deserialize)]
struct SystemInfo {
    #[serde(rename = "type", default)]
    r#type: Option<String>,
}
