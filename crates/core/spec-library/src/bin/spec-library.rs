//! 规范库 CLI：
//!   spec-library build <folder> [--out DIR] [--min-section-level N] [--chunk-tokens N]  建库
//!   spec-library query <library.db> "<query>" [--top-k N] [--no-thesaurus] [--no-graph]  检索
//! 对应建库方案 §10（建库）与 §2.7/§11（检索）。

use spec_library::build::{run_build, BuildConfig};
use spec_library::config::QueryConfig;
use spec_library::retrieve::retrieve;
use std::path::Path;

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!(
            "用法:\n  spec-library build <folder> [--out DIR] [--build-only] [--workers N]  一键完整建库（建库+词表+概述，需 GLM key）\n  spec-library query <library.db> \"<query>\" [--top-k N] [--v6]\n  spec-library vocab build <folder> [--out DIR] [--dry] [--workers N]\n  spec-library overview <library.db> [--limit N] [--workers N]"
        );
        std::process::exit(1);
    }
    match args[1].as_str() {
        "build" => run_build_cmd(&args[2..]),
        "query" => run_query_cmd(&args[2..]),
        "vocab" => run_vocab_cmd(&args[2..]),
        "overview" => run_overview_cmd(&args[2..]),
        other => {
            eprintln!("未知命令 `{}`。", other);
            std::process::exit(1);
        }
    }
}

/// L1 概述生成（P0）：叶节级模型概述 + keywords 受控选词 + aux 加注 + 文档级算法聚合。
fn run_overview_cmd(args: &[String]) -> anyhow::Result<()> {
    let mut db: Option<String> = None;
    let mut workers = 12usize;
    let mut limit: Option<usize> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--workers" => {
                i += 1;
                workers = args.get(i).and_then(|s| s.parse().ok()).unwrap_or(12);
            }
            "--limit" => {
                i += 1;
                limit = args.get(i).and_then(|s| s.parse().ok());
            }
            s if db.is_none() && !s.starts_with("--") => db = Some(s.to_string()),
            _ => {}
        }
        i += 1;
    }
    let db = db.ok_or_else(|| anyhow::anyhow!("缺少 library.db 路径"))?;
    let sc = spec_config::SpecConfig::load()?;
    let llm = spec_library::vocab::LlmJsonClient::from_config()
        .ok_or_else(|| anyhow::anyhow!("未设置 {} 环境变量——概述生成需要微模型 key", sc.llm.key_env))?;
    let lib_dir = std::path::Path::new(&db).parent().unwrap_or_else(|| std::path::Path::new("."));
    let core = spec_library::overview::load_core_concepts(&sc.vocab_paths_for(lib_dir).core)?;
    if core.is_empty() {
        anyhow::bail!("核心词表为空：{}（先跑 `spec-library vocab build`）", sc.vocab.core.display());
    }
    let mut conn = rusqlite::Connection::open(&db)?;
    let stats = spec_library::overview::generate_overviews(&mut conn, &llm, &core, workers, 1024, 8, limit)?;
    let docs = spec_library::overview::aggregate_doc_overviews(&mut conn)?;
    println!("== L1 概述生成 ==");
    println!("  叶节 {} · 成功 {} · 失败 {}", stats.sections, stats.ok, stats.failed);
    println!("  文档级概述聚合 {}", docs);
    println!("  已落库: {}", db);
    Ok(())
}

/// 词表生成：extract（确定性）→ 聚合 term_base → 核心词表 → 拓展表（模型，需 key_env 环境变量）。
/// 产物落盘规范库目录（out_dir），随规范库走。
fn run_vocab_cmd(args: &[String]) -> anyhow::Result<()> {
    // 跳过可选的 "build" 子命令词（spec-library vocab build <folder>）
    let args = if args.first().map(|s| s == "build").unwrap_or(false) { &args[1..] } else { args };
    let mut folder: Option<String> = None;
    let mut out: Option<String> = None;
    let mut dry = false;
    let mut workers = 12usize;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--out" => {
                i += 1;
                out = args.get(i).cloned();
            }
            "--dry" => dry = true,
            "--workers" => {
                i += 1;
                workers = args.get(i).and_then(|s| s.parse().ok()).unwrap_or(12);
            }
            s if folder.is_none() && !s.starts_with("--") => folder = Some(s.to_string()),
            _ => {}
        }
        i += 1;
    }
    let folder = folder.ok_or_else(|| anyhow::anyhow!("缺少输入文件夹"))?;
    let out_dir = out.unwrap_or_else(|| format!("{}_lib", folder.trim_end_matches(['/', '\\'])));

    let sc = spec_config::SpecConfig::load()?;
    let mut dry = dry;
    let llm = spec_library::vocab::LlmJsonClient::from_config();
    if llm.is_none() && !dry {
        eprintln!("[vocab] 未设置 {} 环境变量 → 降级为 --dry（只跑确定性提取）", sc.llm.key_env);
        dry = true;
    }

    // 从规范原文 parse 出节（词表基于原始 body，非 library.db 预处理 body）
    let cfg = spec_library::build::BuildConfig::from_build_section(&sc.build);
    let md_files = spec_library::build::discover_md(std::path::Path::new(&folder))?;
    let mut sections = Vec::new();
    for p in &md_files {
        let (doc, secs) = spec_library::parse::parse_markdown(p, cfg.min_section_level, cfg.chunk_tokens);
        let _ = doc;
        sections.extend(secs);
    }
    if sections.is_empty() {
        anyhow::bail!("{} 下未解析出任何节", folder);
    }

    let sum = spec_library::vocab::build_vocab(&sections, std::path::Path::new(&out_dir), llm.as_ref(), workers, dry)?;
    println!("== 词表生成（{}）==", if sum.dry { "--dry" } else { "完整" });
    println!("  确定性提取候选: {}", sum.candidates);
    println!("  术语全集（候选直出，不聚合）: {} 术语", sum.term_base_terms);
    println!("  核心词表（确定性: 分流+df≥{}）: {} 概念", spec_library::vocab::CORE_DF_THRESHOLD, sum.core);
    if sum.dry {
        println!("  模型阶段跳过（--dry / 无 key）——设 {} 后跑完整", sc.llm.key_env);
        return Ok(());
    }
    println!("  拓展表: 概念(df≥30) {} · syn {} · lower {}", sum.extension_concepts, sum.ext_syn, sum.ext_lower);
    println!("  落盘: {}/term_base.json · core_vocab.json · extension_syn.json · extension_lower.json", out_dir);
    Ok(())
}

fn run_query_cmd(args: &[String]) -> anyhow::Result<()> {
    let mut db: Option<String> = None;
    let mut query: Option<String> = None;
    let mut top_k = 10usize;
    let mut cfg = QueryConfig::default();
    let mut use_v6 = false;
    let mut stage0 = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--top-k" => {
                i += 1;
                top_k = args.get(i).and_then(|s| s.parse().ok()).unwrap_or(10);
            }
            "--no-thesaurus" => cfg.thesaurus = false,
            "--no-graph" => {
                cfg.graph_diffusion = false;
                cfg.multi_signal = false;
            }
            "--v6" => use_v6 = true,
            "--stage0" => {
                stage0 = true;
                use_v6 = true;
            }
            s if db.is_none() => db = Some(s.to_string()),
            s if query.is_none() => query = Some(s.to_string()),
            _ => {}
        }
        i += 1;
    }
    cfg.max_top_k = top_k;
    let db = db.ok_or_else(|| anyhow::anyhow!("缺少 library.db 路径"))?;
    let query = query.ok_or_else(|| anyhow::anyhow!("缺少查询文本"))?;

    let conn = rusqlite::Connection::open(&db)
        .map_err(|e| anyhow::anyhow!("无法打开规范库 {}: {}", db, e))?;
    if use_v6 {
        let sc = spec_config::SpecConfig::load()?;
        let vcfg = spec_library::v6::V6Config::from_retrieve_section(&sc.retrieve, Some(top_k));
        // 词表跟随规范库：以 library.db 所在目录为基准
        let lib_dir = std::path::Path::new(&db).parent().unwrap_or_else(|| std::path::Path::new("."));
        let vd = spec_library::v6::load_vocab_data(&sc.vocab_paths_for(lib_dir))?;
        let mut effective = query.clone();
        if stage0 {
            let llm = spec_library::vocab::LlmJsonClient::from_config()
                .ok_or_else(|| anyhow::anyhow!("阶段 0 需要微模型 key（{}）", sc.llm.key_env))?;
            let s0 = spec_library::stage0::stage0(&conn, &query, &llm, &vd)?;
            println!("== 阶段 0 意图拆解 ==");
            println!("  原任务: {}", query);
            println!("  修正任务: {}", s0.corrected_task);
            println!("  维度: {}", s0.dimension.as_deref().unwrap_or("（无）"));
            println!("  子主题: {}", if s0.sub_topics.is_empty() { "（无）".into() } else { s0.sub_topics.join("、") });
            println!("  目标文档: {}", if s0.target_docs.is_empty() { "（无）".into() } else { s0.target_docs.join(", ") });
            println!();
            effective = s0.corrected_task;
        }
        let hits = spec_library::v6::v6_retrieve(&conn, &effective, &vcfg, &vd);
        println!("== query (v6{}): {} ==", if stage0 { " · 阶段0修正" } else { "" }, effective);
        if hits.is_empty() {
            println!("  无命中");
        } else {
            println!("  | rank | id | 维度 | 名称 |");
            println!("  |---|---|---|---|");
            for (i, h) in hits.iter().enumerate() {
                println!(
                    "  | {} | {} | {} | {} |",
                    i + 1,
                    h.id,
                    h.dimension.as_deref().unwrap_or("∅"),
                    h.name
                );
            }
        }
        return Ok(());
    }
    let (hits, missing, clarify) = retrieve(&conn, &query, &cfg)?;

    println!("== query: {} ==", query);
    println!("  missing_terms: {}", if missing.is_empty() { "（无）".into() } else { missing.join("、") });
    if hits.is_empty() {
        println!("  无命中");
    } else {
        println!("  | rank | id | 维度 | 来源 | 名称 |");
        println!("  |---|---|---|---|---|");
        for (i, h) in hits.iter().enumerate() {
            println!(
                "  | {} | {} | {} | {} | {} |",
                i + 1,
                h.id,
                h.dimension.as_deref().unwrap_or("∅"),
                h.source,
                h.name
            );
        }
    }
    if let Some(c) = clarify {
        println!();
        println!("  🔎 澄清（不假定库无此信息）");
        if !c.missing_terms.is_empty() {
            println!("    缺失词（词法鸿沟→喂术语库）: {}", c.missing_terms.join("、"));
        }
        if !c.close_terms.is_empty() {
            println!("    相近的库内词（考虑换词）: {}", c.close_terms.join("、"));
        }
        if !c.candidates.is_empty() {
            println!("    部分匹配条目（请指认意图）:");
            for (id, name, dim) in &c.candidates {
                println!("      {} · {} · {}", id, dim.as_deref().unwrap_or("∅"), name);
            }
        }
    }
    Ok(())
}

fn run_build_cmd(args: &[String]) -> anyhow::Result<()> {
    let mut folder: Option<String> = None;
    let mut out: Option<String> = None;
    let mut min_level: Option<u8> = None;
    let mut chunk_tokens: Option<usize> = None;
    let mut build_only = false;
    let mut workers: Option<usize> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--out" => {
                i += 1;
                out = args.get(i).cloned();
            }
            "--min-section-level" => {
                i += 1;
                min_level = args.get(i).and_then(|s| s.parse().ok());
            }
            "--chunk-tokens" => {
                i += 1;
                chunk_tokens = args.get(i).and_then(|s| s.parse().ok());
            }
            "--workers" => {
                i += 1;
                workers = args.get(i).and_then(|s| s.parse().ok());
            }
            "--build-only" => build_only = true,
            s if folder.is_none() => folder = Some(s.to_string()),
            _ => {}
        }
        i += 1;
    }
    let folder = folder.ok_or_else(|| anyhow::anyhow!("缺少输入文件夹"))?;
    let out_dir = out.unwrap_or_else(|| format!("{}_lib", folder.trim_end_matches(['/', '\\'])));

    // 微模型检查（词表拓展表 + L1 概述需要）：model_url + API key + 联通测试；--build-only 跳过
    let sc = spec_config::SpecConfig::load()?;
    let workers = workers.unwrap_or(sc.llm.workers.max(1)); // 配置 llm.workers，CLI --workers 覆盖
    let llm = if build_only {
        None
    } else {
        let llm = spec_library::vocab::LlmJsonClient::from_config().ok_or_else(|| {
            anyhow::anyhow!(
                "未配置微模型 API key：设 {} 环境变量后重跑（词表拓展表 + L1 概述生成需要）。\n  若只需确定性建库，用 --build-only",
                sc.llm.key_env
            )
        })?;
        if llm.endpoint.trim().is_empty() {
            anyhow::bail!("未配置 model_url：spec-config.yaml 的 llm.endpoint");
        }
        println!("== 微模型检查 ==");
        println!("  模型: {} @ {}", llm.model, llm.endpoint);
        println!("  并行: {}", workers);
        println!("  联通测试...");
        let resp = llm
            .ping()
            .map_err(|e| anyhow::anyhow!("微模型联通失败（检查 model_url / API key / 模型名）: {}", e))?;
        println!("  ✓ 联通测试通过: {}", resp);
        Some(llm)
    };

    // 完整建库流程（§3.0）：①切分+词表提炼 → ②词表+语义提炼（微模型）→ ③维度分类（软信号）
    // → ④图关联（显式+隐式）→ ⑤构建，由 run_build 编排（build-only 传 llm=None 跳过模型阶段）
    let mut cfg = BuildConfig::from_build_section(&sc.build);
    if let Some(v) = min_level {
        cfg.min_section_level = v;
    }
    if let Some(v) = chunk_tokens {
        cfg.chunk_tokens = v;
    }
    let start = std::time::Instant::now();
    let (hash, stats) = run_build(Path::new(&folder), &cfg, Path::new(&out_dir), llm.as_ref(), workers)?;
    let elapsed = start.elapsed();
    let (tin, tout, calls) = llm.as_ref().map(|l| l.token_usage()).unwrap_or((0, 0, 0));
    println!("== 建库完成报告 ==");
    println!("  规范库: {}/library.db", out_dir);
    println!("  文档 {} · 章节 {} · 节点 {} · 边 {}", stats.docs, stats.sections, stats.nodes, stats.edges);
    println!("  build_hash: {}", hash);
    if build_only {
        println!("  （--build-only：仅确定性建库——无词表/概述/隐式边）");
    } else {
        println!("  模型调用 {} 次 · 输入 {} tok · 输出 {} tok · 总 {} tok", calls, tin, tout, tin + tout);
        println!("  ✓ 完整流程完成（词表 + L1 概述 + 维度软信号 + 隐式边）");
    }
    println!("  耗时: {} m {} s", elapsed.as_secs() / 60, elapsed.as_secs() % 60);
    Ok(())
}
