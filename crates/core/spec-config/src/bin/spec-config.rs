//! spec-config CLI：统一配置 + 词表管理辅助。
//!
//!   spec-config init [--path PATH]      生成默认 spec-config.yaml（已存在跳过）
//!   spec-config show                    打印当前配置各节
//!   spec-config vocab list              列词表文件路径 + 概念数
//!   spec-config vocab check             校验 4 个词表 JSON 结构（非法字段报错）

use spec_config::SpecConfig;
use std::path::{Path, PathBuf};

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(|s| s.as_str()) {
        Some("init") => init_cmd(&args[2..]),
        Some("show") => show_cmd(),
        Some("vocab") => vocab_cmd(&args[2..]),
        _ => {
            eprintln!(
                "用法:\n  spec-config init [--path PATH]\n  spec-config show\n  spec-config vocab list|check"
            );
            std::process::exit(1);
        }
    }
}

fn init_cmd(args: &[String]) -> anyhow::Result<()> {
    let mut path = PathBuf::from("spec-config.yaml");
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--path" {
            i += 1;
            if let Some(p) = args.get(i) {
                path = PathBuf::from(p);
            }
        }
        i += 1;
    }
    if path.exists() {
        println!("已存在（跳过）: {}", path.display());
        return Ok(());
    }
    SpecConfig::write_default(&path)?;
    println!("已生成默认配置: {}", path.display());
    Ok(())
}

fn show_cmd() -> anyhow::Result<()> {
    let sc = SpecConfig::load()?;
    println!("== SpecConfig ==");
    println!("来源: {}", sc.source.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "（内建默认，无配置文件）".into()));
    println!("base_dir: {}", sc.base_dir.display());
    println!();
    println!("[llm]");
    println!("  endpoint: {}", sc.llm.endpoint);
    println!("  model: {}", sc.llm.model);
    println!("  max_tokens: {}", sc.llm.max_tokens);
    println!("  temperature: {}", sc.llm.temperature);
    println!("  key_env: {}（api_key: {}）", sc.llm.key_env,
             if sc.llm.api_key().is_some() { "已设置" } else { "未设置" });
    println!();
    println!("[build]");
    println!("  min_section_level: {}", sc.build.min_section_level);
    println!("  chunk_tokens: {}", sc.build.chunk_tokens);
    println!("  core_df_threshold: {}", sc.build.core_df_threshold);
    println!();
    println!("[retrieve]");
    println!("  top_k: {}", sc.retrieve.top_k);
    println!("  w_density: {}", sc.retrieve.w_density);
    println!("  w_struct: {}", sc.retrieve.w_struct);
    println!("  aux_weight: {}", sc.retrieve.aux_weight);
    println!("  diversity_cap: {}", sc.retrieve.diversity_cap);
    println!("  ext_min_terms: {}", sc.retrieve.ext_min_terms);
    println!("  ext_trigger: {}", sc.retrieve.ext_trigger);
    println!("  w_kw: {}", sc.retrieve.w_kw);
    println!();
    println!("[vocab]（相对规范库目录，词表跟随规范库走）");
    println!("  core: {}", sc.vocab.core.display());
    println!("  term_base: {}", sc.vocab.term_base.display());
    println!("  extension_syn: {}", sc.vocab.extension_syn.display());
    println!("  extension_lower: {}", sc.vocab.extension_lower.display());
    Ok(())
}

/// 解析规范库目录：--lib-dir 优先，默认 cwd（词表在规范库目录内，与 library.db 同级）。
fn lib_dir_of(args: &[String]) -> PathBuf {
    let mut lib = PathBuf::from(".");
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--lib-dir" {
            i += 1;
            if let Some(d) = args.get(i) {
                lib = PathBuf::from(d);
            }
        }
        i += 1;
    }
    lib
}

fn vocab_cmd(args: &[String]) -> anyhow::Result<()> {
    let sc = SpecConfig::load()?;
    let lib = lib_dir_of(args);
    let vp = sc.vocab_paths_for(&lib);
    match args.first().map(|s| s.as_str()) {
        Some("list") => {
            println!("== 词表文件（规范库: {}）==", if lib.to_string_lossy() == "." { "<cwd>".into() } else { lib.display().to_string() });
            print_stat("核心词表 (core)", &vp.core, "core");
            print_stat("检索术语 (term_base)", &vp.term_base, "core");
            print_stat("拓展表·syn", &vp.extension_syn, "ext");
            print_stat("拓展表·lower", &vp.extension_lower, "ext");
            Ok(())
        }
        Some("check") => {
            let mut ok = true;
            ok &= check_stat(&vp.core, "core")?;
            ok &= check_stat(&vp.term_base, "core")?;
            ok &= check_stat(&vp.extension_syn, "ext")?;
            ok &= check_stat(&vp.extension_lower, "ext")?;
            if ok {
                println!("✓ 规范库词表全部合法");
            } else {
                anyhow::bail!("词表校验失败（见上）");
            }
            Ok(())
        }
        _ => {
            eprintln!("用法: spec-config vocab list|check [--lib-dir DIR]（默认 cwd = 规范库目录）");
            std::process::exit(1);
        }
    }
}

fn read_json(path: &Path) -> anyhow::Result<serde_json::Value> {
    let raw = std::fs::read_to_string(path)
        .map_err(|e| anyhow::anyhow!("读取 {} 失败: {}", path.display(), e))?;
    serde_json::from_str(&raw).map_err(|e| anyhow::anyhow!("{} 非合法 JSON: {}", path.display(), e))
}

fn print_stat(label: &str, path: &Path, kind: &str) {
    if !path.is_file() {
        println!("  {} : {}  (缺失)", label, path.display());
        return;
    }
    match read_json(path) {
        Ok(v) => match kind {
            "core" => {
                let groups = v.get("groups").and_then(|g| g.as_object()).map(|m| m.len()).unwrap_or(0);
                let singles = v.get("singletons").and_then(|s| s.as_array()).map(|a| a.len()).unwrap_or(0);
                println!("  {} : {}  groups={} singletons={}", label, path.display(), groups, singles);
            }
            _ => {
                let n = v.as_object().map(|m| m.len()).unwrap_or(0);
                println!("  {} : {}  concepts={}", label, path.display(), n);
            }
        },
        Err(_) => println!("  {} : {}  (JSON 解析失败)", label, path.display()),
    }
}

fn check_stat(path: &Path, kind: &str) -> anyhow::Result<bool> {
    println!("检查: {}", path.display());
    if !path.is_file() {
        anyhow::bail!("  文件不存在");
    }
    let v = read_json(path)?;
    let obj = v.as_object().ok_or_else(|| anyhow::anyhow!("  顶层应为 JSON 对象"))?;
    match kind {
        "core" => {
            let groups = obj.get("groups").and_then(|g| g.as_object()).ok_or_else(|| {
                anyhow::anyhow!("  缺少 'groups' 对象（{{concept: [members]}}）")
            })?;
            for (c, m) in groups {
                let arr = m.as_array().filter(|a| !a.is_empty()).ok_or_else(|| {
                    anyhow::anyhow!("  概念 '{}' 的 members 应为非空数组", c)
                })?;
                for x in arr {
                    if x.as_str().is_none() {
                        anyhow::bail!("  概念 '{}' 的 member 应为字符串", c);
                    }
                }
            }
            println!("  ✓ groups={}", groups.len());
            Ok(true)
        }
        _ => {
            for (c, m) in obj {
                let arr = m.as_array().ok_or_else(|| {
                    anyhow::anyhow!("  概念 '{}' 的值应为数组", c)
                })?;
                for x in arr {
                    if x.as_str().is_none() {
                        anyhow::bail!("  概念 '{}' 的成员应为字符串", c);
                    }
                }
            }
            println!("  ✓ concepts={}", obj.len());
            Ok(true)
        }
    }
}
