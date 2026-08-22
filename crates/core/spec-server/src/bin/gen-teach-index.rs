//! gen-teach-index CLI — 生成「教」的常驻薄索引（Agent 约束层 §3.2.1）
//!
//! 用法: gen-teach-index [--arch <architecture.yaml>] [--out <目录>]
//!   生成:
//!   - rules-thin.yaml   模块边界表 + 约束摘要（常驻上下文）
//!   - routes.yaml       意图正则 → skill 路由表
//!   打印 CLAUDE.md `@` 注入片段。
//!
//! 注意：这是**索引/摘要**（常驻上下文用），不是规约的完整翻译——
//! 完整规则仍按需通过 guard-query 检索 YAML 原切片（YAML 单一真相源）。
//!
//! 生成逻辑统一在 spec_server::teach（零 LLM 程序派生，与 speccode init 共用）。

use std::path::{Path, PathBuf};

use spec_domain::arch::parse_arch_yaml;
use spec_server::teach;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut arch_path: Option<String> = None;
    let mut out_dir: Option<String> = None;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--arch" => {
                arch_path = args.get(i + 1).cloned();
                i += 2;
            }
            "--out" => {
                out_dir = args.get(i + 1).cloned();
                i += 2;
            }
            _ => i += 1,
        }
    }

    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .unwrap()
        .to_path_buf();
    let arch = arch_path
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("test/UnibridgeBackend/.speccode/.architecture/architecture.yaml"));
    let out = out_dir
        .map(PathBuf::from)
        .unwrap_or_else(|| arch.parent().unwrap().to_path_buf());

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

    // 薄索引 + 路由表（确定性派生，见 spec_server::teach）
    let thin = teach::thin_index_yaml(&model);
    let routes = teach::routes_yaml();

    let thin_path = out.join("rules-thin.yaml");
    let _ = std::fs::create_dir_all(&out);
    match std::fs::write(&thin_path, &thin) {
        Ok(_) => println!("rules-thin.yaml 已生成 → {}", thin_path.display()),
        Err(e) => eprintln!("写入失败: {}", e),
    }
    let routes_path = out.join("routes.yaml");
    match std::fs::write(&routes_path, &routes) {
        Ok(_) => println!("routes.yaml 已生成 → {}", routes_path.display()),
        Err(e) => eprintln!("写入失败: {}", e),
    }

    // CLAUDE.md @ 注入片段
    println!();
    println!("=== CLAUDE.md 注入片段（加入项目 CLAUDE.md）===");
    println!(
        "<!-- 教：常驻薄索引（gen-teach-index 生成，architecture.yaml 变更后重新生成） -->\n@{}",
        thin_path.display()
    );
}
