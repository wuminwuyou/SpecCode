//! guard-validate CLI — 代码级增量检查（M2.5 /guard/validate）的开发者可见验证
//!
//! 用法: guard-validate --file <文件路径> [--arch <architecture.yaml>]
//!   读文件 → 提取 imports（正则）→ 判定跨模块 import 是否违反 GLOBAL DENY → 输出违规/通过
//!
//! 用途：用户跑一条命令，肉眼看到"这个文件写的 import 是否违规"。

use std::path::{Path, PathBuf};

use regex::Regex;
use spec_domain::arch::parse_arch_yaml;
use spec_domain::codecheck::{check_dependencies, serialize_violations};
use spec_domain::retrieval::resolve_component;
use spec_scan::scan::extract_deps;

/// 提取 package 声明（新文件不在源码树时用于解析所属模块）
fn extract_package(content: &str) -> Option<String> {
    let re = Regex::new(r"(?m)^package\s+([\w.]+)\s*;").unwrap();
    re.captures(content)
        .and_then(|c| c.get(1).map(|m| m.as_str().to_string()))
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut file_path: Option<String> = None;
    let mut arch_path: Option<String> = None;
    let mut explicit_imports: Option<String> = None;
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
            "--imports" => {
                explicit_imports = args.get(i + 1).cloned();
                i += 2;
            }
            _ => i += 1,
        }
    }
    let file = match file_path {
        Some(f) => f,
        None => {
            eprintln!("用法: guard-validate --file <文件路径> [--arch <architecture.yaml>] [--imports a,b,c]");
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
        .unwrap_or_else(|| root.join("test/UnibridgeBackend/.SpecCode/.architecture/architecture.yaml"));

    let yaml = match std::fs::read_to_string(&arch) {
        Ok(y) => y,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            // greenfield 期：规约尚未生成 → 无约束可校验，no-op 放行
            // （hook 依赖此行为：无规约时不误拦任何写入）
            println!("file: {}", file);
            println!("spec: none ({} 不存在——无规约，跳过校验)", arch.display());
            println!("violations: 0");
            println!("=> 通过（无规约，no-op 放行）");
            std::process::exit(0);
        }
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
    let content = match std::fs::read_to_string(&file) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("读取 {} 失败: {}", file, e);
            std::process::exit(1);
        }
    };

    // B2 diff 增量：--imports 时只校验指定 import（hook 传新增 import）；
    // 否则整文件模式用 B3 五关系提取（import + extends + implements + 全限定名引用，正则版）
    let imports: Vec<String> = match &explicit_imports {
        Some(list) => list
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect(),
        None => extract_deps(&content, "java"),
    };
    let package = extract_package(&content);
    let module = resolve_component(&model, &file);
    println!("file: {}", file);
    match &module {
        Some(c) => {
            let m = model.modules.iter().find(|m| m.id == c.module_id);
            match m {
                Some(m) => println!("module: {} ({})", m.name, m.id),
                None => println!("module: <unknown>"),
            }
        }
        None => match &package {
            Some(p) => println!("module: <按 package 解析: {}>", p),
            None => println!("module: <未匹配>"),
        },
    }
    println!("package: {}", package.clone().unwrap_or_else(|| "-".into()));
    println!("imports: {}", imports.len());
    for imp in &imports {
        println!("  - {}", imp);
    }

    let violations = check_dependencies(&model, &file, package.as_deref(), &imports);
    println!();
    print!("{}", serialize_violations(&violations));
    if violations.is_empty() {
        println!("=> 通过（无违规 import）");
    } else {
        println!("=> 发现 {} 条违规 import（将被护栏拦截）", violations.len());
    }
}
