//! architecture.yaml 加载器 — 规约文件 → 领域 IR（M2 校验输入）
//!
//! 规约 schema：modules 嵌套 components（L2 模块内嵌 L3 组件）+ relations + rules + system。
//! 加载器把嵌套 schema 扁平化为领域 IR（Module/Component/Relation/Rule），供规则引擎校验。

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
