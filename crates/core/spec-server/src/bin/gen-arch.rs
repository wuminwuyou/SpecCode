//! gen-arch CLI（M1 正式化）— 纯算法结构逆向，产出架构规约（architecture.yaml）
//!
//! 用法: gen-arch <source_root> [--output <path>] [--roots r1,r2]
//!   source_root: 项目根目录（自动探测 src/main/java、java、src、app 等）
//!   --output:    规约输出路径（默认 <source_root>/.speccode/.architecture/architecture.yaml）

use std::collections::HashMap;
use std::path::Path;

use spec_algo::recover;
use spec_algo::skeleton::{SkeletonInput, SkelObject};
use spec_scan::scan::{scan_lite, ScanConfig};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("用法: gen-arch <source_root> [--output <path>] [--roots r1,r2]");
        std::process::exit(1);
    }
    let source_root = &args[1];
    let mut output: Option<String> = None;
    let mut roots = vec![
        "src/main/java".to_string(),
        "java".to_string(),
        "src".to_string(),
        "app".to_string(),
    ];
    let mut i = 2;
    while i < args.len() {
        match args[i].as_str() {
            "--output" => {
                output = args.get(i + 1).cloned();
                i += 2;
            }
            "--roots" => {
                if let Some(r) = args.get(i + 1) {
                    roots = r.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
                }
                i += 2;
            }
            _ => i += 1,
        }
    }

    let cfg = ScanConfig { roots, excludes: vec![] };
    let scan = match scan_lite(Path::new(source_root), &cfg) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("扫描失败: {}", e);
            std::process::exit(1);
        }
    };
    println!("gen-arch: 扫描 {} 个对象，{} 条依赖", scan.objects.len(), scan.deps.len());

    let input = SkeletonInput {
        objects: scan
            .objects
            .iter()
            .map(|o| SkelObject { id: o.id.clone(), path: o.rel_path.clone(), lang: o.lang.clone() })
            .collect(),
        deps: scan.deps.clone(),
    };
    let ir = recover(&input);
    println!("gen-arch: 恢复 {} 模块 / {} 组件 / {} 关系 / {} 规则（自动视点）",
        ir.modules.len(), ir.components.len(), ir.relations.len(), ir.rules.len());

    let yaml = serialize_arch(&ir, source_root);
    let out_path = output.unwrap_or_else(|| {
        format!(
            "{}/.speccode/.architecture/architecture.yaml",
            source_root.trim_end_matches('/')
        )
    });
    if let Some(parent) = Path::new(&out_path).parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    match std::fs::write(&out_path, yaml) {
        Ok(_) => println!("gen-arch: 规约已生成 → {}", out_path),
        Err(e) => {
            eprintln!("写入失败: {}", e);
            std::process::exit(1);
        }
    }
}

/// 规约序列化（规范格式：modules 嵌套 components + relations + rules + system）
fn serialize_arch(ir: &spec_algo::ArchitectureIR, source_root: &str) -> String {
    let mut mod_components: HashMap<String, Vec<serde_json::Value>> = HashMap::new();
    for c in &ir.components {
        mod_components.entry(c.module_id.clone()).or_default().push(serde_json::json!({
            "id": c.id,
            "name": c.name,
            "description": c.description.clone().unwrap_or_default(),
            "packages": c.packages,
        }));
    }
    let modules: Vec<serde_json::Value> = ir
        .modules
        .iter()
        .map(|m| {
            let comps = mod_components.get(&m.id).cloned().unwrap_or_default();
            let desc = m
                .description
                .clone()
                .unwrap_or_else(|| format!("包含 {} 个组件", comps.len()));
            serde_json::json!({
                "id": m.id,
                "name": m.name,
                "level": m.level,
                "kind": m.kind,
                "description": desc,
                "components": comps,
            })
        })
        .collect();
    let relations: Vec<serde_json::Value> = ir
        .relations
        .iter()
        .map(|r| {
            serde_json::json!({
                "id": r.id, "from": r.from, "to": r.to, "weight": r.weight, "type": "DEPENDS_ON",
            })
        })
        .collect();
    let rules: Vec<serde_json::Value> = ir
        .rules
        .iter()
        .map(|r| {
            serde_json::json!({
                "id": r.id,
                "scope": format!("{:?}", r.scope).to_uppercase(),
                "type": format!("{:?}", r.r#type).to_uppercase(),
                "from": r.from,
                "to": r.to,
                "description": r.description,
                "text": r.text,
            })
        })
        .collect();

    let arch = serde_json::json!({
        "version": "1.0",
        "projectId": "recovered",
        "system": {
            "name": "恢复架构",
            "type": "单体",
            "description": format!("纯算法恢复（自动视点）@ {}", source_root),
        },
        "modules": modules,
        "relations": relations,
        "rules": rules,
    });
    serde_yaml::to_string(&arch).unwrap_or_default()
}
