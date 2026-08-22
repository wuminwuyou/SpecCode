//! guard-validate CLI — 代码级增量检查（M2.5 /guard/validate）的开发者可见验证
//!
//! 用法: guard-validate --file <文件路径> [--arch <architecture.yaml>] [--imports a,b,c]
//!        guard-validate --project <项目根> [--arch <architecture.yaml>]
//!   单文件模式：读文件 → tree-sitter 五关系提取 → 判定跨模块依赖是否违反 GLOBAL DENY
//!   项目模式：scan_lite 全项目依赖图 → BFS 传递闭包 → 检出「借道」间接依赖违规
//!
//! 用途：用户跑一条命令，肉眼看到"这个文件写的依赖是否违规" / "项目里有没有借道绕过"。

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};

use regex::Regex;
use spec_domain::arch::{load_arch_with_exemptions, ArchModel};
use spec_domain::codecheck::{check_dependencies, serialize_violations};
use spec_domain::ir::{RuleScope, RuleType};
use spec_domain::retrieval::{resolve_component, resolve_fqn};
use spec_scan::scan::{extract_deps, scan_lite, ScanConfig};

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
    let mut project_path: Option<String> = None;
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
            "--project" => {
                project_path = args.get(i + 1).cloned();
                i += 2;
            }
            _ => i += 1,
        }
    }
    let file = match file_path {
        Some(f) => f,
        None => match &project_path {
            Some(_) => String::new(), // 项目模式不需 file
            None => {
                eprintln!("用法: guard-validate --file <文件路径> [--arch <architecture.yaml>] [--imports a,b,c]\n      guard-validate --project <项目根> [--arch <architecture.yaml>]");
                std::process::exit(1);
            }
        },
    };

    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .unwrap()
        .to_path_buf();
    let arch = arch_path
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("test/UnibridgeBackend/.speccode/.architecture/architecture.yaml"));

    let model = if !arch.exists() {
        // greenfield 期：规约尚未生成 → 无约束可校验，no-op 放行
        // （hook 依赖此行为：无规约时不误拦任何写入）
        println!("file: {}", file);
        println!("spec: none ({} 不存在——无规约，跳过校验)", arch.display());
        println!("violations: 0");
        println!("=> 通过（无规约，no-op 放行）");
        std::process::exit(0);
    } else {
        match load_arch_with_exemptions(&arch) {
            Ok(m) => m,
            Err(e) => {
                eprintln!("加载 {} 失败: {}", arch.display(), e);
                std::process::exit(1);
            }
        }
    };
    if let Some(proj) = project_path {
        run_project_check(&model, Path::new(&proj));
        return;
    }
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

/// 项目级借道检测（BFS 传递闭包反绕过）
///
/// scan_lite 全项目依赖图 → 对每个 GLOBAL DENY (ma, mb)，检查 ma 模块对象是否
/// 通过中间对象**间接**触达 mb。直接边（A→C）由单文件检查拦；这里只报借道链
/// （A → X → C，路径 ≥ 3），即"借道中间模块藏依赖"的绕过。
fn run_project_check(arch: &ArchModel, root: &Path) {
    let cfg = ScanConfig {
        roots: vec![
            "src/main/java".to_string(),
            "java".to_string(),
            "src".to_string(),
            "app".to_string(),
        ],
        excludes: vec![],
    };
    let scan = match scan_lite(root, &cfg) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("扫描失败: {}", e);
            return;
        }
    };
    // 对象 → 模块（java 对象 FQN → resolve_fqn → 组件 → 模块）
    let obj_module: Vec<Option<String>> = scan
        .objects
        .iter()
        .map(|o| {
            if o.lang == "java" {
                resolve_fqn(arch, &o.id).map(|c| c.module_id)
            } else {
                None
            }
        })
        .collect();
    // 邻接表（依赖图）
    let mut adj: HashMap<usize, Vec<usize>> = HashMap::new();
    for &(f, t, _) in &scan.deps {
        adj.entry(f).or_default().push(t);
    }

    let mut findings = 0;
    for rule in &arch.rules {
        if rule.scope != RuleScope::Global || rule.r#type != RuleType::Deny {
            continue;
        }
        let (Some(ma), Some(mb)) = (rule.from.as_deref(), rule.to.as_deref()) else {
            continue;
        };
        for (idx, m) in obj_module.iter().enumerate() {
            if m.as_deref() != Some(ma) {
                continue;
            }
            if let Some(path) = bfs_to_module(&adj, &obj_module, idx, mb) {
                if path.len() >= 3 {
                    // 间接借道链：A → X → C
                    let names: Vec<String> = path
                        .iter()
                        .map(|&i| {
                            format!(
                                "{}（{}）",
                                scan.objects[i].id,
                                obj_module[i].as_deref().unwrap_or("-")
                            )
                        })
                        .collect();
                    println!("借道违规（{}）: {} → {} : {}", rule.id, ma, mb, names.join(" → "));
                    findings += 1;
                    break; // 该对象报一条链即可
                }
            }
        }
    }
    println!(
        "\n借道检测完成：{} 条借道链（直接边由单文件检查拦，此处为间接依赖绕过）",
        findings
    );
}

/// BFS 找从 start 到任意 target_module 对象的最短路径（返回节点序列；无则 None）
fn bfs_to_module(
    adj: &HashMap<usize, Vec<usize>>,
    obj_module: &[Option<String>],
    start: usize,
    target_module: &str,
) -> Option<Vec<usize>> {
    let n = obj_module.len();
    let mut visited = vec![false; n];
    let mut parent: Vec<Option<usize>> = vec![None; n];
    let mut queue = VecDeque::new();
    visited[start] = true;
    queue.push_back(start);
    while let Some(u) = queue.pop_front() {
        for &v in adj.get(&u).unwrap_or(&Vec::new()) {
            if v < n && !visited[v] {
                visited[v] = true;
                parent[v] = Some(u);
                if obj_module[v].as_deref() == Some(target_module) {
                    let mut path = vec![v];
                    let mut cur = v;
                    while let Some(p) = parent[cur] {
                        path.push(p);
                        cur = p;
                    }
                    path.reverse();
                    return Some(path);
                }
                queue.push_back(v);
            }
        }
    }
    None
}
