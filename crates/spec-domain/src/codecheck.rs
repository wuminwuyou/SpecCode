//! 代码级违规判定（M2.5 /guard/validate 内核）
//!
//! 输入：architecture.yaml（规约）+ 变更文件路径 + 该文件提取的 imports
//! 判定：文件所属模块 → 每条 import 目标模块 → 检查 (文件模块 → 目标模块) 是否命中 GLOBAL DENY
//! 复用：retrieval（文件/类全名 → 组件 → 模块）+ rules 的 GLOBAL DENY 语义。

use crate::arch::ArchModel;
use crate::ir::{Component, Module, RuleScope, RuleType};
use crate::retrieval;

/// 代码级违规（import 级）
#[derive(Debug, Clone)]
pub struct CodeViolation {
    pub rule_id: String,
    /// 文件所属模块 id（依赖源）
    pub from: String,
    /// import 目标模块 id（依赖目标）
    pub to: String,
    /// 文件所属组件 id（M3 豁免的精确粒度——组件级豁免用）
    pub from_comp: String,
    /// 目标组件 id（M3 豁免的精确粒度）
    pub to_comp: String,
    /// 违规文件路径
    pub from_file: String,
    /// 违规依赖目标（全限定类名；B3 起来自 import/extends/implements/全限定名引用）
    pub import: String,
    /// 规则描述
    pub message: String,
    /// 信号分级（信号出口 §3.5）：结构违规 → CRITICAL（硬拦）；语义不合规 → WARNING（软）
    pub severity: String,
}

/// 文件所属组件：优先按路径解析（源码树内文件），失败用 package 声明前缀兜底（新文件/临时路径）
fn file_component(arch: &ArchModel, file_path: &str, package_hint: Option<&str>) -> Option<Component> {
    if let Some(c) = retrieval::resolve_component(arch, file_path) {
        return Some(c);
    }
    if let Some(pkg) = package_hint {
        if let Some(c) = retrieval::resolve_fqn(arch, pkg) {
            return Some(c);
        }
    }
    None
}

/// 文件所属模块（从组件推）
fn file_module(arch: &ArchModel, file_path: &str, package_hint: Option<&str>) -> Option<Module> {
    file_component(arch, file_path, package_hint)
        .and_then(|c| arch.modules.iter().find(|m| m.id == c.module_id).cloned())
}

/// 检查一个文件的依赖目标集合（B3：import/extends/implements/全限定名 聚合）是否违反 GLOBAL DENY
///
/// 仅判定**跨模块且命中 DENY 规则**的依赖目标（同模块依赖不算违规；
/// 目标未归属任何模块 → 无法判定，跳过）。
/// **M3 豁免**：命中 DENY 后判定前过滤（组件对优先、模块对兜底，与 rule_engine 语义一致）。
/// `package_hint`：文件 package 声明（新文件不在源码树时用于解析所属模块）。
/// `deps`：依赖目标的全限定类名（提取端 spec_scan::extract_deps 产出，判定与提取分离——
/// 后续 tree-sitter 提取器只替换提取端，本判定层不变）。
pub fn check_dependencies(
    arch: &ArchModel,
    file_path: &str,
    package_hint: Option<&str>,
    deps: &[String],
) -> Vec<CodeViolation> {
    let file_comp = match file_component(arch, file_path, package_hint) {
        Some(c) => c,
        None => return Vec::new(), // 文件不属于任何组件 → 无法判定
    };
    let file_module = match arch.modules.iter().find(|m| m.id == file_comp.module_id) {
        Some(m) => m.clone(),
        None => return Vec::new(),
    };

    let mut violations = Vec::new();
    for dep in deps {
        let target = match retrieval::resolve_fqn(arch, dep) {
            Some(c) => c,
            None => continue, // 目标未归属任何模块 → 跳过
        };
        if target.module_id == file_module.id {
            continue; // 同模块依赖不算违规
        }
        let target_module = match arch.modules.iter().find(|m| m.id == target.module_id) {
            Some(m) => m,
            None => continue,
        };
        // 命中 GLOBAL DENY（from=文件模块, to=目标模块）
        for rule in &arch.rules {
            if rule.scope != RuleScope::Global || rule.r#type != RuleType::Deny {
                continue;
            }
            if rule.from.as_deref() == Some(file_module.id.as_str())
                && rule.to.as_deref() == Some(target_module.id.as_str())
            {
                // M3 豁免：判定前过滤（组件对优先、模块对兜底）
                let exempt = arch.exemptions.iter().any(|e| {
                    (e.from == file_comp.id && e.to == target.id)
                        || (e.from == file_module.id && e.to == target_module.id)
                });
                if exempt {
                    continue;
                }
                violations.push(CodeViolation {
                    rule_id: rule.id.clone(),
                    from: file_module.id.clone(),
                    to: target_module.id.clone(),
                    from_comp: file_comp.id.clone(),
                    to_comp: target.id.clone(),
                    from_file: file_path.to_string(),
                    import: dep.clone(),
                    message: rule.description.clone().unwrap_or_default(),
                    severity: "CRITICAL".to_string(), // 结构违规（DENY）→ 硬拦
                });
            }
        }
    }
    violations
}

/// 兼容封装（B1 import 级 / B2 hook `--imports` 路径）：判定逻辑同 check_dependencies
pub fn check_imports(
    arch: &ArchModel,
    file_path: &str,
    package_hint: Option<&str>,
    imports: &[String],
) -> Vec<CodeViolation> {
    check_dependencies(arch, file_path, package_hint, imports)
}

/// 序列化为 YAML 输出（guard-validate CLI / agent 消费）
pub fn serialize_violations(violations: &[CodeViolation]) -> String {
    if violations.is_empty() {
        return "violations: []\n".to_string();
    }
    let mut out = String::new();
    out.push_str(&format!("violations: {}\n", violations.len()));
    for v in violations {
        out.push_str(&format!(
            "  - rule_id: {}\n    severity: {}\n    from: {}\n    to: {}\n    from_component: {}\n    to_component: {}\n    file: {}\n    import: {}\n    message: {}\n",
            v.rule_id, v.severity, v.from, v.to, v.from_comp, v.to_comp, v.from_file, v.import, v.message
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arch::ArchModel;
    use crate::ir::{Exemption, Module, Rule, RuleType};

    fn sample_arch() -> ArchModel {
        ArchModel {
            modules: vec![
                Module { id: "m-1".into(), name: "application".into(), level: Some(0), kind: "layer".into(), description: None },
                Module { id: "m-2".into(), name: "domain".into(), level: Some(1), kind: "layer".into(), description: None },
                Module { id: "m-3".into(), name: "infrastructure".into(), level: Some(2), kind: "layer".into(), description: None },
            ],
            components: vec![
                crate::ir::Component { id: "c-1".into(), name: "App".into(), module_id: "m-1".into(), packages: vec!["com.demo.application.App".into()], description: None },
                crate::ir::Component { id: "c-2".into(), name: "Service".into(), module_id: "m-2".into(), packages: vec!["com.demo.domain.Service".into()], description: None },
                crate::ir::Component { id: "c-3".into(), name: "Repo".into(), module_id: "m-3".into(), packages: vec!["com.demo.infra.Repo".into()], description: None },
            ],
            relations: vec![],
            rules: vec![
                Rule { id: "r-g-001".into(), scope: RuleScope::Global, r#type: RuleType::Deny, from: Some("m-3".into()), to: Some("m-2".into()), description: Some("infrastructure 不能依赖 domain".into()), text: None },
                Rule { id: "r-g-002".into(), scope: RuleScope::Global, r#type: RuleType::Deny, from: Some("m-2".into()), to: Some("m-1".into()), description: Some("domain 不能依赖 application".into()), text: None },
            ],
            exemptions: vec![],
            architecture_type: Some("layered".into()),
            project_id: "demo".into(),
        }
    }

    #[test]
    fn catches_forbidden_import() {
        let arch = sample_arch();
        // domain 文件 import application 类 → 命中 r-g-002
        let file = "src/main/java/com/demo/domain/Service.java";
        let imports = vec!["com.demo.application.App".to_string()];
        let vs = check_imports(&arch, file, None, &imports);
        assert_eq!(vs.len(), 1);
        assert_eq!(vs[0].rule_id, "r-g-002");
        assert_eq!(vs[0].from, "m-2");
        assert_eq!(vs[0].to, "m-1");
    }

    #[test]
    fn allows_normal_import() {
        let arch = sample_arch();
        // domain 文件 import infrastructure 类（向下依赖，正常）
        let file = "src/main/java/com/demo/domain/Service.java";
        let imports = vec!["com.demo.infra.Repo".to_string()];
        let vs = check_imports(&arch, file, None, &imports);
        assert!(vs.is_empty());
    }

    #[test]
    fn skips_unknown_target() {
        let arch = sample_arch();
        // import 目标未归属任何模块 → 跳过（不误报）
        let file = "src/main/java/com/demo/domain/Service.java";
        let imports = vec!["org.thirdparty.Unknown".to_string()];
        let vs = check_imports(&arch, file, None, &imports);
        assert!(vs.is_empty());
    }

    #[test]
    fn skips_same_module_import() {
        let arch = sample_arch();
        // 同模块 import → 不算违规
        let file = "src/main/java/com/demo/domain/Service.java";
        let imports = vec!["com.demo.domain.Other".to_string()];
        let vs = check_imports(&arch, file, None, &imports);
        assert!(vs.is_empty());
    }

    #[test]
    fn exemption_filters_violation() {
        let mut arch = sample_arch();
        arch.exemptions = vec![Exemption {
            id: "e-1".into(),
            from: "c-2".into(),
            to: "c-1".into(),
            reason: Some("架构师裁决".into()),
        }];
        // domain 文件 import application 类（命中 r-g-002），但豁免 (c-2→c-1) → 应放行
        let file = "src/main/java/com/demo/domain/Service.java";
        let imports = vec!["com.demo.application.App".to_string()];
        let vs = check_imports(&arch, file, None, &imports);
        assert!(vs.is_empty(), "豁免 (c-2→c-1) 应过滤违规，实际: {:?}", vs);
    }

    #[test]
    fn module_level_exemption_filters() {
        let mut arch = sample_arch();
        arch.exemptions = vec![Exemption {
            id: "e-2".into(),
            from: "m-2".into(),
            to: "m-1".into(),
            reason: Some("模块级豁免".into()),
        }];
        let file = "src/main/java/com/demo/domain/Service.java";
        let imports = vec!["com.demo.application.App".to_string()];
        let vs = check_imports(&arch, file, None, &imports);
        assert!(vs.is_empty(), "模块级豁免 (m-2→m-1) 应过滤违规");
    }

    #[test]
    fn package_hint_resolves_module_for_new_file() {
        let arch = sample_arch();
        // 新文件在临时路径（无源码根），但 package 声明兜底解析到 domain
        let file = "/tmp/new/Service.java";
        let package = Some("com.demo.domain");
        let imports = vec!["com.demo.application.App".to_string()];
        let vs = check_imports(&arch, file, package, &imports);
        assert_eq!(vs.len(), 1);
        assert_eq!(vs[0].rule_id, "r-g-002");
    }
}
