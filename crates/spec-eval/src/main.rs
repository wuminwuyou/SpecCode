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
    // 骨架（mode 0 保守）+ 组件发现 + 组装
    let skeleton = spec_algo::skeleton::build_skeleton(&input, false, false);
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
