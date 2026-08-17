//! gen-arch-llm CLI — LLM 版结构逆向（§9），产出架构规约（architecture.yaml）+ 布局（layout.yaml）
//!
//! 用法: gen-arch-llm <source_root> [--output <path>] [--layout <path>] [--roots r1,r2] [--api-key KEY]
//!   source_root: 项目根目录（自动探测 src/main/java、java、src、app 等）
//!   --output:    规约输出路径（默认 <source_root>/.SpecCode/.architecture/architecture.yaml）
//!   --layout:    布局输出路径（默认 <source_root>/.SpecCode/.architecture/layout.yaml）
//!
//! 代码隔离（§9.7）：LLM 版结构逆向独立于 spec-algo 纯算法，复用 spec-scan 确定性事实层；
//! 布局用服务层 LayoutEngine（spec_server::layout）。

use std::path::Path;

use spec_algo_llm::evidence;
use spec_algo_llm::{recover_llm, serialize_arch};
use spec_llm::{DeepSeekClient, LlmConfig};
use spec_scan::scan::{scan_lite, ScanConfig};
use spec_server::layout::LayoutEngine;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("用法: gen-arch-llm <source_root> [--output <path>] [--layout <path>] [--roots r1,r2] [--api-key KEY]");
        std::process::exit(1);
    }
    let source_root = &args[1];
    let mut output: Option<String> = None;
    let mut layout_out: Option<String> = None;
    let mut roots = vec![
        "src/main/java".to_string(),
        "java".to_string(),
        "src".to_string(),
        "app".to_string(),
    ];
    let mut excludes: Vec<String> = vec![];
    let mut api_key: Option<String> = std::env::var("DEEPSEEK_API_KEY").ok();
    let mut i = 2;
    while i < args.len() {
        match args[i].as_str() {
            "--output" => {
                output = args.get(i + 1).cloned();
                i += 2;
            }
            "--layout" => {
                layout_out = args.get(i + 1).cloned();
                i += 2;
            }
            "--roots" => {
                if let Some(r) = args.get(i + 1) {
                    roots = r.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
                }
                i += 2;
            }
            "--excludes" => {
                if let Some(r) = args.get(i + 1) {
                    excludes = r.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
                }
                i += 2;
            }
            "--api-key" => {
                api_key = args.get(i + 1).cloned();
                i += 2;
            }
            _ => i += 1,
        }
    }
    if api_key.is_none() {
        eprintln!("缺少 API key：请设置环境变量 DEEPSEEK_API_KEY 或传 --api-key");
        std::process::exit(1);
    }

    // 阶段 0：扫描（确定性事实层）
    let cfg = ScanConfig { roots, excludes };
    let scan = match scan_lite(Path::new(source_root), &cfg) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("扫描失败: {}", e);
            std::process::exit(1);
        }
    };
    let project = Path::new(source_root)
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "project".to_string());
    let evidence = evidence::extract(&project, &scan);
    println!(
        "gen-arch-llm: 扫描 {} 个对象，{} 条依赖，证据 {} 顶层包",
        scan.objects.len(),
        scan.deps.len(),
        evidence.tree.len()
    );

    // 阶段 2：LLM 恢复（Prompt Contract → 自由判断 → YAML）
    let client = DeepSeekClient::new(LlmConfig {
        api_key,
        ..LlmConfig::default()
    });
    println!("gen-arch-llm: 调用 LLM（{}）...", client.config.model);
    let ir = match recover_llm(&project, &scan, &client) {
        Ok(ir) => ir,
        Err(e) => {
            eprintln!("LLM 恢复失败: {}", e);
            std::process::exit(1);
        }
    };
    println!(
        "gen-arch-llm: LLM 恢复 {} 模块 / {} 组件 / {} 关系 / {} 规则，架构类型 = {}",
        ir.modules.len(),
        ir.components.len(),
        ir.relations.len(),
        ir.rules.len(),
        ir.architecture_type
    );
    if !ir.ambiguities.is_empty() {
        println!("gen-arch-llm: ⚠️ {} 条歧义待架构师裁决:", ir.ambiguities.len());
        for a in &ir.ambiguities {
            println!("   - {}", a);
        }
    }

    // 序列化规约
    let yaml = serialize_arch(&ir, source_root);
    let out_path = output.unwrap_or_else(|| {
        format!(
            "{}/.SpecCode/.architecture/architecture.yaml",
            source_root.trim_end_matches('/')
        )
    });
    if let Some(parent) = Path::new(&out_path).parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    match std::fs::write(&out_path, yaml) {
        Ok(_) => println!("gen-arch-llm: 规约已生成 → {}", out_path),
        Err(e) => {
            eprintln!("写入失败: {}", e);
            std::process::exit(1);
        }
    }

    // 布局（服务层 LayoutEngine：architecture.yaml → layout.yaml）
    let layout_path = layout_out.unwrap_or_else(|| {
        format!(
            "{}/.SpecCode/.architecture/layout.yaml",
            source_root.trim_end_matches('/')
        )
    });
    let arch_yaml = std::fs::read_to_string(&out_path).unwrap_or_default();
    match LayoutEngine::generate_from_yaml(&arch_yaml, None) {
        Ok(layout) => {
            if let Some(parent) = Path::new(&layout_path).parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            match serde_yaml::to_string(&layout) {
                Ok(y) => {
                    let _ = std::fs::write(&layout_path, y);
                    println!("gen-arch-llm: 布局已生成 → {}", layout_path);
                }
                Err(e) => eprintln!("布局序列化失败: {}", e),
            }
        }
        Err(e) => eprintln!("布局生成失败: {}", e),
    }

    println!("gen-arch-llm: 完成。");
}
