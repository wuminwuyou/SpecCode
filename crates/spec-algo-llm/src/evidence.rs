//! 证据提取 — 确定性事实层（复用 spec-scan 扫描结果，零 LLM）
//!
//! 从扫描对象（Java 类全名 / 其他语言相对路径）+ 依赖中提取「未分组证据」：
//! 包结构（包路径树 + 命名角色分布）+ 依赖方向（跨顶层包）。
//! 这是 §9 阶段 1 的产出，输入给 LLM 判断实际架构（阶段 2）。
//!
//! 对齐 `scripts/llm_intent_yaml.py` 的 `scan_project`/`build_prompt` 输入格式。

use std::collections::BTreeMap;

use spec_scan::scan::ScanResult;

/// 命名角色（类名后缀 → 语义角色，对齐 spec-algo::naming::role_of 的事实层）
pub fn role_of(name: &str) -> &'static str {
    let l = name.to_lowercase();
    if l.contains("controller") {
        "Controller"
    } else if l.contains("repository") || l.contains("dao") || l.contains("mapper") {
        "Repository"
    } else if l.contains("service") {
        "Service"
    } else if l.contains("dto") || l.contains("vo") || l.contains("request") || l.contains("response") || l.contains("form") {
        "DTO"
    } else if l.contains("entity") || l.contains("model") || l.contains("domain") {
        "Entity"
    } else if l.contains("config") || l.contains("properties") {
        "Config"
    } else if l.contains("exception") || l.contains("error") {
        "Exception"
    } else if l.contains("util") || l.contains("helper") || l.contains("constant") {
        "Util"
    } else if l.ends_with("mod.rs") || l == "lib.rs" || l == "main.rs" {
        "Module"
    } else if l.contains("engine") || l.contains("rule_engine") || l.contains("baseline") {
        "Engine"
    } else if l.contains("skeleton") || l.contains("assemble") || l.contains("recover") {
        "Algo"
    } else if l.contains("layout") {
        "Layout"
    } else if l.contains("retrieval") || l.contains("codecheck") {
        "Check"
    } else if l.contains("canvas") || l.contains("editor") || l.contains("node") {
        "UI"
    } else if l.ends_with(".tsx") || l.ends_with(".ts") {
        "Component"
    } else {
        "Other"
    }
}

/// 对象的包路径段（Java=类全名去末段类名；其他语言=相对路径去末段文件名）
fn pkg_segments(id: &str, lang: &str) -> Vec<String> {
    if lang == "java" {
        let mut segs: Vec<String> = id.split('.').map(String::from).collect();
        segs.pop(); // 类名
        segs
    } else {
        let mut segs: Vec<String> = id.split('/').filter(|s| !s.is_empty()).map(String::from).collect();
        // 剥 workspace 容器目录段（crates/ apps/ —— Rust workspace 常见约定），
        // 让 top 段 = crate 名 / 应用名（模块粒度），而非容器目录
        if segs.first().map(|s| s == "crates" || s == "apps").unwrap_or(false) {
            segs.remove(0);
        }
        segs.pop(); // 文件名
        segs
    }
}

/// 类/文件短名（Java=末段类名；其他语言=末段文件名）
fn short_name(id: &str, lang: &str) -> String {
    if lang == "java" {
        id.rsplit('.').next().unwrap_or(id).to_string()
    } else {
        id.rsplit('/').next().unwrap_or(id).to_string()
    }
}

/// 未分组证据
pub struct Evidence {
    /// 项目名
    pub project: String,
    /// 公共包前缀段（Java：org.springframework.samples.petclinic → [org, springframework, ...]）
    pub prefix_segs: Vec<String>,
    /// 顶层包 → 子包 → 命名角色计数
    /// key: top（顶层段）→ sub（第二段或 "(direct)"）→ role → count
    pub tree: BTreeMap<String, BTreeMap<String, BTreeMap<String, usize>>>,
    /// 跨顶层包依赖方向（top_from → top_to → count）
    pub top_deps: BTreeMap<(String, String), usize>,
    /// 每个对象的包段（用于组装阶段还原归属）
    pub object_pkgs: Vec<(String, Vec<String>)>, // (object_id, pkg_segs)
    /// 类名 → 角色（组装阶段用）
    pub object_roles: Vec<(String, String)>,
}

/// 从 spec-scan 扫描结果提取未分组证据
pub fn extract(project: &str, scan: &ScanResult) -> Evidence {
    let objects = &scan.objects;
    let deps = &scan.deps;

    // 包路径段 + 短名 + 角色
    let mut pkgs: Vec<Vec<String>> = Vec::new();
    let mut roles: Vec<&str> = Vec::new();
    let mut obj_pkgs: Vec<(String, Vec<String>)> = Vec::new();
    let mut obj_roles: Vec<(String, String)> = Vec::new();
    for o in objects {
        let segs = pkg_segments(&o.id, &o.lang);
        let sn = short_name(&o.id, &o.lang);
        let role = role_of(&sn);
        pkgs.push(segs.clone());
        roles.push(role);
        obj_pkgs.push((o.id.clone(), segs.clone()));
        obj_roles.push((o.id.clone(), role.to_string()));
    }

    // 公共前缀（语言感知：跨所有对象取共同前缀；空则用空列表）
    let prefix_segs = if pkgs.is_empty() {
        Vec::new()
    } else {
        let min_len = pkgs.iter().map(|p| p.len()).min().unwrap_or(0);
        let mut pref = Vec::new();
        'outer: for i in 0..min_len {
            let first = &pkgs[0][i];
            for p in &pkgs[1..] {
                if &p[i] != first {
                    break 'outer;
                }
            }
            pref.push(first.clone());
        }
        pref
    };

    // 包树：top = 公共前缀后的第 1 段，sub = 第 2 段
    let mut tree: BTreeMap<String, BTreeMap<String, BTreeMap<String, usize>>> = BTreeMap::new();
    for (i, _o) in objects.iter().enumerate() {
        let rel: Vec<String> = pkgs[i][prefix_segs.len().min(pkgs[i].len())..].to_vec();
        let top = rel.first().cloned().unwrap_or_else(|| "(root)".to_string());
        let sub = rel.get(1).cloned().unwrap_or_else(|| "(direct)".to_string());
        let role = roles[i];
        *tree.entry(top).or_default().entry(sub).or_default().entry(role.to_string()).or_insert(0) += 1;
    }

    // 依赖方向：对象 → 顶层包；跨顶层包聚合
    let mut obj_top: Vec<String> = Vec::new();
    for (i, _o) in objects.iter().enumerate() {
        let rel: Vec<String> = pkgs[i][prefix_segs.len().min(pkgs[i].len())..].to_vec();
        let top = rel.first().cloned().unwrap_or_else(|| "(root)".to_string());
        obj_top.push(top);
    }
    let mut top_deps: BTreeMap<(String, String), usize> = BTreeMap::new();
    for &(f, t, w) in deps {
        let ft = &obj_top[f];
        let tt = &obj_top[t];
        if ft != tt {
            *top_deps.entry((ft.clone(), tt.clone())).or_insert(0) += w as usize;
        }
    }

    Evidence {
        project: project.to_string(),
        prefix_segs,
        tree,
        top_deps,
        object_pkgs: obj_pkgs,
        object_roles: obj_roles,
    }
}
