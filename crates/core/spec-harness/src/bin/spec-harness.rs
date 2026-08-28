//! spec-harness CLI — 约束 Harness headless 验证。
//! 用法: spec-harness "<任务>" [--library <library.db>] [--arch <architecture.yaml>] [--project <dir>]
//!       [--dry-run] [--max-turns N] [--context-out <file>] [--exempt-mode approve|reject|prompt]
//!       [--events <file>] [--session <file>] [--resume <session-file>]

use spec_harness::{converge, last_user_prompt, run_harness, run_harness_with, save_session,
                   write_events, Event, ExemptMode, HarnessConfig};
use spec_llm::{DeepSeekClient, LlmConfig};
use spec_library::text::token_count;

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let mut task: Option<String> = None;
    let mut cfg = HarnessConfig::default();
    let mut ctx_out = "harness_context.log".to_string();
    let mut events_out: Option<String> = None;
    let mut session_out: Option<String> = None;
    let mut resume: Option<String> = None;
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
            "--stage0" => cfg.stage0 = true,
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
            "--exempt-mode" => {
                i += 1;
                cfg.exempt_mode = match args.get(i).map(|s| s.as_str()) {
                    Some("approve") => ExemptMode::Approve,
                    Some("reject") => ExemptMode::Reject,
                    _ => ExemptMode::Prompt,
                };
            }
            "--events" => {
                i += 1;
                events_out = args.get(i).cloned();
            }
            "--session" => {
                i += 1;
                session_out = args.get(i).cloned();
            }
            "--resume" => {
                i += 1;
                resume = args.get(i).cloned();
            }
            "--dry-run" => cfg.dry_run = true,
            s if task.is_none() => task = Some(s.to_string()),
            _ => {}
        }
        i += 1;
    }
    let task = task.ok_or_else(|| anyhow::anyhow!("缺少任务文本"))?;

    let client = DeepSeekClient::new(LlmConfig::default());
    let report = if let Some(sess) = &resume {
        // A3 会话恢复：从断点 user prompt 继续（教重新注入，幂等）
        let resume_user = last_user_prompt(sess)?.unwrap_or_else(|| task.clone());
        println!("[resume] 从会话 {} 断点继续", sess);
        run_harness_with(&client, &cfg, &task, Some(&resume_user))
    } else {
        run_harness(&client, &cfg, &task)
    };

    println!("== spec-harness 报告 ==");
    println!("  任务: {}", task);
    let total_tokens: usize = report.context.iter().map(|c| token_count(&c.content)).sum();
    let total_bytes: usize = report.context.iter().map(|c| c.content.len()).sum();
    println!(
        "  耗时: {} ms · 注入上下文 token（粗略）{} · 负载 {:.1} KB",
        report.elapsed_ms,
        total_tokens,
        total_bytes as f64 / 1024.0
    );
    println!(
        "  缓存: 输入 {} · 命中 {} · miss {} · 命中率 {:.1}%（DeepSeek 前缀缓存）",
        report.token_total.prompt_tokens,
        report.token_total.cache_hit_tokens,
        report.token_total.cache_miss_tokens,
        report.token_total.hit_rate() * 100.0
    );
    println!(
        "  轮次: {} · 拦 {} · 写 {} · bash {} · 教注入 {} · 知识命中 {} · 主动检索 {} · 计划接受 {} · 豁免批准 {}",
        report.turns,
        report.blocked,
        report.written,
        report.bash_calls,
        report.teach_count,
        report.knowledge_hits,
        report.research_calls,
        report.plan_accepted,
        report.exempt_count
    );
    if let Some(p) = &report.plan_path {
        println!("  计划落盘: {}", p);
    }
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
            Event::Exempt { path, approved, reason } => {
                println!(
                    "\n[豁免·{}] {}（{}）",
                    if *approved { "批准" } else { "拒绝" },
                    path,
                    reason
                );
            }
            Event::Write { path, violations } => {
                println!("\n[写] {} 违规={}", path, violations.len());
                for v in violations {
                    println!("  - {} {}", v.rule_id, v.message);
                }
            }
            Event::Read { id, body } => {
                println!("\n[核读] {}:\n{}", id, body);
            }
            Event::Bash { command, output, exit_code } => {
                println!("\n[bash] $ {} (exit {})", command, exit_code);
                println!("  {}", output.trim());
            }
            Event::Answer { content } => {
                println!("\n[回答] {}", content);
            }
            Event::Done { summary } => {
                println!("\n[完成] {}", summary);
            }
        }
    }
    // A4 converge：写后 gap 分析
    if report.written > 0 {
        let (covered, missing) = converge(&report);
        println!(
            "\n[converge] 写后 gap 分析：规约关键词覆盖 {} / 缺失 {}",
            covered.len(),
            missing.len()
        );
        if !missing.is_empty() {
            println!("  缺失（写内容未覆盖的规约关键词，前 10）: {}", missing.iter().take(10).cloned().collect::<Vec<_>>().join("、"));
        }
    }
    // A2 事件流 JSONL
    if let Some(ev) = &events_out {
        write_events(&report, ev)?;
        println!("  事件流: {}（{} 条，JSONL，供 IDE/前端消费）", ev, report.events.len());
    }
    // A3 会话保存
    if let Some(sess) = &session_out {
        save_session(&report, sess)?;
        println!("  会话: {}（{} 段上下文，可 --resume 恢复）", sess, report.context.len());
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
