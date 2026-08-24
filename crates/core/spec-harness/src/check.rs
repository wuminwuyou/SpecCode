//! 拦 / 写后校验（阶段3/4：确定性，零 LLM）。
//! beforeToolCall / afterToolCall 共用判定：拟写内容的依赖 → 跨模块 → GLOBAL DENY。

use regex::Regex;
use spec_domain::arch::ArchModel;
use spec_domain::codecheck::{check_imports, CodeViolation};
use spec_scan::scan::extract_deps;
use std::path::Path;

fn lang_of(path: &str) -> &str {
    let ext = Path::new(path).extension().and_then(|e| e.to_str()).unwrap_or("");
    match ext {
        "java" => "java",
        "rs" => "rust",
        "ts" | "tsx" => "ts",
        "py" => "py",
        "go" => "go",
        "cs" => "cs",
        _ => "java",
    }
}

fn extract_package(content: &str, lang: &str) -> Option<String> {
    if lang != "java" {
        return None;
    }
    let re = Regex::new(r"(?m)^package\s+([\w.]+)\s*;").unwrap();
    re.captures(content)
        .and_then(|c| c.get(1).map(|m| m.as_str().to_string()))
}

/// 计划门禁 / 工具自约束：写路径是否在项目根内（防逃逸）。
pub(crate) fn path_in_root(project_root: &Option<String>, path: &str) -> bool {
    let Some(root) = project_root else { return true };
    let root_p = Path::new(root);
    let path_p = Path::new(path);
    path_p.starts_with(root_p)
}

/// beforeToolCall / afterToolCall 共用判定：拟写内容的依赖 → 跨模块 → GLOBAL DENY。
pub fn check_write(arch: &Option<ArchModel>, path: &str, content: &str) -> Vec<CodeViolation> {
    let Some(arch) = arch else { return vec![]; };
    let lang = lang_of(path);
    let imports = extract_deps(content, lang);
    let package_hint = extract_package(content, lang);
    check_imports(arch, path, package_hint.as_deref(), &imports)
}

/// 运行时豁免过滤（MVP D3）：豁免的 (from,to) 违规放行——组件对优先、模块对兜底（与 spec-domain 豁免语义一致）。
fn exempted(v: &CodeViolation, exemptions: &[(String, String)]) -> bool {
    exemptions.iter().any(|(f, t)| {
        (f == &v.from_comp && t == &v.to_comp) || (f == &v.from && t == &v.to)
    })
}

pub(crate) fn filter_exemptions(violations: Vec<CodeViolation>, exemptions: &[(String, String)]) -> Vec<CodeViolation> {
    violations.into_iter().filter(|v| !exempted(v, exemptions)).collect()
}

/// 拦截反馈三要素（Pi beforeToolCall 启示，2026-08-20）：
/// ① 声明是约束拦截（重试相同写不放行）② 依据 rule_ref ③ remedy 允许的下一步。
pub(crate) fn block_feedback(path: &str, violations: &[CodeViolation]) -> String {
    let mut s = String::from(
        "🚫 Constraint block (not a tool error; retrying the same write will not pass)\nRules:\n",
    );
    for v in violations {
        s.push_str(&format!(
            "  - rule_id: {} · from {} → to {} · {}\n",
            v.rule_id, v.from, v.to, v.message
        ));
    }
    s.push_str(&format!(
        "Allowed next: adjust the write to {} to comply, or request an exemption via {{\"tool\":\"exempt\",\"path\":\"{}\",\"reason\":\"...\"}} (architect decides; agent cannot self-exempt).\n",
        path, path
    ));
    s
}
