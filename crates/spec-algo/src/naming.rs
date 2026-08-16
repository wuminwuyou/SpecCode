//! 基础命名（纯算法，非 LLM）
//!
//! 从对象信号（类全名/包路径）提炼可读的 L2 模块名 / L3 组件名 / description，
//! 使纯算法产物对用户可读——不是「一堆编号」。
//! 语义命名（如「Owner API」）仍是架构师/LLM 的职责，本模块只做「基础可读名」。

/// 命名角色：类名后缀 → 语义角色标签
///
/// 优先级说明：request/response/dto 在 entity 之前——`EntityCreateRequest` 是 DTO 而非
/// 实体（含 request 后缀）；纯实体类（SystemAdmin/Owner）无后缀、靠包路径识别，属语义命名范畴。
pub fn role_of(id: &str) -> &'static str {
    let l = id.to_lowercase();
    if l.contains("controller") {
        "Controller"
    } else if l.contains("repository") || l.contains("dao") || l.contains("mapper") {
        "Repository"
    } else if l.contains("service") {
        "Service"
    } else if l.contains("dto") || l.contains("vo") || l.contains("request") || l.contains("response") || l.contains("form") {
        "DTO"
    } else if l.contains("entity") || l.contains("model") || l.contains("domain") {
        "Entity"
    } else if l.contains("config") || l.contains("properties") {
        "Config"
    } else if l.contains("exception") || l.contains("error") {
        "Exception"
    } else if l.contains("util") || l.contains("helper") || l.contains("constant") {
        "Util"
    } else {
        "Component"
    }
}

/// 是否为「角色包段」（controller/service/repository 等，非业务域）
fn is_role_segment(seg: &str) -> bool {
    let l = seg.to_lowercase();
    matches!(
        l.as_str(),
        "controller" | "service" | "repository" | "dao" | "mapper"
            | "entity" | "model" | "domain" | "config" | "dto" | "vo"
            | "util" | "helper" | "exception" | "error" | "aop" | "filter"
            | "security" | "shared" | "impl"
    )
}

/// 是否为「语言根/框架段」（无业务语义，命名时跳过）
fn is_ignored_root(seg: &str) -> bool {
    let l = seg.to_lowercase();
    matches!(
        l.as_str(),
        "com" | "org" | "java" | "javax" | "net" | "io" | "cn" | "backend"
            | "springframework" | "sample" | "samples" | "unibridge"
            | "apache" | "catalina" | "jhipster" | "main" | "webapp" | "app" | "src"
    )
}

/// 业务域：一组类全名的公共包前缀中，最后一个「有业务语义」的段
///
/// 例：`com.unibridge.backend.domain.admin.controller.AdminController` +
///     `...admin.controller.AdminAuthController`
///   → 公共前缀段 [com, unibridge, backend, domain, admin, controller]
///   → 跳过语言根 + 角色段 → 业务域 = "admin"
pub fn domain_of(ids: &[String]) -> String {
    let pkg_segs: Vec<Vec<String>> = ids
        .iter()
        .map(|id| {
            let mut segs: Vec<String> = id.split('.').map(String::from).collect();
            segs.pop(); // 去类名
            segs
        })
        .collect();
    let min_len = pkg_segs.iter().map(|s| s.len()).min().unwrap_or(0);
    let mut common: Vec<String> = Vec::new();
    'outer: for i in 0..min_len {
        let first = &pkg_segs[0][i];
        for s in &pkg_segs[1..] {
            if &s[i] != first {
                break 'outer;
            }
        }
        common.push(first.clone());
    }
    // 从后往前找第一个「非角色段、非语言根」的段作业务域
    for seg in common.iter().rev() {
        if !is_role_segment(seg) && !is_ignored_root(seg) {
            return seg.clone();
        }
    }
    // 回退：最后一段（即使语义弱）
    common.last().cloned().unwrap_or_default()
}

/// 主导角色：组内类角色计数取最多
pub fn dominant_role(ids: &[String]) -> &'static str {
    use std::collections::HashMap;
    let mut count: HashMap<&'static str, usize> = HashMap::new();
    for id in ids {
        *count.entry(role_of(id)).or_insert(0) += 1;
    }
    count
        .into_iter()
        .max_by_key(|(_, c)| *c)
        .map(|(r, _)| r)
        .unwrap_or("Component")
}

/// 组件名：`{业务域} {角色}`（如 "Admin Controller"），退化为 `{角色}` 或 `{业务域}`
pub fn component_name(ids: &[String]) -> String {
    let domain = domain_of(ids);
    let role = dominant_role(ids);
    if !domain.is_empty() && role != "Component" {
        format!("{} {}", capitalize(&domain), role)
    } else if !domain.is_empty() {
        capitalize(&domain)
    } else {
        role.to_string()
    }
}

/// 组件描述：`N 个类：A, B, C`（前 3 个短类名）
pub fn component_desc(ids: &[String]) -> String {
    let n = ids.len();
    let short: Vec<String> = ids
        .iter()
        .take(3)
        .map(|id| {
            id.rsplit('.').next().unwrap_or(id).to_string()
        })
        .collect();
    if n <= 3 {
        format!("{} 个类：{}", n, short.join(", "))
    } else {
        format!("{} 个类：{} 等", n, short.join(", "))
    }
}

/// 模块名清理：去语言根/框架段，取可读段
///
/// `java/domain/admin` → `domain/admin`；`<hub_java>` → `Hub`
pub fn module_name(raw: &str) -> String {
    // 角色聚合层标签
    if raw.starts_with("<hub_") {
        return "表示层（驱动器）".to_string();
    }
    if raw.starts_with("<auth_") {
        return "领域层（数据）".to_string();
    }
    if raw.starts_with("<infra_") {
        return "基础设施层".to_string();
    }
    // 目录路径：去语言根 + 框架段，剩余段用 / 连接
    let segs: Vec<String> = raw
        .split('/')
        .filter(|s| !is_ignored_root(s) && !s.is_empty() && *s != "<root>")
        .map(|s| s.to_string())
        .collect();
    if segs.is_empty() {
        "默认模块".to_string()
    } else {
        segs.join(" / ")
    }
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_role_of() {
        assert_eq!(role_of("com.x.AdminController"), "Controller");
        assert_eq!(role_of("com.x.OwnerRepository"), "Repository");
        assert_eq!(role_of("com.x.UserService"), "Service");
        assert_eq!(role_of("com.x.Owner"), "Component"); // 无角色后缀 → Component
    }

    #[test]
    fn test_role_of_entity() {
        assert_eq!(role_of("com.x.model.Owner"), "Entity");
    }

    #[test]
    fn test_domain_of() {
        let ids = vec![
            "com.unibridge.backend.domain.admin.controller.AdminController".to_string(),
            "com.unibridge.backend.domain.admin.controller.AdminAuthController".to_string(),
        ];
        assert_eq!(domain_of(&ids), "admin");
    }

    #[test]
    fn test_component_name() {
        let ids = vec![
            "com.x.admin.controller.AdminController".to_string(),
            "com.x.admin.controller.AdminAuthController".to_string(),
        ];
        assert_eq!(component_name(&ids), "Admin Controller");
    }

    #[test]
    fn test_module_name() {
        assert_eq!(module_name("java/domain/admin"), "domain / admin");
        assert_eq!(module_name("<hub_java>"), "表示层（驱动器）");
        assert_eq!(module_name("<auth_java>"), "领域层（数据）");
        assert_eq!(module_name("<infra_java>"), "基础设施层");
    }

    #[test]
    fn test_component_desc() {
        let ids = vec!["com.x.a.Foo".to_string(), "com.x.a.Bar".to_string()];
        assert_eq!(component_desc(&ids), "2 个类：Foo, Bar");
    }
}
