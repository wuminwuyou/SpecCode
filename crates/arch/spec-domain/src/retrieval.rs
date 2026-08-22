//! 规约检索内核（M2.5 前置 / Agent 约束层教 §3.2.3）
//!
//! 输入文件路径 → 输出所属模块 + 相关规则 + 相关豁免（YAML 原切片）。
//! 检索是纯过滤：数据全在 architecture.yaml（modules 嵌套 components + packages + rules from/to），
//! 不翻译成其他格式——agent 和人共同消费同一 YAML。

use crate::arch::ArchModel;
use crate::ir::{Component, Exemption, Module, Rule, RuleScope};

/// 检索结果（模块 + 组件 + 相关规则 + 相关豁免）
#[derive(Debug, Clone, Default)]
pub struct RetrievalResult {
    pub file_path: String,
    pub module: Option<Module>,
    pub component: Option<Component>,
    pub rules: Vec<Rule>,
    pub exemptions: Vec<Exemption>,
}

/// 文件路径 → 归一化键（strip 源码根 + 扩展名）
///
/// `test/UnibridgeBackend/src/main/java/com/unibridge/backend/domain/auth/AuthService.java`
/// → `com/unibridge/backend/domain/auth/AuthService`
fn file_key(file_path: &str) -> String {
    let p = file_path.replace('\\', "/");
    let without_ext = p
        .rsplit_once('.')
        .map(|(a, _)| a)
        .unwrap_or(&p)
        .to_string();
    for root in ["/src/main/java/", "/src/java/", "/java/", "/src/", "/app/"] {
        if let Some(idx) = without_ext.rfind(root) {
            return without_ext[idx + root.len()..].to_string();
        }
    }
    without_ext
}

/// 分段（包用 `.`，路径用 `/`，统一按分隔符切）
fn segs(s: &str) -> Vec<String> {
    s.split(['.', '/'])
        .filter(|x| !x.is_empty())
        .map(|x| x.to_string())
        .collect()
}

/// 文件路径 → 组件（精确匹配 packages，失败则最长包前缀回退）
pub fn resolve_component(arch: &ArchModel, file_path: &str) -> Option<Component> {
    let key = file_key(file_path);
    let key_segs = segs(&key);

    // 1. 精确匹配：package 分段 == key 分段
    if let Some(c) = arch.components.iter().find(|c| {
        c.packages.iter().any(|p| segs(p) == key_segs)
    }) {
        return Some(c.clone());
    }

    // 2. 最长公共前缀回退：package 与 key 共享最长前缀（未收录的新文件/包级条目）。
    //    要求 lcp >= 2（至少共享包域前两段，避免过度泛化）且 lcp < key 全段（否则上面已精确命中）。
    arch.components
        .iter()
        .filter_map(|c| {
            let best = c
                .packages
                .iter()
                .filter_map(|p| {
                    let ps = segs(p);
                    let lcp = ps.iter().zip(&key_segs).take_while(|(a, b)| a == b).count();
                    if lcp >= 2 && lcp < key_segs.len() {
                        Some(lcp)
                    } else {
                        None
                    }
                })
                .max();
            best.map(|len| (len, c))
        })
        .max_by_key(|(len, _)| *len)
        .map(|(_, c)| c.clone())
}

/// 类全名/包前缀（FQN）→ 组件（精确匹配 packages + 最长公共前缀回退）
///
/// 输入可以是完整类全名（import 目标 `com.demo.application.App`），
/// 也可以是包前缀（package 声明 `com.demo.domain`）。回退条件：一方是另一方的前缀
/// （min 长度 == 公共前缀长度），score = 公共前缀长度，取最具体的组件。
pub fn resolve_fqn(arch: &ArchModel, fqn: &str) -> Option<Component> {
    let key_segs = segs(fqn);
    if let Some(c) = arch
        .components
        .iter()
        .find(|c| c.packages.iter().any(|p| segs(p) == key_segs))
    {
        return Some(c.clone());
    }
    arch.components
        .iter()
        .filter_map(|c| {
            let best = c
                .packages
                .iter()
                .filter_map(|p| {
                    let ps = segs(p);
                    let lcp = ps.iter().zip(&key_segs).take_while(|(a, b)| a == b).count();
                    // 一方完全包含另一方的共同前缀（文件路径场景 package 更短；
                    // package 声明场景 key 更短）——两条方向都算
                    if lcp >= 2 && lcp == ps.len().min(key_segs.len()) {
                        Some(lcp)
                    } else {
                        None
                    }
                })
                .max();
            best.map(|len| (len, c))
        })
        .max_by_key(|(len, _)| *len)
        .map(|(_, c)| c.clone())
}

/// 涉及某模块/组件的规则：GLOBAL 按模块 id、LOCAL 按组件 id 匹配；SEMANTIC 全局相关
pub fn relevant_rules(
    arch: &ArchModel,
    module_id: &str,
    component_id: Option<&str>,
) -> Vec<Rule> {
    arch.rules
        .iter()
        .filter(|r| match (r.scope, &r.from, &r.to) {
            (RuleScope::Global, Some(f), Some(t)) => f == module_id || t == module_id,
            (RuleScope::Local, Some(f), Some(t)) => {
                component_id.is_some()
                    && (f == component_id.unwrap() || t == component_id.unwrap())
            }
            _ => false,
        })
        .cloned()
        .collect()
}

/// 检索入口：文件路径 → RetrievalResult
pub fn retrieve(arch: &ArchModel, file_path: &str) -> RetrievalResult {
    let component = resolve_component(arch, file_path);
    let module = component
        .as_ref()
        .and_then(|c| arch.modules.iter().find(|m| m.id == c.module_id).cloned());
    let rules = match (&module, &component) {
        (Some(m), Some(c)) => relevant_rules(arch, &m.id, Some(&c.id)),
        (Some(m), None) => relevant_rules(arch, &m.id, None),
        _ => Vec::new(),
    };
    let exemptions = component
        .as_ref()
        .map(|c| {
            arch.exemptions
                .iter()
                .filter(|e| e.from == c.id || e.to == c.id)
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    RetrievalResult {
        file_path: file_path.to_string(),
        module,
        component,
        rules,
        exemptions,
    }
}

/// 序列化为 YAML 切片（原格式，agent/人共同消费）
pub fn serialize_slice(result: &RetrievalResult) -> String {
    let mut out = String::new();
    out.push_str(&format!("file: {}\n", result.file_path));
    out.push_str("module:\n");
    match &result.module {
        Some(m) => out.push_str(&format!(
            "  id: {}\n  name: {}\n  level: {}\n  kind: {}\n",
            m.id,
            m.name,
            m.level.map(|l| l.to_string()).unwrap_or_else(|| "null".into()),
            m.kind
        )),
        None => out.push_str("  id: null\n  reason: 未匹配到模块\n"),
    }
    out.push_str("component:\n");
    match &result.component {
        Some(c) => out.push_str(&format!("  id: {}\n  name: {}\n", c.id, c.name)),
        None => out.push_str("  id: null\n"),
    }
    if !result.rules.is_empty() {
        out.push_str("rules:\n");
        for r in &result.rules {
            out.push_str(&format!(
                "  - id: {}\n    type: {}\n    scope: {}\n    from: {}\n    to: {}\n    description: {}\n",
                r.id,
                format!("{:?}", r.r#type).to_uppercase(),
                format!("{:?}", r.scope).to_uppercase(),
                r.from.clone().unwrap_or_default(),
                r.to.clone().unwrap_or_default(),
                r.description.clone().unwrap_or_default(),
            ));
        }
    }
    if !result.exemptions.is_empty() {
        out.push_str("exemptions:\n");
        for e in &result.exemptions {
            out.push_str(&format!(
                "  - id: {}\n    from: {}\n    to: {}\n    reason: {}\n",
                e.id,
                e.from,
                e.to,
                e.reason.clone().unwrap_or_default()
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::{Exemption, Module, Rule, RuleType};
    use crate::spec_engine::rule_fingerprint;

    fn sample_arch() -> ArchModel {
        ArchModel {
            modules: vec![
                Module { id: "m-1".into(), name: "application".into(), level: Some(0), kind: "layer".into(), description: None },
                Module { id: "m-2".into(), name: "domain".into(), level: Some(1), kind: "layer".into(), description: None },
                Module { id: "m-3".into(), name: "infrastructure".into(), level: Some(2), kind: "layer".into(), description: None },
            ],
            components: vec![
                Component { id: "c-1".into(), name: "App".into(), module_id: "m-1".into(), packages: vec!["com.demo.application.App".into()], description: None },
                Component { id: "c-2".into(), name: "Service".into(), module_id: "m-2".into(), packages: vec!["com.demo.domain.Service".into()], description: None },
                Component { id: "c-3".into(), name: "Repo".into(), module_id: "m-3".into(), packages: vec!["com.demo.infra.Repo".into()], description: None },
            ],
            relations: vec![],
            rules: vec![
                Rule { id: "r-g-001".into(), scope: crate::ir::RuleScope::Global, r#type: RuleType::Deny, from: Some("m-3".into()), to: Some("m-2".into()), description: Some("m-3 不能依赖 m-2".into()), text: None },
                Rule { id: "r-g-002".into(), scope: crate::ir::RuleScope::Global, r#type: RuleType::Deny, from: Some("m-2".into()), to: Some("m-1".into()), description: Some("m-2 不能依赖 m-1".into()), text: None },
                Rule { id: "r-l-001".into(), scope: crate::ir::RuleScope::Local, r#type: RuleType::Allow, from: Some("c-2".into()), to: Some("c-1".into()), description: Some("豁免候选".into()), text: None },
            ],
            exemptions: vec![
                Exemption { id: "e-1".into(), from: "c-2".into(), to: "c-1".into(), reason: Some("架构师裁决".into()) },
            ],
            architecture_type: Some("layered".into()),
            project_id: "demo".into(),
        }
    }

    #[test]
    fn resolve_known_file_exact() {
        let arch = sample_arch();
        // 精确匹配：com.demo.domain.Service
        let c = resolve_component(&arch, "src/main/java/com/demo/domain/Service.java").unwrap();
        assert_eq!(c.id, "c-2");
        assert_eq!(c.module_id, "m-2");
    }

    #[test]
    fn resolve_unlisted_file_prefix_fallback() {
        let arch = sample_arch();
        // 未收录文件但包前缀命中 → com.demo.domain 前缀 → c-2（最长前缀）
        let c = resolve_component(&arch, "src/main/java/com/demo/domain/NewFile.java").unwrap();
        assert_eq!(c.id, "c-2");
    }

    #[test]
    fn resolve_unknown_path_none() {
        let arch = sample_arch();
        // 未知路径 → None（不崩溃）
        assert!(resolve_component(&arch, "unknown/foo.txt").is_none());
    }

    #[test]
    fn retrieve_rules_and_exemptions() {
        let arch = sample_arch();
        let r = retrieve(&arch, "src/main/java/com/demo/domain/Service.java");
        assert_eq!(r.module.as_ref().unwrap().id, "m-2");
        assert_eq!(r.component.as_ref().unwrap().id, "c-2");
        // 涉及 domain 的规则（作为源或受保护目标都相关）：
        //   r-g-002（domain→application，domain 是源）
        //   r-g-001（infrastructure→domain，domain 是受保护目标）
        //   r-l-001（LOCAL c-2→c-1）
        let ids: Vec<&str> = r.rules.iter().map(|x| x.id.as_str()).collect();
        assert!(ids.contains(&"r-g-001"));
        assert!(ids.contains(&"r-g-002"));
        assert!(ids.contains(&"r-l-001"));
        // 豁免
        assert_eq!(r.exemptions.len(), 1);
        assert_eq!(r.exemptions[0].id, "e-1");
    }

    #[test]
    fn serialize_slice_contains_module_and_rule() {
        let arch = sample_arch();
        let r = retrieve(&arch, "src/main/java/com/demo/domain/Service.java");
        let yaml = serialize_slice(&r);
        assert!(yaml.contains("file:"));
        assert!(yaml.contains("id: m-2"));
        assert!(yaml.contains("r-g-002"));
        assert!(yaml.contains("DENY"));
    }

    #[test]
    fn fingerprint_stability() {
        // 保证指纹函数仍可被检索测试引用（不产生未使用警告）
        let arch = sample_arch();
        let _ = rule_fingerprint(&arch.rules[0]);
    }
}
