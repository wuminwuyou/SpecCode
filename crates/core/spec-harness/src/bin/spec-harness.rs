//! spec-harness CLI — 约束 Harness（基础版）headless 验证。
//! 用法: spec-harness "<任务>" [--library <library.db>] [--arch <architecture.yaml>] [--project <dir>] [--dry-run] [--max-turns N] [--context-out <file>]

use spec_harness::{run_harness, Event, HarnessConfig};
use spec_llm::{DeepSeekClient, LlmConfig};
use spec_library::text::token_count;

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let mut task: Option<String> = None;
    let mut cfg = HarnessConfig::default();
    let mut ctx_out = "harness_context.log".to_string();
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--library" => {
                i += 1;
                cfg.library_path = args.get(i).cloned();
            }
            "--arch" => {
                i += 1;
                cfg.arch_path = args.get(i).cloned();
            }
            "--project" => {
                i += 1;
                cfg.project_root = args.get(i).cloned();
            }
            "--max-turns" => {
                i += 1;
                cfg.max_turns = args.get(i).and_then(|s| s.parse().ok()).unwrap_or(6);
            }
            "--context-out" => {
                i += 1;
                if let Some(v) = args.get(i) {
                    ctx_out = v.clone();
                }
            }
            "--dry-run" => cfg.dry_run = true,
            s if task.is_none() => task = Some(s.to_string()),
            _ => {}
        }
        i += 1;
    }
    let task = task.ok_or_else(|| anyhow::anyhow!("缺少任务文本"))?;

    let client = DeepSeekClient::new(LlmConfig::default());
    let report = run_harness(&client, &cfg, &task);

    println!("== spec-harness 报告 ==");
    println!("  任务: {}", task);
    let total_tokens: usize = report.context.iter().map(|c| token_count(&c.content)).sum();
    println!(
        "  耗时: {} ms · 注入上下文 token（粗略 spec-library token_count）: {}",
        report.elapsed_ms, total_tokens
    );
    println!(
        "  轮次: {} · 拦 {} · 写 {} · 教注入 {} · 知识命中 {} · 计划接受 {}",
        report.turns,
        report.blocked,
        report.written,
        report.teach_count,
        report.knowledge_hits,
        report.plan_accepted
    );
    for e in &report.events {
        match e {
            Event::Teach { query, specs } => {
                println!("\n[教] query={}", query);
                for s in specs {
                    println!("  - {}", s);
                }
            }
            Event::Query { query, hits, cards } => {
                println!("\n[查询] {} 命中={}", query, hits);
                for c in cards {
                    println!("  {}", c);
                }
            }
            Event::PlanBlock { feedback } => {
                println!("\n[计划门禁·拦]");
                println!("  {}", feedback.trim());
            }
            Event::Plan { content } => {
                println!("\n[计划·接受] {}", content.chars().take(80).collect::<String>());
            }
            Event::Block { path, violations, feedback } => {
                println!("\n[拦] {}", path);
                println!("  {}", feedback.trim());
                let _ = violations;
            }
            Event::Write { path, violations } => {
                println!("\n[写] {} 违规={}", path, violations.len());
                for v in violations {
                    println!("  - {} {}", v.rule_id, v.message);
                }
            }
            Event::Done { summary } => {
                println!("\n[完成] {}", summary);
            }
        }
    }
    // 完整注入上下文日志（system + 每轮 user/assistant，含 Agent query 结果）——供外部 token 工具统一计算
    if !report.context.is_empty() {
        let mut log = String::new();
        for (i, c) in report.context.iter().enumerate() {
            log.push_str(&format!(
                "=== [{}] {} (tokens≈{}) ===\n{}\n\n",
                i,
                c.role,
                token_count(&c.content),
                c.content
            ));
        }
        std::fs::write(&ctx_out, &log)?;
        println!(
            "\n  上下文日志: {}（{} 段，含 system+每轮 user/assistant，请用你的 token 工具统一计算）",
            ctx_out,
            report.context.len()
        );
    }
    Ok(())
}
