//! spec-eval CLI
//!
//! 用法：
//!   spec-eval ds <project>            # 解析 DS 基准 + 统计（不跑 Bunch）
//!   spec-eval skeleton <project>      # S2 骨架构建 + L2 关卡评估
//!   spec-eval bunch <project> [alg] [runs]   # DS + MDG + Bunch + 指标
//!   spec-eval all [alg] [runs]        # 全部 5 项目跑 Bunch 指标

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{bail, Result};
use spec_algo::assemble::assemble_ir;
use spec_algo::module::discover_components;
use spec_algo::skeleton::{SkeletonInput, SkelObject};
use spec_domain::ir::RuleScope;
use spec_eval::bunch;
use spec_eval::config;
use spec_eval::ds;
use spec_eval::metrics::{self, Partition};
use spec_eval::scan;

/// 定位 ArchitectPilot 根（crate 位于 ArchitectPilot/SpecCode/crates/spec-eval）
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .unwrap()
        .to_path_buf()
}

fn pct(x: f64) -> String {
    format!("{:.1}%", x * 100.0)
}

fn report_ds(proj: &config::ProjectConfig, root: &Path) -> Result<ds::DsResult> {
    let proj_root = root.join(config::TEST_DIR).join(proj.dir);
    let cfg = scan::ScanConfig {
        roots: proj.roots.iter().map(|s| s.to_string()).collect(),
        excludes: proj.excludes.iter().map(|s| s.to_string()).collect(),
    };
    let scan_result = scan::scan_project(&proj_root, &cfg)?;
    let ds_path = proj_root
        .join(".SpecCode/.architecture/architecture-ds.yaml");
    let ds_result = ds::parse_ds(ds_path.to_str().unwrap(), &scan_result)?;

    println!("== {}（{}）==", proj.name, proj.note);
    println!("[扫描] 对象数 = {}（{} 类全名 / {} 文件路径）",
        scan_result.objects.len(),
        scan_result.objects.iter().filter(|o| o.lang == "java").count(),
        scan_result.objects.iter().filter(|o| o.lang != "java").count(),
    );
    println!("[DS]   模块数 = {}，组件数 = {}", ds_result.module_count, ds_result.component_count);
    println!("[DS]   覆盖对象 = {} / {}（覆盖率 {:.1}%），未解析条目 = {}",
        ds_result.objects.len(),
        scan_result.objects.len(),
        ds_result.coverage() * 100.0,
        ds_result.unresolved.len(),
    );
    if !ds_result.unresolved.is_empty() {
        println!("[DS]   未解析条目（前 10）:");
        for (e, c) in ds_result.unresolved.iter().take(10) {
            println!("         {}（组件 {}）", e, c);
        }
    }
    println!("[MDG]  依赖边 = {}，依赖网节点 = {}（孤立对象不参与聚类）",
        scan_result.deps.len(),
        scan_result
            .index
            .values()
            .filter(|&&i| scan_result.deps.iter().any(|(f, t, _)| *f == i || *t == i))
            .count(),
    );
    Ok(ds_result)
}

fn bunch_metrics(proj: &config::ProjectConfig, root: &Path, alg: &str, runs: usize) -> Result<()> {
    let proj_root = root.join(config::TEST_DIR).join(proj.dir);
    let cfg = scan::ScanConfig {
        roots: proj.roots.iter().map(|s| s.to_string()).collect(),
        excludes: proj.excludes.iter().map(|s| s.to_string()).collect(),
    };
    let scan_result = scan::scan_project(&proj_root, &cfg)?;
    let ds_path = proj_root
        .join(".SpecCode/.architecture/architecture-ds.yaml");
    let ds_result = ds::parse_ds(ds_path.to_str().unwrap(), &scan_result)?;

    // MDG
    let mdg_path = proj_root.join(".SpecCode/.architecture/.eval-mdg.txt");
    let deps = scan_result.dep_pairs();
    bunch::write_mdg(mdg_path.to_str().unwrap(), &deps)?;

    // Bunch（爬山非确定性：多次运行取最优 MQ，保证基线可复现）
    let out_dir = root.join(config::BUNCH_OUT).to_str().unwrap().to_string();
    let driver_dir = root.join(config::BUNCH_DRIVER).to_str().unwrap().to_string();
    let mut best: Option<bunch::BunchRun> = None;
    for _ in 0..runs {
        let run = bunch::run_bunch(mdg_path.to_str().unwrap(), alg, 1, &out_dir, &driver_dir)?;
        if best.as_ref().map_or(true, |b: &bunch::BunchRun| run.mq > b.mq) {
            best = Some(run);
        }
    }
    let run = best.unwrap();

    // 指标（DS 覆盖口径）
    let rc: Partition = run.partition.clone();
    let l3_p = compute_covered(&ds_result.comp_partition, &rc);
    let l2_p = compute_covered(&ds_result.mod_partition, &rc);

    let (p, r) = metrics::precision_recall_covered(&ds_result.comp_partition, &rc);
    let (pm, rm) = metrics::precision_recall_covered(&ds_result.mod_partition, &rc);
    let acc_l2 = metrics::cluster_accuracy(&ds_result.mod_partition, &rc);

    println!("== {}（{}）== Bunch {} ×{}（取最优 MQ）", proj.name, proj.note, alg, runs);
    println!("[MDG]  边 = {}，依赖网节点 = {} / 扫描对象 {}（覆盖 {:.1}%）",
        deps.len(),
        run.partition.len(),
        scan_result.objects.len(),
        run.partition.len() as f64 / scan_result.objects.len() as f64 * 100.0,
    );
    println!("[Bunch] MQ = {:.5}，簇数 = {}，耗时 = {}ms", run.mq, run.cluster_count, run.ms);
    println!("[L3 组件]（DS 覆盖口径 {} 对象）MoJoFM = {:.1}%，Precision = {}，Recall = {}，F1 = {}",
        l3_p.len(),
        metrics::compute_mojofm_covered(&ds_result.comp_partition, &rc),
        pct(p),
        pct(r),
        pct(metrics::f1(p, r)),
    );
    println!("[L2 模块]（DS 覆盖口径 {} 对象）MoJoFM = {:.1}%，类归属准确率 = {}",
        l2_p.len(),
        metrics::compute_mojofm_covered(&ds_result.mod_partition, &rc),
        pct(acc_l2),
    );
    println!("[L2 模块] P/R/F1 = {} / {} / {}；簇数一致性 = Bunch {} vs DS {}（{}）",
        pct(pm),
        pct(rm),
        pct(metrics::f1(pm, rm)),
        run.cluster_count,
        ds_result.module_count,
        if run.cluster_count == ds_result.module_count { "一致" } else { "不一致" },
    );
    Ok(())
}

/// S2 骨架构建 + L2/L3 关卡评估
/// mode 0（默认）= 保守配置（机制 A 仅，v2.0 基线，适配功能域/模块化）
/// mode 1 = 机制 B + 层聚合（技术层视点，适配分层架构 PetClinic/JHipster）
/// ⚠️ mode 2（自动视点）已随视点判定逻辑回退删除。
fn skeleton_metrics(proj: &config::ProjectConfig, root: &Path, mode: usize) -> Result<()> {
    let proj_root = root.join(config::TEST_DIR).join(proj.dir);
    let cfg = scan::ScanConfig {
        roots: proj.roots.iter().map(|s| s.to_string()).collect(),
        excludes: proj.excludes.iter().map(|s| s.to_string()).collect(),
    };
    let scan_result = scan::scan_project(&proj_root, &cfg)?;
    let ds_path = proj_root.join(".SpecCode/.architecture/architecture-ds.yaml");
    let ds_result = ds::parse_ds(ds_path.to_str().unwrap(), &scan_result)?;

    // 扫描结果 → 骨架输入（对象 id = 类全名/文件路径，与 DS 分区同 key）
    let input = SkeletonInput {
        objects: scan_result
            .objects
            .iter()
            .map(|o| SkelObject {
                id: o.id.clone(),
                path: o.rel_path.clone(),
                lang: o.lang.to_string(),
            })
            .collect(),
        deps: scan_result.deps.clone(),
    };
    let (enable_hub, enable_agg) = match mode {
        1 => (true, true), // 机制 B + 层聚合（技术层视点）
        _ => (false, false), // 保守：机制 A 仅（v2.0 基线）
    };
    let skeleton = spec_algo::skeleton::build_skeleton(&input, enable_hub, enable_agg);

    // 对象 → 骨架模块簇号分区
    let mut skel_part: Partition = HashMap::new();
    let mut cid_of: HashMap<String, usize> = HashMap::new();
    for (obj, mid) in &skeleton.module_of {
        let next = cid_of.len();
        let cid = *cid_of.entry(mid.clone()).or_insert(next);
        skel_part.insert(obj.clone(), cid);
    }

    let mojo = metrics::compute_mojofm_covered(&ds_result.mod_partition, &skel_part);
    let acc = metrics::cluster_accuracy(&ds_result.mod_partition, &skel_part);
    let (p, r) = metrics::precision_recall_covered(&ds_result.mod_partition, &skel_part);

    println!("== {}（{}）== 骨架 L2（机制 A + 分层；机制 B 关）", proj.name, proj.note);
    println!("[扫描] 对象 = {}，依赖边 = {}，DS 覆盖 = {} / {}（{:.1}%）",
        scan_result.objects.len(),
        scan_result.deps.len(),
        ds_result.objects.len(),
        scan_result.objects.len(),
        ds_result.coverage() * 100.0,
    );
    println!("[骨架] 模块数 = {}（DS = {}）{}",
        skeleton.modules.len(),
        ds_result.module_count,
        if skeleton.modules.len() == ds_result.module_count { "一致" } else { "不一致" },
    );
    println!("[L2]（覆盖口径 {} 对象）MoJoFM = {:.1}%，类归属准确率 = {:.1}%，P/R/F1 = {:.1}%/{:.1}%/{:.1}%",
        skel_part.len(),
        mojo,
        acc * 100.0,
        p * 100.0,
        r * 100.0,
        metrics::f1(p, r) * 100.0,
    );
    // S3：模块内组件发现 + L3 关卡
    let components = spec_algo::module::discover_components(&input, &skeleton.module_of);
    let mut comp_part: Partition = HashMap::new();
    let mut cid_of: HashMap<String, usize> = HashMap::new();
    for c in &components {
        let next = cid_of.len();
        let cid = *cid_of.entry(c.id.clone()).or_insert(next);
        for p in &c.packages {
            comp_part.insert(p.clone(), cid);
        }
    }
    let mojo3 = metrics::compute_mojofm_covered(&ds_result.comp_partition, &comp_part);
    let (p3, r3) = metrics::precision_recall_covered(&ds_result.comp_partition, &comp_part);
    println!("[L3 组件]（{} 组件，DS {} 组件）MoJoFM = {:.1}%，P/R/F1 = {:.1}%/{:.1}%/{:.1}%",
        components.len(),
        ds_result.component_count,
        mojo3,
        p3 * 100.0,
        r3 * 100.0,
        metrics::f1(p3, r3) * 100.0,
    );

    // 模块明细（前 12 个模块，每个列出成员对象 id 前 5 个）
    for m in &skeleton.modules {
        let members: Vec<&String> = skeleton
            .module_of
            .iter()
            .filter(|(_, v)| *v == &m.id)
            .map(|(k, _)| k)
            .collect();
        println!("   [{}] {}（{} 成员: {}…）",
            m.id,
            m.name,
            members.len(),
            members.iter().take(5).map(|s| s.as_str()).collect::<Vec<_>>().join(", "),
        );
    }
    Ok(())
}

/// 实验：L2 确认闭环模拟——用 DS 模块分区作为「架构师确认后的 L2」（module_of），
/// 在确认的 L2 边界内做 L3 组件发现，对比自动化 L3，量化「L2 准确 → L3 提升」。
fn l3_on_ds(proj: &config::ProjectConfig, root: &Path) -> Result<()> {
    let proj_root = root.join(config::TEST_DIR).join(proj.dir);
    let cfg = scan::ScanConfig {
        roots: proj.roots.iter().map(|s| s.to_string()).collect(),
        excludes: proj.excludes.iter().map(|s| s.to_string()).collect(),
    };
    let scan_result = scan::scan_project(&proj_root, &cfg)?;
    let ds_path = proj_root.join(".SpecCode/.architecture/architecture-ds.yaml");
    let ds_result = ds::parse_ds(ds_path.to_str().unwrap(), &scan_result)?;

    let input = SkeletonInput {
        objects: scan_result
            .objects
            .iter()
            .map(|o| SkelObject { id: o.id.clone(), path: o.rel_path.clone(), lang: o.lang.to_string() })
            .collect(),
        deps: scan_result.deps.clone(),
    };
    // module_of = DS 模块分区（模拟架构师确认的 L2）
    let mut module_of: HashMap<String, String> = HashMap::new();
    for (obj, &cid) in &ds_result.mod_partition {
        module_of.insert(obj.clone(), format!("DS-m{}", cid));
    }
    let components = discover_components(&input, &module_of);
    let mut comp_part: Partition = HashMap::new();
    let mut cid_of: HashMap<String, usize> = HashMap::new();
    for c in &components {
        let next = cid_of.len();
        let cid = *cid_of.entry(c.id.clone()).or_insert(next);
        for p in &c.packages {
            comp_part.insert(p.clone(), cid);
        }
    }
    let mojo3 = metrics::compute_mojofm_covered(&ds_result.comp_partition, &comp_part);
    let (p3, r3) = metrics::precision_recall_covered(&ds_result.comp_partition, &comp_part);
    println!("== {} 确认 L2 模拟（DS 模块内做 L3）==", proj.name);
    println!("[L3] 组件数 {}（DS {}）| MoJoFM = {:.1}% | P/R/F1 = {:.1}%/{:.1}%/{:.1}%",
        components.len(),
        ds_result.component_count,
        mojo3,
        p3 * 100.0,
        r3 * 100.0,
        metrics::f1(p3, r3) * 100.0,
    );
    Ok(())
}

/// 对象命名角色（Spring 场景；供 LLM 工件 role_profile）
fn role_of(id: &str) -> &'static str {
    let l = id.to_lowercase();
    if l.contains("controller") {
        "controller"
    } else if l.contains("repository") || l.contains("mapper") || l.contains("dao") {
        "repository"
    } else if l.contains("service") {
        "service"
    } else if l.contains("entity") || l.contains("model") || l.contains("domain") {
        "entity"
    } else if l.contains("config") || l.contains("properties") {
        "config"
    } else {
        "other"
    }
}

/// 导出 LLM 输入工件（模块级摘要 JSON）——供 scripts/llm_viewpoint.py 调用
fn llm_input(proj: &config::ProjectConfig, root: &Path) -> Result<()> {
    let proj_root = root.join(config::TEST_DIR).join(proj.dir);
    let cfg = scan::ScanConfig {
        roots: proj.roots.iter().map(|s| s.to_string()).collect(),
        excludes: proj.excludes.iter().map(|s| s.to_string()).collect(),
    };
    let scan_result = scan::scan_project(&proj_root, &cfg)?;
    let input = SkeletonInput {
        objects: scan_result
            .objects
            .iter()
            .map(|o| SkelObject { id: o.id.clone(), path: o.rel_path.clone(), lang: o.lang.to_string() })
            .collect(),
        deps: scan_result.deps.clone(),
    };
    let skeleton = spec_algo::skeleton::build_skeleton(&input, false, false);
    let n = input.objects.len();

    // 对象入/出度
    let mut outdeg = vec![0u32; n];
    let mut indeg = vec![0u32; n];
    for &(f, t, _) in &input.deps {
        if f < n && t < n {
            outdeg[f] += 1;
            indeg[t] += 1;
        }
    }
    // 模块 → 成员
    let mut mod_members: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, obj) in input.objects.iter().enumerate() {
        if let Some(m) = skeleton.module_of.get(&obj.id) {
            mod_members.entry(m.clone()).or_default().push(i);
        }
    }
    // 模块依赖 + level + 视点
    let mut mod_deps: HashMap<(String, String), u32> = HashMap::new();
    for &(f, t, w) in &input.deps {
        if let (Some(fm), Some(tm)) = (
            skeleton.module_of.get(&input.objects[f].id),
            skeleton.module_of.get(&input.objects[t].id),
        ) {
            if fm != tm {
                *mod_deps.entry((fm.clone(), tm.clone())).or_insert(0) += w;
            }
        }
    }
    let module_names: HashMap<String, String> =
        skeleton.modules.iter().map(|m| (m.id.clone(), m.name.clone())).collect();

    // 模块角色分布 + 主导角色
    let mut mod_roles: HashMap<String, HashMap<String, u32>> = HashMap::new();
    for (m, members) in &mod_members {
        let mut rc: HashMap<String, u32> = HashMap::new();
        for &i in members {
            *rc.entry(role_of(&input.objects[i].id).to_string()).or_insert(0) += 1;
        }
        mod_roles.insert(m.clone(), rc);
    }
    let mut mod_dominant: HashMap<String, String> = HashMap::new();
    for (m, rc) in &mod_roles {
        let dom = rc
            .iter()
            .max_by_key(|(_, c)| **c)
            .map(|(r, _)| r.clone())
            .unwrap_or("other".to_string());
        mod_dominant.insert(m.clone(), dom);
    }

    let mut modules_json = Vec::new();
    for (m, members) in &mod_members {
        let rc = mod_roles.get(m).unwrap();
        let (mut hub, mut auth, mut other) = (0u32, 0u32, 0u32);
        let mut reps = Vec::new();
        for &i in members {
            if outdeg[i] > indeg[i] {
                hub += 1;
            } else if indeg[i] > outdeg[i] {
                auth += 1;
            } else {
                other += 1;
            }
            if reps.len() < 5 {
                reps.push(input.objects[i].id.clone());
            }
        }
        let mut ca = 0u32;
        let mut ce = 0u32;
        for ((fm, tm), w) in &mod_deps {
            if fm == m {
                ce += w;
            }
            if tm == m {
                ca += w;
            }
        }
        let instability = if ca + ce == 0 { 0.0 } else { ce as f64 / (ca + ce) as f64 };
        let abstractness = 0.2f64; // 简化（未识别抽象类）
        let d = (abstractness + instability - 1.0).abs();
        let depends_on: Vec<String> = mod_deps
            .iter()
            .filter(|((fm, _), _)| fm == m)
            .map(|((_, tm), _)| tm.clone())
            .collect();
        modules_json.push(serde_json::json!({
            "id": m,
            "name": module_names.get(m).unwrap_or(m),
            "class_count": members.len(),
            "role_profile": rc,
            "dominant_role": mod_dominant.get(m),
            "topology_role": {"hub": hub, "auth": auth, "other": other},
            "representative_classes": reps,
            "depends_on": depends_on,
            "decay_metrics": {"ca": ca, "ce": ce, "I": format!("{:.2}", instability), "D": format!("{:.2}", d)},
        }));
    }
    modules_json.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));

    // 低置信度对象：多元角色模块中「非主导角色」的对象（角色与模块语义冲突）
    let mut uncertain = Vec::new();
    for (m, members) in &mod_members {
        let rc = mod_roles.get(m).unwrap();
        if rc.len() < 2 {
            continue; // 单角色模块，归属可信
        }
        let dom = mod_dominant.get(m).unwrap().clone();
        for &i in members {
            let r = role_of(&input.objects[i].id).to_string();
            if r != "other" && r != dom {
                uncertain.push(serde_json::json!({
                    "id": input.objects[i].id,
                    "role": r,
                    "indeg": indeg[i],
                    "outdeg": outdeg[i],
                    "current_module": m,
                    "current_module_name": module_names.get(m).unwrap_or(m),
                    "current_module_roles": rc,
                    "reason": format!("角色 {} 非模块主导 {}", r, dom),
                }));
            }
        }
    }

    let out = serde_json::json!({
        "project": proj.name,
        "language_counts": {
            "java": scan_result.objects.iter().filter(|o| o.lang == "java").count(),
            "other": scan_result.objects.iter().filter(|o| o.lang != "java").count(),
        },
        "total_classes": n,
        "modules": modules_json,
        "uncertain_objects": uncertain,
    });
    let out_path = root.join("scripts/out").join(format!("{}_llm_input.json", proj.name));
    std::fs::create_dir_all(out_path.parent().unwrap())?;
    std::fs::write(&out_path, serde_json::to_string_pretty(&out)?)?;
    println!("== {} LLM 输入工件 → {}", proj.name, out_path.display());
    println!("[工件] 模块 {} 个 | token 预估 ≈ {}（模块数 × ~90）", modules_json.len(), modules_json.len() * 90);
    Ok(())
}

/// 导出纯算法恢复的架构规约（architecture.yaml，规范格式 modules/components/relations/rules）
/// mode 0=保守（机制 A 仅）/ 2=自动视点（改进成果）
fn export_arch(proj: &config::ProjectConfig, root: &Path, mode: usize) -> Result<()> {
    let proj_root = root.join(config::TEST_DIR).join(proj.dir);
    let cfg = scan::ScanConfig {
        roots: proj.roots.iter().map(|s| s.to_string()).collect(),
        excludes: proj.excludes.iter().map(|s| s.to_string()).collect(),
    };
    let scan_result = scan::scan_project(&proj_root, &cfg)?;
    let input = SkeletonInput {
        objects: scan_result
            .objects
            .iter()
            .map(|o| SkelObject { id: o.id.clone(), path: o.rel_path.clone(), lang: o.lang.to_string() })
            .collect(),
        deps: scan_result.deps.clone(),
    };
    let (enable_hub, enable_agg) = match mode {
        1 => (true, true), // 层聚合
        _ => (false, false), // 保守
    };
    let skeleton = spec_algo::skeleton::build_skeleton(&input, enable_hub, enable_agg);
    let components = discover_components(&input, &skeleton.module_of);
    let (relations, rules) = assemble_ir(&input, &skeleton.modules, &components);

    // 模块嵌套组件
    let mut mod_components: HashMap<String, Vec<serde_json::Value>> = HashMap::new();
    for c in &components {
        mod_components.entry(c.module_id.clone()).or_default().push(serde_json::json!({
            "id": c.id,
            "name": c.name,
            "description": "",
            "packages": c.packages,
        }));
    }
    let modules_out: Vec<serde_json::Value> = skeleton
        .modules
        .iter()
        .map(|m| {
            serde_json::json!({
                "id": m.id,
                "name": m.name,
                "level": m.level,
                "kind": m.kind,
                "description": "",
                "components": mod_components.get(&m.id).cloned().unwrap_or_default(),
            })
        })
        .collect();
    let relations_out: Vec<serde_json::Value> = relations
        .iter()
        .map(|r| {
            serde_json::json!({
                "id": r.id, "from": r.from, "to": r.to, "weight": r.weight, "type": "DEPENDS_ON",
            })
        })
        .collect();
    let rules_out: Vec<serde_json::Value> = rules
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
        "projectId": proj.name,
        "system": {
            "name": proj.note,
            "type": "单体",
            "description": format!("纯算法恢复（{}）", if mode == 2 { "自动视点" } else { "保守基线" }),
        },
        "modules": modules_out,
        "relations": relations_out,
        "rules": rules_out,
    });
    let yaml = serde_yaml::to_string(&arch)?;
    let out_path = proj_root.join(".SpecCode/.architecture/architecture-recovered.yaml");
    std::fs::create_dir_all(out_path.parent().unwrap())?;
    std::fs::write(&out_path, yaml)?;
    println!("== {} 架构规约（纯算法恢复）→ {}", proj.name, out_path.display());
    println!("[规约] modules = {}，components = {}，relations = {}，rules = {}",
        skeleton.modules.len(), components.len(), relations.len(), rules.len());
    Ok(())
}

/// 应用 LLM 归属调整：读 scripts/out/<proj>_llm_output.json 的 object_assignments，
/// 修改骨架 module_of，重新评估 L2（对比基线）
fn llm_apply(proj: &config::ProjectConfig, root: &Path) -> Result<()> {
    let proj_root = root.join(config::TEST_DIR).join(proj.dir);
    let cfg = scan::ScanConfig {
        roots: proj.roots.iter().map(|s| s.to_string()).collect(),
        excludes: proj.excludes.iter().map(|s| s.to_string()).collect(),
    };
    let scan_result = scan::scan_project(&proj_root, &cfg)?;
    let ds_path = proj_root.join(".SpecCode/.architecture/architecture-ds.yaml");
    let ds_result = ds::parse_ds(ds_path.to_str().unwrap(), &scan_result)?;
    let input = SkeletonInput {
        objects: scan_result
            .objects
            .iter()
            .map(|o| SkelObject { id: o.id.clone(), path: o.rel_path.clone(), lang: o.lang.to_string() })
            .collect(),
        deps: scan_result.deps.clone(),
    };
    let skeleton = spec_algo::skeleton::build_skeleton(&input, false, false);

    // 基线（mode 0）L2
    let base_part = skel_partition(&skeleton.module_of);
    let base_acc = metrics::cluster_accuracy(&ds_result.mod_partition, &base_part) * 100.0;
    let base_mojo = metrics::compute_mojofm_covered(&ds_result.mod_partition, &base_part);

    // 应用 LLM 归属调整
    let mut module_of = skeleton.module_of.clone();
    let llm_path = root.join("scripts/out").join(format!("{}_llm_output.json", proj.name));
    if !llm_path.exists() {
        bail!("找不到 {}（先跑 scripts/llm_viewpoint.py）", llm_path.display());
    }
    let llm: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&llm_path)?)?;
    if let Some(assignments) = llm["result"]["object_assignments"].as_array() {
        let mut moved = 0usize;
        for a in assignments {
            let obj = a["object"].as_str().unwrap_or("");
            if a["action"].as_str().unwrap_or("keep") == "move" {
                if let Some(to) = a["to_module"].as_str() {
                    if module_of.contains_key(obj) {
                        module_of.insert(obj.to_string(), to.to_string());
                        moved += 1;
                    }
                }
            }
        }
        println!("[LLM 应用] 移动对象 {} 个", moved);
    }

    let new_part = skel_partition(&module_of);
    let new_acc = metrics::cluster_accuracy(&ds_result.mod_partition, &new_part) * 100.0;
    let new_mojo = metrics::compute_mojofm_covered(&ds_result.mod_partition, &new_part);

    println!("== {} LLM 应用后 L2 ==", proj.name);
    println!("[基线 mode 0] acc = {:.1}% | MoJoFM = {:.1}%", base_acc, base_mojo);
    println!("[LLM 应用后]  acc = {:.1}% | MoJoFM = {:.1}% | Δacc = {:.1}pt", new_acc, new_mojo, new_acc - base_acc);
    Ok(())
}

/// module_of → 分区
fn skel_partition(module_of: &HashMap<String, String>) -> Partition {
    let mut part: Partition = HashMap::new();
    let mut cid_of: HashMap<String, usize> = HashMap::new();
    for (obj, mid) in module_of {
        let next = cid_of.len();
        let cid = *cid_of.entry(mid.clone()).or_insert(next);
        part.insert(obj.clone(), cid);
    }
    part
}

/// S4 完整管线（S0-S4 纯算法）+ 80% 双指标验收
fn pipeline_metrics(proj: &config::ProjectConfig, root: &Path) -> Result<()> {
    let proj_root = root.join(config::TEST_DIR).join(proj.dir);
    let cfg = scan::ScanConfig {
        roots: proj.roots.iter().map(|s| s.to_string()).collect(),
        excludes: proj.excludes.iter().map(|s| s.to_string()).collect(),
    };
    let scan_result = scan::scan_project(&proj_root, &cfg)?;
    let ds_path = proj_root.join(".SpecCode/.architecture/architecture-ds.yaml");
    let ds_result = ds::parse_ds(ds_path.to_str().unwrap(), &scan_result)?;

    let input = SkeletonInput {
        objects: scan_result
            .objects
            .iter()
            .map(|o| SkelObject { id: o.id.clone(), path: o.rel_path.clone(), lang: o.lang.to_string() })
            .collect(),
        deps: scan_result.deps.clone(),
    };
    // 骨架（候选评分 build_skeleton_best）+ 组件发现 + 组装
    let skeleton = spec_algo::skeleton::build_skeleton_best(&input);
    let components = discover_components(&input, &skeleton.module_of);
    let (relations, rules) = assemble_ir(&input, &skeleton.modules, &components);

    // L2 指标
    let mut skel_part: Partition = HashMap::new();
    let mut cid_of: HashMap<String, usize> = HashMap::new();
    for (obj, mid) in &skeleton.module_of {
        let next = cid_of.len();
        let cid = *cid_of.entry(mid.clone()).or_insert(next);
        skel_part.insert(obj.clone(), cid);
    }
    let acc_l2 = metrics::cluster_accuracy(&ds_result.mod_partition, &skel_part) * 100.0;
    let mojo_l2 = metrics::compute_mojofm_covered(&ds_result.mod_partition, &skel_part);

    // L3 指标
    let mut comp_part: Partition = HashMap::new();
    let mut ccid: HashMap<String, usize> = HashMap::new();
    for c in &components {
        let next = ccid.len();
        let cid = *ccid.entry(c.id.clone()).or_insert(next);
        for p in &c.packages {
            comp_part.insert(p.clone(), cid);
        }
    }
    let mojo_l3 = metrics::compute_mojofm_covered(&ds_result.comp_partition, &comp_part);
    let (p3, r3) = metrics::precision_recall_covered(&ds_result.comp_partition, &comp_part);

    println!("== {}（{}）== 完整管线 S0-S4（纯算法，mode 0）", proj.name, proj.note);
    println!("[L2] 模块数 {}（DS {}）| 类归属准确率 = {:.1}% | MoJoFM = {:.1}%",
        skeleton.modules.len(),
        ds_result.module_count,
        acc_l2,
        mojo_l2,
    );
    println!("[L3] 组件数 {}（DS {}）| MoJoFM = {:.1}% | F1 = {:.1}%",
        components.len(),
        ds_result.component_count,
        mojo_l3,
        metrics::f1(p3, r3) * 100.0,
    );
    println!("[组装] relations = {}，rules = {}（GLOBAL DENY = {}，LOCAL ALLOW = {}）",
        relations.len(),
        rules.len(),
        rules.iter().filter(|r| r.scope == RuleScope::Global).count(),
        rules.iter().filter(|r| r.scope == RuleScope::Local).count(),
    );
    println!("=== 80% 双指标验收（L2 覆盖口径）===");
    let ok1 = acc_l2 >= 80.0;
    let ok2 = mojo_l2 >= 80.0;
    println!("  L2 类归属准确率 = {:.1}%  {}", acc_l2, if ok1 { "✅ 达标" } else { "❌ 未达标" });
    println!("  L2 MoJoFM = {:.1}%  {}", mojo_l2, if ok2 { "✅ 达标" } else { "❌ 未达标" });
    println!("  双达标 = {}（纯算法基线，预期未达标——80% 需高层信号，见 §L2 综合评估）",
        if ok1 && ok2 { "是" } else { "否" });
    Ok(())
}

fn compute_covered(gt: &Partition, rc: &Partition) -> Partition {
    gt.keys()
        .filter(|k| rc.contains_key(*k))
        .map(|k| (k.clone(), rc[k]))
        .collect()
}

fn usage() {
    println!("用法:");
    println!("  spec-eval ds <project>              # 解析 DS 基准 + 统计");
    println!("  spec-eval skeleton <project> [mode]  # S2 骨架 + L2/L3 关卡（mode 0=保守 / 1=层聚合）");
    println!("  spec-eval pipeline <project>        # 完整管线 S0-S4 + 80% 双指标验收");
    println!("  spec-eval bunch <project> [alg] [runs]   # DS + MDG + Bunch + 指标");
    println!("  spec-eval all [alg] [runs]          # 全部项目");
    println!("项目: {}", config::projects().iter().map(|p| p.name).collect::<Vec<_>>().join(", "));
    println!("alg: NAHC / SAHC / Exhaustive（默认 NAHC）");
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let cmd = args.get(1).map(|s| s.as_str()).unwrap_or("all");
    let root = root();

    match cmd {
        "ds" => {
            let name = args.get(2).map(|s| s.as_str()).unwrap_or("");
            let Some(proj) = config::find_project(name) else {
                bail!("未知项目: {}", name);
            };
            report_ds(&proj, &root)?;
        }
        "skeleton" => {
            let name = args.get(2).map(|s| s.as_str()).unwrap_or("");
            let Some(proj) = config::find_project(name) else {
                bail!("未知项目: {}", name);
            };
            let mode: usize = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(0);
            skeleton_metrics(&proj, &root, mode)?;
        }
        "pipeline" => {
            let name = args.get(2).map(|s| s.as_str()).unwrap_or("");
            let Some(proj) = config::find_project(name) else {
                bail!("未知项目: {}", name);
            };
            pipeline_metrics(&proj, &root)?;
        }
        "l3ds" => {
            let name = args.get(2).map(|s| s.as_str()).unwrap_or("");
            let Some(proj) = config::find_project(name) else {
                bail!("未知项目: {}", name);
            };
            l3_on_ds(&proj, &root)?;
        }
        "llm-input" => {
            let name = args.get(2).map(|s| s.as_str()).unwrap_or("");
            let Some(proj) = config::find_project(name) else {
                bail!("未知项目: {}", name);
            };
            llm_input(&proj, &root)?;
        }
        "llm-apply" => {
            let name = args.get(2).map(|s| s.as_str()).unwrap_or("");
            let Some(proj) = config::find_project(name) else {
                bail!("未知项目: {}", name);
            };
            llm_apply(&proj, &root)?;
        }
        "export-arch" => {
            let name = args.get(2).map(|s| s.as_str()).unwrap_or("");
            let Some(proj) = config::find_project(name) else {
                bail!("未知项目: {}", name);
            };
            let mode: usize = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(2);
            export_arch(&proj, &root, mode)?;
        }
        "bunch" => {
            let name = args.get(2).map(|s| s.as_str()).unwrap_or("");
            let Some(proj) = config::find_project(name) else {
                bail!("未知项目: {}", name);
            };
            let alg = args.get(3).map(|s| s.as_str()).unwrap_or("NAHC").to_string();
            let runs: usize = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(1);
            bunch_metrics(&proj, &root, &alg, runs)?;
        }
        "all" => {
            let alg = args.get(2).map(|s| s.as_str()).unwrap_or("NAHC").to_string();
            let runs: usize = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(1);
            for proj in config::projects() {
                println!();
                if let Err(e) = bunch_metrics(&proj, &root, &alg, runs) {
                    println!("[ERROR] {}: {}", proj.name, e);
                }
            }
        }
        _ => usage(),
    }
    Ok(())
}
