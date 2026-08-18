//! guard-query CLI — 规约检索内核（Task A）的开发者可见验证
//!
//! 用法: guard-query --file <文件路径> [--arch <architecture.yaml>]
//!   输入文件路径 → 输出所属模块 + 相关规则 + 相关豁免（YAML 原切片）
//!
//! 用途：用户跑一条命令，肉眼看到"该文件属于哪个模块、涉及哪些规则"，确认检索内核生效。

use std::path::{Path, PathBuf};

use spec_domain::arch::parse_arch_yaml;
use spec_domain::retrieval::{retrieve, serialize_slice};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut file_path: Option<String> = None;
    let mut arch_path: Option<String> = None;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--file" => {
                file_path = args.get(i + 1).cloned();
                i += 2;
            }
            "--arch" => {
                arch_path = args.get(i + 1).cloned();
                i += 2;
            }
            _ => i += 1,
        }
    }
    let file = match file_path {
        Some(f) => f,
        None => {
            eprintln!("用法: guard-query --file <文件路径> [--arch <architecture.yaml>]");
            std::process::exit(1);
        }
    };

    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .unwrap()
        .to_path_buf();
    let arch = arch_path
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("test/UnibridgeBackend/.speccode/.architecture/architecture.yaml"));

    let yaml = match std::fs::read_to_string(&arch) {
        Ok(y) => y,
        Err(e) => {
            eprintln!("读取 {} 失败: {}", arch.display(), e);
            std::process::exit(1);
        }
    };
    let model = match parse_arch_yaml(&yaml) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("解析失败: {}", e);
            std::process::exit(1);
        }
    };

    let result = retrieve(&model, &file);
    print!("{}", serialize_slice(&result));
}
