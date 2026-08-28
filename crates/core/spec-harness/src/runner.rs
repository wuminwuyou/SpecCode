//! 主循环：Agent 运行时（教 → 拦 → 写后校验 → 报告）。
//! 复用：spec-llm（LLM）/ spec-library（教检索）/ spec-domain（拦/校验）。
//! 令牌级流式（TUI 用）：on_token 逐 delta 回调；事件级流式（前端用）：emit 事件回调。

use rusqlite::Connection;
use spec_config::SpecConfig;
use spec_domain::arch::{load_arch_with_exemptions, ArchModel};
use spec_llm::{ChatMsg, LlmClient};
use spec_library::cluster::retrieve_cluster_yaml;
use spec_library::v6::{load_vocab_data, V6Config, VocabData};
use std::path::Path;
use std::time::{Duration, Instant};

use crate::action::{Action, parse_actions};
use crate::check::{block_feedback, check_write, filter_exemptions, is_dangerous_bash, path_in_root};
use crate::config::{ExemptMode, HarnessConfig};
use crate::event::{ContextEntry, Event, Report};
use crate::teach::{entry_body, related_shells, teach, thin_index};

/// 调试输出门控：默认关闭——TUI 模式下 stderr 与屏幕同一终端，eprintln 会把调试行
/// 直接插进 TUI 画面，顶错 diff 渲染的行位置（屏幕错位拼接/残留帧）。
/// 设 `SPEC_HARNESS_DEBUG=1` 开启（诊断模型输出时用）。
macro_rules! debug_eprintln {
    ($($arg:tt)*) => {
        if std::env::var_os("SPEC_HARNESS_DEBUG").is_some() {
            eprintln!($($arg)*);
        }
    };
}

/// 任务文本 → 文件名安全 slug（用作 `.speccode/tasks/<feature>/` 目录名）。
/// 保留 CJK/字母数字，标点/空白 → 连字符，截前 30，空则兜底 "task"。
fn slugify(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars().take(40) {
        if c.is_alphanumeric() {
            out.push(c);
        } else if !c.is_control() {
            out.push('-');
        }
    }
    let out = out.trim_matches('-').to_string();
    if out.is_empty() { "task".to_string() } else { out }
}

/// 按字符数截断（保留 UTF-8 边界），防 bash 输出淹没上下文。
fn truncate_text(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let cut: String = s.chars().take(max_chars).collect();
        format!("{cut}\n…(truncated)")
    }
}

/// 在 project_root 沙箱内执行 bash 命令，返回 (exit_code, output)。
/// 超时 30s（try_wait 轮询，超时 kill）；输出合并 stdout+stderr。
/// 跨平台：Windows Git Bash / Unix 的 bash；bash 不在 PATH → 返回 spawn 错误文本（模型可见）。
fn run_bash(command: &str, cwd: &Path, timeout: Duration) -> (i32, String) {
    use std::io::Read;
    use std::process::{Command, Stdio};
    let mut child = match Command::new("bash")
        .arg("-c")
        .arg(command)
        .current_dir(cwd)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => return (-1, format!("spawn failed: {e}")),
    };
    let deadline = Instant::now() + timeout;
    let timed_out = loop {
        match child.try_wait() {
            Ok(Some(_)) => break false,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    break true;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => return (-1, format!("wait failed: {e}")),
        }
    };
    let mut out = String::new();
    let _ = child.stdout.take().map(|mut s| s.read_to_string(&mut out));
    let mut err = String::new();
    let _ = child.stderr.take().map(|mut s| s.read_to_string(&mut err));
    let code = child.wait().map(|s| s.code().unwrap_or(-1)).unwrap_or(-1);
    if !err.is_empty() {
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str("[stderr]\n");
        out.push_str(&err);
    }
    if timed_out {
        out.push_str("\n(timeout)");
    }
    (code, out)
}

/// 一次性运行（A3 会话恢复：resume_user 非 None 时跳过初始任务）。
pub fn run_harness(client: &dyn LlmClient, cfg: &HarnessConfig, task: &str) -> Report {
    run_harness_with(client, cfg, task, None)
}

/// 支持会话恢复（A3）。
pub fn run_harness_with(
    client: &dyn LlmClient,
    cfg: &HarnessConfig,
    task: &str,
    resume_user: Option<&str>,
) -> Report {
    run_harness_core(client, cfg, task, resume_user, None, None, None)
}

/// 事件流版（A2 可视化）：事件生成即回调 emit（SSE 推送用），不等到 run 结束。
pub fn run_harness_streaming(
    client: &dyn LlmClient,
    cfg: &HarnessConfig,
    task: &str,
    emit: &mut dyn FnMut(&Event),
) -> Report {
    run_harness_core(client, cfg, task, None, Some(emit), None, None)
}

/// 事件 + 令牌双流：TUI 用。on_token 逐 delta 回调（harness 内做流式，见 spec-llm）。
pub fn run_harness_stream_tokens(
    client: &dyn LlmClient,
    cfg: &HarnessConfig,
    task: &str,
    emit: &mut dyn FnMut(&Event),
    on_token: &mut dyn FnMut(&str),
) -> Report {
    run_harness_stream_tokens_prior(client, cfg, task, emit, on_token, None)
}

/// 事件 + 令牌双流 + 多轮上下文：prior 为前一轮的 report.context（跨任务保留对话历史）。
pub fn run_harness_stream_tokens_prior(
    client: &dyn LlmClient,
    cfg: &HarnessConfig,
    task: &str,
    emit: &mut dyn FnMut(&Event),
    on_token: &mut dyn FnMut(&str),
    prior: Option<Vec<ContextEntry>>,
) -> Report {
    run_harness_core(client, cfg, task, None, Some(emit), Some(on_token), prior)
}

/// 核心：唯一循环。emit / on_token / prior 为 None 时等同一次性收集。
fn run_harness_core(
    client: &dyn LlmClient,
    cfg: &HarnessConfig,
    task: &str,
    resume_user: Option<&str>,
    mut emit: Option<&mut dyn FnMut(&Event)>,
    mut on_token: Option<&mut dyn FnMut(&str)>,
    prior: Option<Vec<ContextEntry>>,
) -> Report {
    let mut report = Report::default();
    let t0 = std::time::Instant::now();
    // A2 事件流：push 事件的同时回调 emit（SSE 实时推送）；None = 一次性收集
    macro_rules! emit_event {
        ($e:expr) => {{
            let ev = $e;
            if let Some(f) = emit.as_deref_mut() {
                f(&ev);
            }
            report.events.push(ev);
        }};
    }

    let arch: Option<ArchModel> = cfg
        .arch_path
        .as_ref()
        .and_then(|p| load_arch_with_exemptions(Path::new(p)).ok());
    let lib: Option<Connection> = cfg
        .library_path
        .as_ref()
        .and_then(|p| Connection::open(p).ok());
    // 词表（v6 检索用）：跟随规范库（library.db 同目录），无则降级 2-gram
    let vd: VocabData = cfg
        .library_path
        .as_ref()
        .and_then(|p| {
            let sc = SpecConfig::load().ok()?;
            let lib_dir = Path::new(p).parent()?;
            load_vocab_data(&sc.vocab_paths_for(lib_dir)).ok()
        })
        .unwrap_or_else(VocabData::empty);
    // 阶段 0（可选，cfg.stage0）：任务意图拆解 + 方向指导（微模型）——corrected_task 作教/查询文本
    let mut effective_task = task.to_string();
    if cfg.stage0 {
        if let (Some(conn), Some(llm)) = (&lib, spec_library::vocab::LlmJsonClient::from_config()) {
            match spec_library::stage0::stage0(conn, task, &llm, &vd) {
                Ok(s0) => {
                    eprintln!("[stage0] 任务拆解: {} → {}", task, s0.corrected_task);
                    effective_task = s0.corrected_task;
                }
                Err(e) => eprintln!("[stage0] 拆解失败（回退原文）: {}", e),
            }
        } else {
            eprintln!("[stage0] 未配置微模型 key（{}）——阶段 0 跳过", cfg.library_path.is_some());
        }
    }

    // 阶段2 教：规范库查询注入（英文提示词压缩 token）
    let mut system = String::from(
        "You are the SpecCode agent: answer questions from the project spec library, and constrain code writes against project specs.\n\
         Output JSON actions:\n\
         {\"tool\":\"query\",\"query\":\"...\"}  search spec library; returns YAML SHELLS (id/dimension/name/brief/key_point for judging; kind: cluster = related sections merged — read its section ids for depth; id INCLUDES the doc: prefix)\n\
         {\"tool\":\"read\",\"id\":\"...\"}  read the BODY (≤1024 chars, truncated) of ONE SECTION (doc:X:sN). Whole-document reads (doc:X) are REJECTED — read its sections instead, picked from the shells' sections / thin index. BATCHING: pick ALL the sections the question needs from the shells, then read them in ONE response as a JSON array [{\"tool\":\"read\",\"id\":\"A\"},{\"tool\":\"read\",\"id\":\"B\"},...]. Do NOT read one section per round; do NOT read whole documents.\n\
         {\"tool\":\"answer\",\"content\":\"<complete answer>\"}  Q&A deliverable: write the FULL detailed answer here (multi-paragraph, concrete facts from the spec bodies). Do NOT put the answer in done.summary. Either use this action, OR write the answer as a plain-text message (preferred when quoting multi-line spec content).\n\
         {\"tool\":\"plan\",\"content\":\"...\"}  make a plan (only for implementation tasks)\n\
         {\"tool\":\"write\",\"path\":\"...\",\"content\":\"...\"}  write a file (validated deterministically)\n\
         {\"tool\":\"bash\",\"command\":\"...\"}  run a shell command (cwd = project root; create dirs / run scripts / verify). REQUIRES an accepted plan.\n\
         ORDERING (implementation tasks): FIRST query/read the relevant specs (active research), THEN plan, THEN write. You MUST plan before writing — a write without an accepted plan is blocked.\n\
         {\"tool\":\"done\",\"summary\":\"...\"}  finish; summary is a SHORT completion note (e.g. \"done\"), only AFTER the answer action already delivered the content\n\
         Retrieval protocol for Q&A (progressive, ON-DEMAND):\n\
         1. FIRST analyze what information the question actually needs (which aspects, which doc types) — related entries in the index are NOT all valid; select ONLY the specific sections that answer those aspects.\n\
         2. read ONLY those sections (ids like doc:X:sN), NOT whole documents (a whole-doc read returns the entire subtree — very expensive). Use the section summaries in the index to judge relevance before reading.\n\
         3. Each read returns the body plus RELATED SHELLS. Judge completeness: if one specific piece is still missing, follow ONE related shell and read that entry. Do not re-read ids.\n\
         4. When the needed info is gathered, answer immediately with the answer action (full multi-paragraph detail), then done. Do NOT exhaustively read every related section — read the minimum needed.\n\
         Do not answer from shells alone; do not read whole documents; stop reading as soon as you have what the question needs.\n\
         FORMAT calibration: TOOL CALLS must be ONE valid JSON object (or a JSON array for batch reads) — never free-form prose for tools. The FINAL ANSWER may be written either in the answer action's content, OR directly as a plain-text message (no JSON wrapper needed). Use plain text when the answer quotes multi-line spec content (code blocks / flow diagrams / tables) — long multi-line text inside a JSON string gets truncated. Example of a valid exchange:\n\
         {\"tool\":\"query\",\"query\":\"技术栈\"} → {\"tool\":\"read\",\"id\":\"doc:Cloud-Backend-Stack-Selection:s12\"} → then write the answer as normal text.\n",
    );
    if let Some(conn) = &lib {
        let (cards, block) = teach(conn, &effective_task, cfg.max_teach, &vd);
        report.teach_count = cards.len();
        report.knowledge_hits = cards.len(); // 教命中计入知识
        emit_event!(Event::Teach { query: effective_task.clone(), specs: cards });
        system.push_str("\n## Project specs (teach · YAML shells)\n");
        system.push_str(&block);
        system.push('\n');
        // 薄索引：按任务过滤的文档导航（doc → 章节），模型快速定位信息位置、免发现型 query。
        // 与教互补：教给热门节（排名），薄索引给相关文档结构（可导航到兄弟节）。
        let index = thin_index(conn, &effective_task, 5, 16, &vd);
        if !index.is_empty() {
            system.push_str(&index);
        }
    }
    // 多轮上下文（TUI 连续对话）：prior 为前一轮 report.context——历史前置，本轮 system 追加。
    // 模型由此「记得」之前所有 User/Agent 对话。
    if let Some(mut prior) = prior {
        // 过滤掉前一轮的 system（只保留本轮 system，避免 system 无限累积）；
        // user/assistant 历史全部保留
        prior.retain(|c| c.role != "system");
        report.context.extend(prior);
    }
    report.context.push(ContextEntry { role: "system", content: system.clone() });
    // A3 会话恢复：resume 时从断点 user prompt 继续（教重新注入，幂等）
    let mut user = match resume_user {
        Some(u) => u.to_string(),
        None => effective_task.clone(),
    };
    // 渐进式读取计数 + 答太短门禁（只提示一次）
    let mut reads = 0usize;
    let mut nudged = false;

    loop {
        if report.turns >= cfg.max_turns {
            break;
        }
        report.turns += 1;
        report.context.push(ContextEntry { role: "user", content: user.clone() });
        // 传完整历史（system + 各轮 user/assistant）——模型才能「记得」原始任务与之前的检索/回答
        let history: Vec<ChatMsg> = report
            .context
            .iter()
            .map(|c| ChatMsg { role: c.role.to_string(), content: c.content.clone() })
            .collect();
        // 单轮上下文窗口的纯文本占用（字符数 + UTF-8 字节）：诊断用——看每轮窗口多大、如何随轮次增长
        report.turn_context_chars.push(
            history.iter().map(|m| m.content.chars().count()).sum(),
        );
        report.turn_context_bytes.push(
            history.iter().map(|m| m.content.len()).sum(),
        );
        // 令牌流式（TUI 逐字）或一次性（事件级）；两者都记录 token 用量
        let call = match on_token.as_deref_mut() {
            Some(sink) => client.stream_complete_messages(&history, sink),
            None => client.complete_messages_usage(&history),
        };
        let (resp, usage) = match call {
            Ok(r) => r,
            Err(e) => {
                user = format!("LLM call failed, retry: {}", e);
                continue;
            }
        };
        report.token_usage.push(usage);
        report.token_total.accumulate(&usage);
        // 控制台打印每步 token（模型 API 用量）——TUI 模式默认关闭（见 debug_eprintln 宏注释）
        // 含缓存命中（DeepSeek 前缀缓存）：hit/miss/命中率，测量缓存优化基线用
        debug_eprintln!(
            "[token] turn {} · in {} · out {} · total {} · cache hit {} / miss {} ({:.1}%)",
            report.turns,
            usage.prompt_tokens,
            usage.completion_tokens,
            usage.total_tokens,
            usage.cache_hit_tokens,
            usage.cache_miss_tokens,
            usage.hit_rate() * 100.0
        );
        report.context.push(ContextEntry { role: "assistant", content: resp.clone() });
        // CC 式单轮多 action：模型可一次输出多个 read（JSON 数组），统一执行、统一返回结果，
        // 结果拼进下一轮 user 消息（降低多轮检索的累计 token）；answer/done 结束本轮。
        let actions = parse_actions(&resp);
        // 调试：解析结果摘要（诊断 run 卡住时模型输出是什么）——TUI 模式默认关闭
        debug_eprintln!(
            "[action] turn {} · {} → {}",
            report.turns,
            resp.chars().take(60).collect::<String>(),
            actions
                .iter()
                .map(|a| match a {
                    Action::Read { id } => format!("Read({id})"),
                    Action::Query { .. } => "Query".to_string(),
                    Action::Answer { .. } => "Answer".to_string(),
                    Action::Done { .. } => "Done".to_string(),
                    Action::Write { .. } => "Write".to_string(),
                    Action::Plan { .. } => "Plan".to_string(),
                    Action::Bash { command } => format!("Bash({})", command.chars().take(40).collect::<String>()),
                    Action::Exempt { .. } => "Exempt".to_string(),
                    Action::None => "None".to_string(),
                })
                .collect::<Vec<_>>()
                .join(",")
        );
        let mut finished = false;
        let mut skip_join = false;
        let mut warned_parse = false;
        let mut parts: Vec<String> = Vec::new();
        // 单轮批量读上限：防止一次拉太多 body 撑爆单轮上下文（触发长回答 + 渲染空转）
        const BATCH_READ_LIMIT: usize = 5;
        let mut batch_reads = 0usize;
        for action in actions {
            match action {
            Action::Write { path, content } => {
                // 计划门禁 / 工具自约束：写路径必须在项目根内（防逃逸）
                if !path_in_root(&cfg.project_root, &path) {
                    report.blocked += 1;
                    let feedback = format!(
                        "🚫 Path outside project root (tool self-constraint, not a tool error): {} not under project root.\nAllowed next: write within the project.",
                        path
                    );
                    emit_event!(Event::Block {
                        path,
                        violations: Vec::new(),
                        feedback: feedback.clone(),
                    });
                    user = feedback;
                    skip_join = true;
                    break; // 写逃逸：中止本批，下轮继续
                }
                // 计划门禁（阶段3 纪律）：write 前必须先有被接受的 plan（防跳过规划直接写）。
                // 与写逃逸同模式：拦截反馈 → 中止本批 → 下轮模型自纠（补 plan 后再写）。
                if cfg.require_plan && !report.plan_accepted {
                    report.blocked += 1;
                    let feedback = format!(
                        "🚫 Plan gate (must plan before writing, not a tool error): write to '{}' blocked because no plan has been accepted.\n\
                         Allowed next: call {{\"tool\":\"plan\",\"content\":\"<your implementation plan>\"}} first, then write.",
                        path
                    );
                    emit_event!(Event::PlanBlock { feedback: feedback.clone() });
                    user = feedback;
                    skip_join = true;
                    break;
                }
                let violations = filter_exemptions(check_write(&arch, &path, &content), &report.exemptions);
                if !violations.is_empty() {
                    report.blocked += 1;
                    let feedback = block_feedback(&path, &violations);
                    emit_event!(Event::Block { path, violations, feedback: feedback.clone() });
                    parts.push(feedback);
                } else {
                    report.written += 1;
                    // 实际写路径：模型路径视为相对 project_root（否则按 cwd 解析，
                    // 从 SpecCode 启动会把文件写进 workspace 根，污染项目）
                    let write_path = match &cfg.project_root {
                        Some(root) => Path::new(root).join(&path),
                        None => std::path::PathBuf::from(&path),
                    };
                    if !cfg.dry_run {
                        if let Some(parent) = write_path.parent() {
                            let _ = std::fs::create_dir_all(parent);
                        }
                        let _ = std::fs::write(&write_path, &content);
                    }
                    report.written_files.push((path.clone(), content.clone())); // A4 converge 用
                    // afterToolCall 写后校验：写后重跑（结果重校验防绕过）
                    let after = check_write(&arch, &path, &content);
                    emit_event!(Event::Write { path: path.clone(), violations: after.clone() });
                    parts.push(if after.is_empty() {
                        format!("File {} written, post-write validation passed. Continue or {{\"tool\":\"done\"}}.", path)
                    } else {
                        format!("File {} written but post-write validation found {} violations; fix:\n{}", path, after.len(), block_feedback(&path, &after))
                    });
                }
            }
            Action::Bash { command } => {
                // 受限 shell 执行：写脚本 → 执行 → 检查 → 修正 闭环的关键一环。
                // 门禁顺序：plan 前置（防 echo>file 绕过 check_write）→ 危险命令 deny → dry_run → 执行。
                report.bash_calls += 1;
                if cfg.require_plan && !report.plan_accepted {
                    report.blocked += 1;
                    let feedback = format!(
                        "🚫 Plan gate (must plan before running commands): bash '{}' blocked because no plan has been accepted.\nAllowed next: call {{\"tool\":\"plan\",\"content\":\"...\"}} first, then run commands.",
                        command
                    );
                    emit_event!(Event::Bash { command, output: feedback.clone(), exit_code: -1 });
                    user = feedback;
                    skip_join = true;
                    break;
                }
                if is_dangerous_bash(&command) {
                    report.blocked += 1;
                    let feedback = format!(
                        "🚫 Bash denied (dangerous command, not a tool error): '{}' blocked by safety guard.\nAllowed next: run a safe command within the project root.",
                        command
                    );
                    emit_event!(Event::Bash { command, output: feedback.clone(), exit_code: -1 });
                    parts.push(feedback);
                    continue;
                }
                if cfg.dry_run {
                    emit_event!(Event::Bash { command: command.clone(), output: "(dry-run: not executed)".into(), exit_code: 0 });
                    parts.push(format!("(dry-run) $ {}", command));
                    continue;
                }
                // 在 project_root 沙箱执行（无 project_root 则 cwd）；输出截断 8KB 防淹没上下文
                let cwd = cfg
                    .project_root
                    .as_ref()
                    .map(|r| Path::new(r).to_path_buf())
                    .unwrap_or_else(|| std::env::current_dir().unwrap_or_default());
                let (code, raw) = run_bash(&command, &cwd, Duration::from_secs(30));
                let output = truncate_text(&raw, 8000);
                emit_event!(Event::Bash { command: command.clone(), output: output.clone(), exit_code: code });
                parts.push(format!("$ {command}\nexit {code}\n{output}"));
            }
            Action::Query { query } => {
                // 消费协议 v2（§4.3）：v6 检索 + 簇 → YAML 条目（brief/key_points 判真材料 + 簇 sections 导航）。
                // 词表跟随规范库（library.db 同目录）；无词表降级为 2-gram + CONCEPT_MAP。
                let mut cards: Vec<String> = Vec::new();
                let feedback;
                if let Some(conn) = &lib {
                    let sc = SpecConfig::load().unwrap_or_default();
                    let lib_dir = cfg
                        .library_path
                        .as_ref()
                        .and_then(|p| Path::new(p).parent().map(|d| d.to_path_buf()))
                        .unwrap_or_else(|| std::env::current_dir().unwrap_or_default());
                    let vd = load_vocab_data(&sc.vocab_paths_for(&lib_dir))
                        .unwrap_or_else(|_| VocabData::empty());
                    let vcfg = V6Config::from_retrieve_section(&sc.retrieve, Some(cfg.max_teach));
                    let yamls = retrieve_cluster_yaml(conn, &query, &vcfg, &vd, cfg.max_teach);
                    let hit_count = yamls.len();
                    report.knowledge_hits += hit_count;
                    report.research_calls += 1; // 主动检索证据（query 工具调用）
                    cards = yamls;
                    // 返回片段负载（RAG 式 KB 指标）：检索拉进上下文的真实字节量
                    debug_eprintln!(
                        "[query] '{}' → {} 条目 · {:.1} KB",
                        query,
                        cards.len(),
                        spec_library::text::kb(&cards.join("\n"))
                    );
                    if cards.is_empty() {
                        feedback = format!(
                            "Query '{}' returned no specs - try more precise domain terms (don't assume; explore first).",
                            query
                        );
                    } else {
                        feedback = format!(
                            "Query '{}' returned {} spec entries (YAML shells: brief/key_points for judging; kind: cluster = merged related sections — read its section ids for depth). Pick relevant ones and read the exact section ids.\n{}\n",
                            query,
                            hit_count,
                            cards.join("\n")
                        );
                    }
                } else {
                    feedback = "Spec library not configured (--library); cannot query. Plan directly or finish.".to_string();
                }
                emit_event!(Event::Query { query, hits: cards.len(), cards: cards.clone() });
                parts.push(feedback);
            }
            Action::Read { id } => {
                // 核查询：按 id 精确取条目 body（完整返回，不截断；空容器递归聚合子树）
                // 单轮批量上限：超过 5 条跳过并提示，防单轮上下文被一次拉爆
                if batch_reads >= BATCH_READ_LIMIT {
                    parts.push(format!(
                        "(batch limit: skipped read of {id} — at most {BATCH_READ_LIMIT} reads per batch; read the rest next round)"
                    ));
                    continue;
                }
                batch_reads += 1;
                reads += 1;
                report.research_calls += 1; // 主动检索证据（read 工具调用，同 query 计）
                // 解析规范 id（补/去 doc: 前缀），事件与结果统一用规范 id
                let mut resolved = id.clone();
                let mut body = String::new();
                if let Some(conn) = &lib {
                    resolved = crate::teach::canonical_id(conn, &id);
                    // 整篇文档拦截（过量读主因：doc:X 容器聚合全子树，实测 User-Story 全文 ~9K tok）：
                    // 只允许读 section（doc:X:sN），禁止直接读 document 容器，强制经薄索引找节
                    let kind: Option<String> = conn
                        .query_row("SELECT kind FROM nodes WHERE id=?1", [&resolved], |r| r.get(0))
                        .ok();
                    if kind.as_deref() == Some("document") {
                        parts.push(format!(
                            "🚫 Read rejected: '{}' is a whole document. Read its sections (doc:X:sN) instead — use the 库导航 thin index / query shells to pick the exact sections you need.",
                            resolved
                        ));
                        continue;
                    }
                    body = entry_body(conn, &resolved);
                    // 核 body 截断（§4.3 read 定向：≤1024；判真靠 query 的 brief/kp，深挖靠读核）
                    const MAX_READ_BODY: usize = 1024;
                    if body.chars().count() > MAX_READ_BODY {
                        let cut: String = body.chars().take(MAX_READ_BODY).collect();
                        body = format!("{}\n…(truncated to {} chars)", cut, MAX_READ_BODY);
                    }
                    // 关联壳：渐进式读取的导航依据（引用关联 + 上下文关联）——
                    // 模型据此判断信息是否完整、顺哪些关联深入读，避免无脑读整文档
                    let related = related_shells(conn, &resolved, 8);
                    if !related.is_empty() {
                        body.push_str("\n\n## Related (shells)\n");
                        body.push_str(&related.join("\n"));
                    }
                    // 核读返回负载（RAG 式 KB 指标）
                    debug_eprintln!(
                        "[read] {} → {:.1} KB",
                        resolved,
                        spec_library::text::kb(&body)
                    );
                }
                if body.is_empty() {
                    parts.push(format!("Entry '{}' not found or empty. Check the id from query shells.", resolved));
                } else {
                    parts.push(format!("[{}] body:\n{}", resolved, body));
                }
                emit_event!(Event::Read { id: resolved, body });
            }
            Action::Plan { content } => {
                // 计划门禁（阶段3）：制定 plan 前必须 ① 获取足够知识（教 + query 命中）
                // ② 主动检索过（≥1 次 query/read 工具调用，防靠壳幻觉）。
                let knowledge_ok = report.knowledge_hits >= cfg.knowledge_threshold;
                let research_ok = !cfg.research_required || report.research_calls >= 1;
                if !knowledge_ok || !research_ok {
                    report.blocked += 1;
                    let feedback = if !knowledge_ok {
                        format!(
                            "🚫 Plan gate (research before implement, not a tool error): must acquire enough knowledge before planning.\n\
                             Current knowledge hits {} < threshold {}.\nAllowed next: call {{\"tool\":\"query\",\"query\":\"...\"}} first, then plan.",
                            report.knowledge_hits, cfg.knowledge_threshold
                        )
                    } else {
                        format!(
                            "🚫 Plan gate (active research required): you have knowledge but have not actively retrieved specs.\n\
                             Call {{\"tool\":\"query\",\"query\":\"...\"}} or {{\"tool\":\"read\",\"id\":\"...\"}} at least once before planning, so the plan is grounded in the spec bodies.",
                        )
                    };
                    emit_event!(Event::PlanBlock { feedback: feedback.clone() });
                    parts.push(feedback);
                } else {
                    report.plan_accepted = true;
                    // spec-kit 式：被接受的 plan 落盘为物理制品（流程状态 + 可审计）。
                    // 路径必须**相对 project_root 解析**（{root}/.speccode/tasks/<feature>/plan.md）——
                    // 否则从 SpecCode 目录启动会把 plan 写进 workspace 根的 .speccode（同 write 路径 bug）。
                    let plan_dir = match &cfg.project_root {
                        Some(root) => Path::new(root).join(".speccode/tasks").join(slugify(task)),
                        None => Path::new(".speccode/tasks").join(slugify(task)),
                    };
                    if !cfg.dry_run {
                        let _ = std::fs::create_dir_all(&plan_dir);
                        let plan_path = plan_dir.join("plan.md");
                        let _ = std::fs::write(&plan_path, &content);
                        report.plan_path = Some(plan_path.to_string_lossy().into_owned());
                    }
                    emit_event!(Event::Plan { content: content.clone() });
                    parts.push(format!(
                        "Plan accepted and saved to {} ({} hits, {} research calls). Now implement per plan (write).",
                        report.plan_path.as_deref().unwrap_or("(dry-run)"),
                        report.knowledge_hits, report.research_calls
                    ));
                }
            }
            Action::Exempt { path, reason } => {
                // 豁免审批闭环（MVP D3）：agent 请求豁免 → 架构师审批 → 豁免落地 → 重试放行
                // 需先有被拦写（violations）——取最近一次 Block 的违规 (from_comp, to_comp)
                let approved = match &cfg.exempt_mode {
                    ExemptMode::Approve => true,
                    ExemptMode::Reject => false,
                    ExemptMode::Prompt => {
                        // headless CLI：stdin 问架构师（测试用 Approve/Reject）
                        print!("Architect: approve exemption for {}? (y/N): ", path);
                        let _ = std::io::Write::flush(&mut std::io::stdout());
                        let mut line = String::new();
                        let _ = std::io::stdin().read_line(&mut line);
                        line.trim().eq_ignore_ascii_case("y")
                    }
                    // 交互外壳注入的架构师审批（TUI 弹窗等）；阻塞等 y/n
                    ExemptMode::Ask(f) => f(&path, &reason),
                };
                emit_event!(Event::Exempt { path: path.clone(), approved, reason: reason.clone() });
                if approved {
                    // 从最近 Block 事件的违规提取豁免键
                    let mut added = false;
                    for e in report.events.iter().rev() {
                        if let Event::Block { path: bp, violations, .. } = e {
                            if bp == &path && !violations.is_empty() {
                                for v in violations {
                                    let key = (v.from_comp.clone(), v.to_comp.clone());
                                    if !report.exemptions.contains(&key) {
                                        report.exemptions.push(key);
                                        report.exempt_count += 1;
                                        added = true;
                                    }
                                }
                                break;
                            }
                        }
                    }
                    parts.push(if added {
                        format!(
                            "Exemption approved for {} (component-level). Retry the same write — it will now pass.\nReason: {}",
                            path, reason
                        )
                    } else {
                        format!("Exemption approved for {} (no prior block found). Retry the write.", path)
                    });
                } else {
                    parts.push(format!(
                        "Exemption REJECTED for {}. Adjust the write to comply (agent cannot self-exempt).\nReason: {}",
                        path, reason
                    ));
                }
            }
            Action::Answer { content } => {
                // 问答任务：直接综合回答（不进入 plan/write），Answer 即完成
                emit_event!(Event::Answer { content });
                finished = true;
                break;
            }
            Action::Done { summary } => {
                // 答太短门禁：读了 ≥2 条却没用 answer 交付、摘要又过短 → 提示一次补全再 done
                let short = summary.chars().count() < 120;
                if !nudged && reads >= 2 && short {
                    nudged = true;
                    parts.push(format!(
                        "你的 done 摘要只有 {} 字，过于简略。请用 {{\"tool\":\"answer\",\"content\":\"...\"}} 输出完整回答：\n\
                         把已读到各条目中的具体技术选型逐项展开（客户端框架 / 端侧AI引擎与延迟 / 云端语言与微服务 / 数据与中间件 / 部署 / 可观测性 等），再 done。",
                        summary.chars().count()
                    ));
                    // 不结束：提示补全，for 循环自然走完（done 通常最后一个 action）
                } else {
                    emit_event!(Event::Done { summary });
                    finished = true;
                    break;
                }
            }
            Action::None => {
                if !warned_parse {
                    warned_parse = true;
                    let snippet: String = resp.chars().take(300).collect();
                    debug_eprintln!(
                        "[parse-fail] turn {} · resp[:300]: {}",
                        report.turns, snippet
                    );
                }
                parts.push("Cannot parse action; output one of the JSON actions above.".to_string());
            }
            }
        }
        // 合并本批结果进下一轮 user（answer/done 或写逃逸时不合并）
        if !finished && !skip_join && !parts.is_empty() {
            user = parts.join("\n\n");
        }
        // 关键：answer/done 必须结束本轮（原重构漏了这行，导致即使正常回答也会空转到 max_turns）
        if finished {
            break;
        }
    }
    report.elapsed_ms = t0.elapsed().as_millis();
    report
}
