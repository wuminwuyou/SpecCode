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
///
/// 语义：模型输出的路径视为**相对 project_root**（如 `src/app/...` → `{root}/src/app/...`）。
/// - project_root=None：不约束（兼容旧行为）。
/// - 相对路径：视为项目内，但禁止 `..` 逃逸。
/// - 绝对路径：必须在 project_root 内。
pub(crate) fn path_in_root(project_root: &Option<String>, path: &str) -> bool {
    let Some(root) = project_root else { return true };
    let root_p = Path::new(root);
    let path_p = Path::new(path);
    if path_p.is_absolute() {
        path_p.starts_with(root_p)
    } else {
        !path_p
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    }
}

/// bash 工具危险命令 deny（启发式守卫，非完整沙箱）：
/// - 破坏性：删系统根/盘符、mkfs/fdisk/format/dd 写盘、关机重启、提权、fork bomb。
/// - 远程执行：curl/wget 管道到 sh/bash（不拦普通 curl/wget 下载）。
pub(crate) fn is_dangerous_bash(cmd: &str) -> bool {
    let c = cmd.to_lowercase();
    const DESTRUCTIVE: &[&str] = &[
        "rm -rf /", "rm -rf ~", "rm -rf c:", "rm -rf d:", "rm -rf \\",
        "mkfs", "fdisk", "format ", "dd if=", "shutdown", "reboot",
        "poweroff", "halt", "init 0", "init 6", "sudo ", "su -", "su root", ":(){",
    ];
    if DESTRUCTIVE.iter().any(|d| c.contains(d)) {
        return true;
    }
    // curl/wget 远程代码执行：`curl ... | sh` / `| bash`
    (c.contains("curl") || c.contains("wget"))
        && (c.contains("| sh") || c.contains("| bash"))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_in_root_relative_is_project_relative() {
        // 用真实临时目录做根（Unix 风格 /abs/... 在 Windows 上非绝对路径，跨平台不可靠）
        let base = std::env::temp_dir().join("spec_root_proj");
        let root = Some(base.to_string_lossy().into_owned());
        // 模型相对路径（src/...）视为项目内
        assert!(path_in_root(&root, "src/app/MarketStack.tsx"));
        // .. 一律拦截（模型路径不该用 ..，防逃逸；含项目内 .. 也拦）
        assert!(!path_in_root(&root, "app/../config/x.ts"));
        assert!(!path_in_root(&root, "../outside/x.ts"));
        assert!(!path_in_root(&root, "src/../../etc/passwd"));
        // 绝对路径：根内允许、根外拦截
        let inside = base.join("src/app/x.ts");
        assert!(path_in_root(&root, &inside.to_string_lossy()));
        let outside = std::env::temp_dir().join("elsewhere/x.ts");
        assert!(!path_in_root(&root, &outside.to_string_lossy()));
    }

    #[test]
    fn path_in_root_none_is_unconstrained() {
        assert!(path_in_root(&None, "../whatever/x.ts"));
        assert!(path_in_root(&None, "/anywhere"));
    }
}
