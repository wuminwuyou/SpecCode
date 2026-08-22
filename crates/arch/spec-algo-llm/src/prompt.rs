//! Prompt Contract 构建（§9.3，7 字段模板，借鉴 Briechle 2026）
//!
//! role / goal / backstory / examples / input / task / expected output（YAML）。
//! - examples 用**虚拟项目**展示「L2 模块 → L3 组件」两级格式，不暗示真实项目答案；
//! - 蓝图硬约束：`l2_modules[].packages` 必须 ∈ input 的包结构（防幻觉）；
//! - 不裁决「腐化 vs 合理调整」（backstory 边界）——架构师在阶段 3 裁决。
//!
//! 对齐 `scripts/llm_intent_yaml.py` 的 build_prompt（英文字段，与 DS 基准重建同链路）。

use crate::evidence::Evidence;

/// 构建 Prompt Contract（7 字段，YAML 输出契约）
pub fn build_prompt(evidence: &Evidence) -> String {
    let mut lines: Vec<String> = Vec::new();

    lines.push("## Role".into());
    lines.push("You are a senior software architect, skilled at judging architecture intent from package structure and naming.".into());
    lines.push(String::new());

    lines.push("## Goal".into());
    lines.push("Reflect the code's *actual* architecture organization (not recover an idealized architecture).".into());
    lines.push(String::new());

    lines.push("## Backstory".into());
    lines.push("Only reflect the actual structure; do NOT judge whether it is 'eroded' vs 'reasonable adaptation' — that is the architect's decision. Mark uncertain parts in `ambiguous`.".into());
    lines.push(String::new());

    lines.push("## Examples (format reference only, FICTIONAL project, NOT an answer)".into());
    lines.push("```yaml".into());
    lines.push("# input example".into());
    lines.push("package_structure:".into());
    lines.push("  com.example.app (3 classes): Controller x1, Service x2".into());
    lines.push("  com.example.domain (2 classes): Entity x2".into());
    lines.push("  com.example.infra (2 classes): Repository x2".into());
    lines.push("dependencies:".into());
    lines.push("  app -> domain: 5".into());
    lines.push("  domain -> infra: 8".into());
    lines.push(String::new());
    lines.push("# output example (format reference)".into());
    lines.push("architecture_type: layered".into());
    lines.push("l2_modules:".into());
    lines.push("  - name: application".into());
    lines.push("    packages: [com.example.app]".into());
    lines.push("    components:".into());
    lines.push("      - name: user-service".into());
    lines.push("        packages: [com.example.app.UserService]".into());
    lines.push("    confidence: 0.9".into());
    lines.push("ambiguous: []".into());
    lines.push("```".into());
    lines.push(String::new());

    lines.push("## Input".into());
    lines.push(format!("Project: {}", evidence.project));
    lines.push("Ungrouped package structure + naming roles + dependency directions:".into());
    for (top, subs) in &evidence.tree {
        let total: usize = subs.values().map(|r| r.values().sum::<usize>()).sum();
        lines.push(format!("{} ({} classes):", top, total));
        for (sub, roles) in subs {
            let cnt: usize = roles.values().sum();
            let mut role_list: Vec<String> = roles
                .iter()
                .map(|(k, v)| format!("{} x{}", k, v))
                .collect();
            role_list.sort();
            let sub_name = if sub == "(direct)" { "(direct classes)".to_string() } else { sub.clone() };
            lines.push(format!("  {} ({} classes): {}", sub_name, cnt, role_list.join(", ")));
        }
    }
    lines.push("Dependencies (top-level, top 10):".into());
    let mut deps: Vec<(&(String, String), &usize)> = evidence.top_deps.iter().collect();
    deps.sort_by_key(|&(_, c)| std::cmp::Reverse(*c));
    for ((f, t), c) in deps.into_iter().take(10) {
        lines.push(format!("  {} -> {}: {}", f, t, c));
    }
    lines.push(String::new());

    lines.push("## Task".into());
    lines.push("Judge the architecture type, produce L2 module division AND L3 component division (L3 nested inside L2), and mark ambiguity.".into());
    lines.push("Rules:".into());
    lines.push("1. packages in l2_modules must exist in the input package structure (do NOT invent packages).".into());
    lines.push("2. L3 components are functional units inside an L2 module (e.g. controllers/services/repositories grouped by business domain).".into());
    lines.push("3. Do NOT judge erosion vs reasonable adaptation — put uncertain parts in `ambiguous`.".into());
    lines.push(String::new());

    lines.push("## Expected Output (YAML only, no markdown fences, no comments)".into());
    lines.push("architecture_type: <DDD-layered / modular-domains / layered / other>".into());
    lines.push("reason: <one sentence>".into());
    lines.push("l2_modules:".into());
    lines.push("  - name: <module name>".into());
    lines.push("    packages: [<pkg1>, <pkg2>]".into());
    lines.push("    components:".into());
    lines.push("      - name: <component name>".into());
    lines.push("        packages: [<pkg>]".into());
    lines.push("    confidence: <0.0-1.0>".into());
    lines.push("ambiguous:".into());
    lines.push("  - scope: <what is uncertain>".into());
    lines.push("    evidence: <why>".into());
    lines.push("    confidence: <0.0-1.0>".into());

    lines.join("\n")
}
