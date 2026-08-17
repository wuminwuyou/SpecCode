//! gen-rules-agent CLI — 生成「教」的上下文文件 rules-agent.md（Agent 约束层 §2.1）
//!
//! 用法: gen-rules-agent [--arch <architecture.yaml>] [--output <rules-agent.md>]
//!   默认读 <项目>/.SpecCode/.architecture/architecture.yaml → 生成 rules-agent.md
//!
//! 产物给模型消费 → 英文 + 结构化（token 省、指令遵循可靠、规则实体本就是英文标识符）；
//! 哨兵块包裹，可被脚本解析/替换。

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use spec_domain::arch::parse_arch_yaml;
use spec_domain::ir::{RuleScope, RuleType};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut arch_path: Option<String> = None;
    let mut output: Option<String> = None;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--arch" => { arch_path = args.get(i + 1).cloned(); i += 2; }
            "--output" => { output = args.get(i + 1).cloned(); i += 2; }
            _ => i += 1,
        }
    }

    // 默认路径：<root>/test/UnibridgeBackend/.SpecCode/.architecture/architecture.yaml
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .unwrap()
        .to_path_buf();
    let arch = arch_path
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("test/UnibridgeBackend/.SpecCode/.architecture/architecture.yaml"));

    let yaml = match std::fs::read_to_string(&arch) {
        Ok(y) => y,
        Err(e) => { eprintln!("读取 {} 失败: {}", arch.display(), e); std::process::exit(1); }
    };
    let model = match parse_arch_yaml(&yaml) {
        Ok(m) => m,
        Err(e) => { eprintln!("解析失败: {}", e); std::process::exit(1); }
    };

    // id → name 映射（模块/组件）
    let mod_names: HashMap<&str, &str> = model.modules.iter().map(|m| (m.id.as_str(), m.name.as_str())).collect();
    let comp_names: HashMap<&str, &str> = model.components.iter().map(|c| (c.id.as_str(), c.name.as_str())).collect();

    let mut out = String::new();
    out.push_str("<!-- SPECCODE RULES START -->\n");
    out.push_str("You are developing this project. The architecture constraints below are enforced by the\n");
    out.push_str("deterministic rule engine (violations are blocked). Obey them.\n\n");

    // 模块表
    out.push_str("## Modules\n| id | name | level | kind |\n|---|------|-------|------|\n");
    for m in &model.modules {
        out.push_str(&format!(
            "| {} | {} | {} | {} |\n",
            m.id, m.name, m.level.map(|l| l.to_string()).unwrap_or_else(|| "-".into()), m.kind
        ));
    }
    out.push('\n');

    // 规则：DENY/SEMANTIC（真约束）列表；ALLOW（豁免候选，M2 不执行）聚合计数
    let mut deny_rows: Vec<String> = Vec::new();
    let mut allow_count = 0usize;
    let mut semantic_rows: Vec<String> = Vec::new();
    for r in &model.rules {
        match r.r#type {
            RuleType::Deny => {
                let sc = match r.scope {
                    RuleScope::Global => "GLOBAL",
                    RuleScope::Local => "LOCAL",
                };
                let constraint = match (r.scope, &r.from, &r.to) {
                    (RuleScope::Global, Some(f), Some(t)) => {
                        let fnm = mod_names.get(f.as_str()).copied().unwrap_or(f.as_str());
                        let tnm = mod_names.get(t.as_str()).copied().unwrap_or(t.as_str());
                        format!("{} ({}) must not depend on {} ({})", fnm, f, tnm, t)
                    }
                    (RuleScope::Local, Some(f), Some(t)) => {
                        let fnm = comp_names.get(f.as_str()).copied().unwrap_or(f.as_str());
                        let tnm = comp_names.get(t.as_str()).copied().unwrap_or(t.as_str());
                        format!("{} ({}) must not depend on {} ({})", fnm, f, tnm, t)
                    }
                    _ => r.description.clone().unwrap_or_default(),
                };
                deny_rows.push(format!("| {} | {} | {} | {} |", r.id, "DENY", sc, constraint));
            }
            RuleType::Allow => allow_count += 1,
            RuleType::Semantic => {
                semantic_rows.push(format!(
                    "| {} | {} | {} |",
                    r.id,
                    "SEMANTIC",
                    r.description.as_deref().unwrap_or("")
                ));
            }
        }
    }
    if !deny_rows.is_empty() {
        out.push_str("## Constraints (DENY — enforced, violations are blocked)\n");
        out.push_str("| rule_id | type | scope | constraint |\n|---------|------|-------|------------|\n");
        for row in deny_rows {
            out.push_str(&row);
            out.push('\n');
        }
        out.push('\n');
    }
    if !semantic_rows.is_empty() {
        out.push_str("## Semantic rules (need LLM/human judgment)\n");
        out.push_str("| rule_id | type | rule |\n|---------|------|------|\n");
        for row in semantic_rows {
            out.push_str(&row);
            out.push('\n');
        }
        out.push('\n');
    }
    if allow_count > 0 {
        out.push_str(&format!(
            "## Note: {} ALLOW 'exemption candidate' edges exist (cross-module direct connections).\n",
            allow_count
        ));
        out.push_str("They are NOT constraints — they need architect adjudication (M3) to become exemptions.\n\n");
    }

    // 豁免
    if !model.exemptions.is_empty() {
        out.push_str("## Exemptions (adjudicated, ignored by the engine)\n");
        for e in &model.exemptions {
            out.push_str(&format!(
                "- {} -> {}: {}\n",
                e.from,
                e.to,
                e.reason.as_deref().unwrap_or("(no reason)")
            ));
        }
        out.push('\n');
    }

    // 注记
    out.push_str("## Notes\n");
    out.push_str("- If a rule references unknown ids, treat it as a configuration warning, not a constraint.\n");
    out.push_str("<!-- SPECCODE RULES END -->\n");

    let out_path = output.map(PathBuf::from).unwrap_or_else(|| {
        arch.parent().unwrap().join("rules-agent.md")
    });
    match std::fs::write(&out_path, &out) {
        Ok(_) => println!("rules-agent.md 已生成 → {}", out_path.display()),
        Err(e) => { eprintln!("写入失败: {}", e); std::process::exit(1); }
    }
}
