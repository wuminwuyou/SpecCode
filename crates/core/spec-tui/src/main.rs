//! spec-tui CLI：类 Claude Code 终端外壳。
//! `spec-tui --project <dir> [--model <id>] [--max-turns N] [--log <path>] [task...]`
//! `--project` 时解析 `.speccode/library.db` + `architecture.yaml`（单一源）。
//! 会话日志默认 `SpecCode/.speccode/logs/spec-tui.log`（`--log` 覆盖）——alt-screen
//! 下终端无 scrollback，完整输出从日志取。

use spec_harness::HarnessConfig;
use spec_llm::{DeepSeekClient, LlmConfig};
use std::path::{Path, PathBuf};

/// ArchitectPilot 根（crate 在 ArchitectPilot/SpecCode/crates/core/spec-tui → nth(4)）。
fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(4)
        .unwrap()
        .to_path_buf()
}

/// 解析项目目录：绝对路径直接用；相对路径先相对 ArchitectPilot 根，cwd 兜底。
fn resolve_project_dir(s: &str) -> PathBuf {
    let p = Path::new(s);
    if p.is_absolute() {
        return p.to_path_buf();
    }
    // 优先 ArchitectPilot 根（与 spec-server project_dir_from 一致），cwd 兜底
    let from_root = root().join(s);
    if from_root.is_dir() {
        from_root
    } else {
        std::env::current_dir().unwrap_or_else(|_| from_root).join(s)
    }
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut project: Option<String> = None;
    let mut library: Option<String> = None;
    let mut arch: Option<String> = None;
    let mut model: Option<String> = None;
    let mut max_turns: Option<usize> = None;
    let mut log_path: Option<PathBuf> = None;
    let mut endpoint: Option<String> = None;
    let mut api_key: Option<String> = None;
    let mut task: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--project" => { i += 1; project = args.get(i).cloned(); }
            "--library" => { i += 1; library = args.get(i).cloned(); }
            "--arch" => { i += 1; arch = args.get(i).cloned(); }
            "--model" => { i += 1; model = args.get(i).cloned(); }
            "--max-turns" => { i += 1; max_turns = args.get(i).and_then(|s| s.parse().ok()); }
            "--log" => { i += 1; log_path = args.get(i).map(PathBuf::from); }
            "--endpoint" => { i += 1; endpoint = args.get(i).cloned(); }
            "--api-key" => { i += 1; api_key = args.get(i).cloned(); }
            s if task.is_none() => task = Some(s.to_string()),
            _ => {}
        }
        i += 1;
    }

    // --project：解析单一源（.speccode/library.db + architecture.yaml）
    // 相对路径相对 ArchitectPilot 根（或 cwd 兜底）——从任何位置跑都能找到测试集
    let (resolved_lib, resolved_arch, project_dir) = match &project {
        Some(dir) => {
            let d = resolve_project_dir(dir);
            let lib_p = d.join(".speccode/library.db");
            let arch_p = d.join(".speccode/.architecture/architecture.yaml");
            (
                if lib_p.is_file() {
                    Some(lib_p.to_string_lossy().into_owned())
                } else {
                    library
                },
                if arch_p.is_file() {
                    Some(arch_p.to_string_lossy().into_owned())
                } else {
                    arch
                },
                Some(d),
            )
        }
        None => (library, arch, None),
    };

    let mut llm_cfg = LlmConfig::default();
    if let Some(m) = model {
        llm_cfg.model = m;
    }
    // --endpoint / --api-key：指向本地监听代理（诊断用），或自定义服务
    if let Some(e) = endpoint {
        llm_cfg.endpoint = e;
    }
    if let Some(k) = api_key {
        llm_cfg.api_key = Some(k);
    }
    let mut cfg = HarnessConfig::default();
    cfg.library_path = resolved_lib;
    cfg.arch_path = resolved_arch;
    // 写路径根：--project 目录；未指定时兜底 cwd。
    // 模型输出相对 project_root（如 src/app/... → {project}/src/app/...），
    // 否则从 SpecCode 目录启动会把 Agent 生成的文件写进 workspace 根。
    cfg.project_root = Some(
        project_dir
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| {
                std::env::current_dir()
                    .map(|d| d.to_string_lossy().into_owned())
                    .unwrap_or_default()
            }),
    );
    // 多轮对话：每个任务内 Q&A 需多次 query/read/answer，默认放宽到 12（与 spec-server 一致）
    cfg.max_turns = max_turns.unwrap_or(12);

    // 会话日志：跟随项目（--project 目录的 .speccode/logs/spec-tui.log；--log 覆盖；无 --project 兜底 SpecCode）
    let log = match log_path {
        Some(p) => Some(spec_tui::log::TuiLog::new(p)?),
        None => {
            let log_dir = cfg
                .project_root
                .as_ref()
                .map(|p| std::path::Path::new(p).join(".speccode/logs"))
                .unwrap_or_else(|| root().join("SpecCode/.speccode/logs"));
            Some(spec_tui::log::TuiLog::new(log_dir.join("spec-tui.log"))?)
        }
    };
    // 进 TUI 前告知日志位置（alt-screen 恢复后仍在原屏幕可见）
    if let Some(l) = &log {
        eprintln!("spec-tui: 会话日志 → {}", l.path.display());
    }

    spec_tui::run_tui(Box::new(DeepSeekClient::new(llm_cfg)), cfg, task, log)
}
