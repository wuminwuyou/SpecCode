//! S2 骨架构建（L2 模块）— 流程 S0-S2 的核心算法
//!
//! 骨架 = 目录候选 + 机制 A 粒度选择 + 机制 B 拓扑源/汇拆分 + 拓扑分层。
//! 对应《SpecCode架构恢复算法开发.md》§6.4（机制 A/B）与规范 §4.1 第一轮。
//!
//! 设计原则（§6 顶部）：架构判据数据驱动 + 相对，不硬编码绝对阈值。

use std::collections::{HashMap, HashSet};

use spec_domain::ir::Module;

// ─── 输入 / 输出结构 ───────────────────────────────────────────

/// 骨架输入对象（来自 spec-scan / spec-eval 扫描）
#[derive(Debug, Clone)]
pub struct SkelObject {
    /// 对象 id：Java = 类全名（`com.foo.Bar`）；其他语言 = 相对项目根路径
    pub id: String,
    /// 相对项目根文件路径（`/` 分隔）
    pub path: String,
    /// 语言（java/ts/py/go/cs…）
    pub lang: String,
}

/// 骨架输入：对象集 + 对象间依赖（对象索引即 deps 的行列索引）
#[derive(Debug, Clone)]
pub struct SkeletonInput {
    pub objects: Vec<SkelObject>,
    /// (from_idx, to_idx, weight)
    pub deps: Vec<(usize, usize, u32)>,
}

/// 骨架输出：L2 模块 + 对象 → 模块映射
#[derive(Debug, Clone)]
pub struct SkeletonResult {
    pub modules: Vec<Module>,
    /// 对象 id → 模块 id
    pub module_of: HashMap<String, String>,
}

/// 目录候选模块的内部表示
type Partition = Vec<(String, Vec<usize>)>;

// ─── 目录信号：候选划分生成 ────────────────────────────────────

/// 对象的目录段：Java 取类全名的包段（`com.foo.Bar` → [com, foo]）；
/// 其他语言取相对路径的目录段（`src/web/app/core.ts` → [src, web, app]）。
fn dir_segments(obj: &SkelObject) -> Vec<String> {
    let mut segs: Vec<String> = if obj.lang == "java" {
        obj.id.split('.').filter(|s| !s.is_empty()).map(|s| s.to_string()).collect()
    } else {
        obj.id.split('/').filter(|s| !s.is_empty()).map(|s| s.to_string()).collect()
    };
    segs.pop(); // 去掉末段：Java=类名，其他=文件名
    segs
}

/// 每语言「目录段公共前缀」段数（语言感知：Java 剥包前缀 `org.springframework...`，
/// TS 剥路径前缀 `src/main/webapp/app`——不同语言前缀体系不同，必须分别剥）
fn lang_common_prefix(objects: &[SkelObject]) -> HashMap<String, usize> {
    let mut by_lang: HashMap<String, Vec<Vec<String>>> = HashMap::new();
    for o in objects {
        by_lang.entry(o.lang.clone()).or_default().push(dir_segments(o));
    }
    let mut out = HashMap::new();
    for (lang, segs_list) in by_lang {
        let min_len = segs_list.iter().map(|s| s.len()).min().unwrap_or(0);
        let mut n = 0usize;
        'outer: for i in 0..min_len {
            let first = &segs_list[0][i];
            for s in &segs_list[1..] {
                if &s[i] != first {
                    break 'outer;
                }
            }
            n += 1;
        }
        out.insert(lang, n);
    }
    out
}

/// 候选划分：对象 → (语言, 相对段)，模块名 = `语言/相对段前 depth 段`
/// （语言前缀 + 相对段，避免不同语言同名冲突）
fn candidate_partition(
    objects: &[SkelObject],
    lang_common: &HashMap<String, usize>,
    depth: usize,
) -> Partition {
    let mut map: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, obj) in objects.iter().enumerate() {
        let segs = dir_segments(obj);
        let common = lang_common.get(&obj.lang).copied().unwrap_or(0);
        let rel: Vec<String> = segs[common.min(segs.len())..].to_vec();
        let name = if rel.is_empty() {
            format!("{}<root>", obj.lang)
        } else if depth <= rel.len() {
            format!("{}/{}", obj.lang, rel[..depth].join("/"))
        } else {
            format!("{}/{}", obj.lang, rel.join("/"))
        };
        map.entry(name).or_default().push(i);
    }
    map.into_iter().collect()
}

// ─── 模块间依赖聚合 ─────────────────────────────────────────────

/// 聚合模块间依赖（仅跨模块边，weight 累加）
fn module_deps(
    input: &SkeletonInput,
    partition: &Partition,
) -> (HashMap<(String, String), u32>, HashSet<String>) {
    // 对象索引 → 模块名
    let mut obj_module: HashMap<usize, String> = HashMap::new();
    let mut module_set: HashSet<String> = HashSet::new();
    for (name, members) in partition {
        module_set.insert(name.clone());
        for &i in members {
            obj_module.insert(i, name.clone());
        }
    }
    let mut deps: HashMap<(String, String), u32> = HashMap::new();
    for &(f, t, w) in &input.deps {
        let fm = &obj_module[&f];
        let tm = &obj_module[&t];
        if fm != tm {
            *deps.entry((fm.clone(), tm.clone())).or_insert(0) += w;
        }
    }
    (deps, module_set)
}

// ─── 机制 A：目录粒度选择（依赖方向一致性回选）────────────────

/// Kahn 拓扑排序可处理节点比例（无环度，[0,1]；1 = 完全无环 DAG）
fn dag_acyclic_ratio(deps: &HashMap<(String, String), u32>) -> f64 {
    // 节点集
    let mut nodes: HashSet<String> = HashSet::new();
    for (f, t) in deps.keys() {
        nodes.insert(f.clone());
        nodes.insert(t.clone());
    }
    let node_list: Vec<String> = nodes.iter().cloned().collect();
    let n = node_list.len();
    if n == 0 {
        return 1.0;
    }
    // 邻接表 + 入度
    let mut adj: HashMap<&String, Vec<&String>> = HashMap::new();
    let mut indeg: HashMap<&String, usize> = HashMap::new();
    for node in &node_list {
        indeg.insert(node, 0);
    }
    for (f, t) in deps.keys() {
        adj.entry(f).or_default().push(t);
        *indeg.entry(t).or_insert(0) += 1;
    }
    // Kahn
    let mut queue: Vec<&String> = indeg.iter().filter(|(_, &d)| d == 0).map(|(n, _)| *n).collect();
    let mut processed = 0usize;
    while let Some(node) = queue.pop() {
        processed += 1;
        if let Some(tos) = adj.get(node) {
            for t in tos {
                let d = indeg.get_mut(t).unwrap();
                *d -= 1;
                if *d == 0 {
                    queue.push(t);
                }
            }
        }
    }
    processed as f64 / n as f64
}

/// 模块化质量评分（MQ 风格，TurboMQ 公式）：Σ CFᵢ / 模块数，
/// CFᵢ = intraᵢ / (intraᵢ + ½·exitᵢ)。
///
/// 为什么不用「DAG 无环度」：越细分越无环（环被切进模块内），DAG 判据天然过分割
/// （v1.1 实测 Unibridge 61/JHipster 52 vs DS 14/5）。MQ 判据奖励「模块内聚、模块间
/// 低耦合」，同时惩罚「过细分」（角色包内部无依赖 → CF 低）——与 Bunch 目标一致。
fn module_quality_score(input: &SkeletonInput, partition: &Partition) -> f64 {
    // 对象 → 模块
    let mut obj_module: HashMap<usize, &String> = HashMap::new();
    for (name, members) in partition {
        for &i in members {
            obj_module.insert(i, name);
        }
    }
    let mut intra: HashMap<&String, u32> = HashMap::new();
    let mut exit: HashMap<&String, u32> = HashMap::new();
    for &(f, t, w) in &input.deps {
        let fm = obj_module[&f];
        let tm = obj_module[&t];
        if fm == tm {
            *intra.entry(fm).or_insert(0) += w;
        } else {
            *exit.entry(fm).or_insert(0) += w;
            *exit.entry(tm).or_insert(0) += w;
        }
    }
    let n_mods = partition.len().max(1) as f64;
    let mut total = 0.0f64;
    for (name, _) in partition {
        let i = intra.get(name).copied().unwrap_or(0) as f64;
        let e = exit.get(name).copied().unwrap_or(0) as f64;
        let cf = i / (i + 0.5 * e).max(1e-9);
        total += cf;
    }
    total / n_mods
}

/// 机制 A：在候选深度「各自语言公共前缀之后 1..=4 层」中，选「模块化质量（MQ）最优」的粒度。
/// 单模块候选（无切分意义）跳过。
fn choose_depth(input: &SkeletonInput) -> usize {
    let lang_common = lang_common_prefix(&input.objects);
    let max_rel_depth = input
        .objects
        .iter()
        .map(|o| {
            let segs = dir_segments(o);
            let common = lang_common.get(&o.lang).copied().unwrap_or(0);
            segs.len().saturating_sub(common)
        })
        .max()
        .unwrap_or(0);
    let upper = max_rel_depth.min(4).max(1);
    let mut best_depth = 1usize;
    let mut best_score = -1.0f64;
    for depth in 1..=upper {
        let part = candidate_partition(&input.objects, &lang_common, depth);
        if part.len() < 2 {
            continue; // 单模块：无切分意义
        }
        let score = module_quality_score(input, &part);
        if score > best_score {
            best_score = score;
            best_depth = depth;
        }
    }
    best_depth
}

// ─── 机制 B：拓扑源/汇（HITS）同包拆分 ─────────────────────────

/// 下中位数（相对判据用，对极端值不敏感）
/// 注：取 `v[(n-1)/2]`（下中位）而非 `v[n/2]`——后者对「多高分分布」取到最大值，
/// 导致 `x > med` 永不成立（PetClinic 多个 Entity 分担 auth 时漏判）。
fn median(vals: &[f64]) -> f64 {
    let mut v = vals.to_vec();
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = v.len();
    if n == 0 {
        0.0
    } else {
        v[(n - 1) / 2]
    }
}

/// 层聚合 v2：跨包合并同角色 + 按语言分隔 + 基础设施 rest 聚合（v1.2 修复）。
/// - `<hub>` / `<auth>` 成员**按语言分组**（`<hub_java>`/`<auth_ts>`…）——避免 JHipster
///   TS 前端混进 Java 技术层（v1.2 诊断：跨语言错误聚合）；
/// - **rest 基础设施聚合**：未拆分模块中的「基础设施命名角色」对象（repository/config/
///   service/mapper/application 等）抽出聚合为 `<infra_<lang>>`——补上「第 3 层」，
///   否则技术层重构不完整（PetClinic 剩 7 模块而非 3）。
fn aggregate_layers(partition: Partition, input: &SkeletonInput) -> Partition {
    let mut hub: HashMap<String, Vec<usize>> = HashMap::new();
    let mut auth: HashMap<String, Vec<usize>> = HashMap::new();
    let mut infra: HashMap<String, Vec<usize>> = HashMap::new();
    let mut rest = Partition::new();
    for (name, members) in partition {
        if name.ends_with("<hub>") {
            for &i in &members {
                hub.entry(input.objects[i].lang.to_string()).or_default().push(i);
            }
        } else if name.ends_with("<auth>") {
            for &i in &members {
                auth.entry(input.objects[i].lang.to_string()).or_default().push(i);
            }
        } else {
            // 未拆分模块：抽出基础设施命名角色对象
            let mut keep = Vec::new();
            for &i in &members {
                if is_infra_object(&input.objects[i].id) {
                    infra.entry(input.objects[i].lang.to_string()).or_default().push(i);
                } else {
                    keep.push(i);
                }
            }
            if !keep.is_empty() {
                rest.push((name, keep));
            }
        }
    }
    let mut out = Partition::new();
    for (lang, members) in hub {
        out.push((format!("<hub_{}>", lang), members));
    }
    for (lang, members) in auth {
        out.push((format!("<auth_{}>", lang), members));
    }
    for (lang, members) in infra {
        out.push((format!("<infra_{}>", lang), members));
    }
    out.extend(rest);
    out
}

/// 基础设施命名角色（Spring 场景命名约定；普适方案：依赖层级识别底层对象，后续）
fn is_infra_object(id: &str) -> bool {
    let lower = id.to_lowercase();
    [
        "repository", "config", "service", "dao", "mapper", "util", "constant", "hints",
        "application", "generatedby", "exception",
    ]
    .iter()
    .any(|k| lower.contains(k))
}

/// HITS Hub/Authority 迭代（对象级，基于输入依赖）
fn hits_scores(input: &SkeletonInput, iters: usize) -> (Vec<f64>, Vec<f64>) {
    let n = input.objects.len();
    let mut hub = vec![1.0f64; n];
    let mut auth = vec![1.0f64; n];
    for _ in 0..iters {
        let mut na = vec![0.0f64; n];
        let mut nh = vec![0.0f64; n];
        for &(f, t, w) in &input.deps {
            let w = w as f64;
            na[t] += hub[f] * w;
            nh[f] += auth[t] * w;
        }
        let sa = na.iter().map(|x| x * x).sum::<f64>().sqrt().max(1e-9);
        let sh = nh.iter().map(|x| x * x).sum::<f64>().sqrt().max(1e-9);
        for i in 0..n {
            auth[i] = na[i] / sa;
            hub[i] = nh[i] / sh;
        }
    }
    (hub, auth)
}

/// 机制 B：对同一候选模块内的对象，若 Hub（源/驱动器）与 Authority（汇/数据）
/// 分化显著则拆成两个模块。保守拆分（v2.1 细化）：
///   1. **相对判据**：hub/auth 得分显著高于模块内均值（尺度不变，非绝对阈值）；
///   2. **直接边判据**：hubs 与 auths 之间存在**直接依赖边**（任一方向）才拆——
///      防止 A→B→C 同层链误拆（A 是 hub、C 是 auth，但 A→C 无直接边，
///      而跨层 Controller→Entity 有直接类型引用）。
fn split_hub_authority(
    partition: Partition,
    input: &SkeletonInput,
) -> Partition {
    let (hub, auth) = hits_scores(input, 10);
    let mut out = Partition::new();
    for (name, members) in partition {
        if members.len() < 4 {
            out.push((name, members));
            continue;
        }
        // 模块内 hub/auth 中位数（相对判据，尺度不变；z-score 对「多实体分担 auth」
        // 过严——PetClinic 多个 Entity 分散 auth 得分，无一显著高于均值+1σ）
        let hub_vals: Vec<f64> = members.iter().map(|&i| hub[i]).collect();
        let auth_vals: Vec<f64> = members.iter().map(|&i| auth[i]).collect();
        let hub_med = median(&hub_vals);
        let auth_med = median(&auth_vals);
        // 强 Hub：hub 高于模块中位数，且角色为驱动器（hub > auth）
        let hubs: Vec<usize> = members
            .iter()
            .copied()
            .filter(|&i| hub[i] > hub_med && hub[i] > auth[i])
            .collect();
        let auths: Vec<usize> = members
            .iter()
            .copied()
            .filter(|&i| auth[i] > auth_med && auth[i] > hub[i])
            .collect();
        if hubs.is_empty() || auths.is_empty() {
            out.push((name, members));
            continue;
        }
        // 直接边判据：hubs 与 auths 间存在直接依赖边（防 A→B→C 误拆）
        let has_direct = input.deps.iter().any(|&(f, t, _)| {
            (hubs.contains(&f) && auths.contains(&t)) || (hubs.contains(&t) && auths.contains(&f))
        });
        if !has_direct {
            out.push((name, members));
            continue;
        }
        // 拆分：hub 子模块 + auth 子模块 + 其余（留在原模块）
        let hub_name = format!("{}<hub>", name);
        let auth_name = format!("{}<auth>", name);
        let rest: Vec<usize> = members
            .iter()
            .copied()
            .filter(|i| !hubs.contains(i) && !auths.contains(i))
            .collect();
        out.push((hub_name, hubs));
        out.push((auth_name, auths));
        if !rest.is_empty() {
            out.push((name, rest));
        }
    }
    out
}

// ─── 拓扑分层 ───────────────────────────────────────────────────

/// 拓扑分层：Kahn 逐层剥除入度为 0 的模块；level 0 = 最顶层（源），
/// 越被依赖（入度大）level 越大（底层）。环节点给最高层。
fn assign_levels(deps: &HashMap<(String, String), u32>, modules: &[String]) -> HashMap<String, i32> {
    let mut level: HashMap<String, i32> = HashMap::new();
    // 入度
    let mut indeg: HashMap<&String, usize> = modules.iter().map(|m| (m, 0)).collect();
    let mut adj: HashMap<&String, Vec<&String>> = HashMap::new();
    for (f, t) in deps.keys() {
        adj.entry(f).or_default().push(t);
        *indeg.entry(t).or_insert(0) += 1;
    }
    let mut cur: Vec<&String> = indeg.iter().filter(|(_, &d)| d == 0).map(|(n, _)| *n).collect();
    let mut l = 0i32;
    while !cur.is_empty() {
        let mut next: Vec<&String> = Vec::new();
        for node in &cur {
            level.insert((*node).clone(), l);
            if let Some(tos) = adj.get(*node) {
                for t in tos {
                    let d = indeg.get_mut(t).unwrap();
                    *d -= 1;
                    if *d == 0 {
                        next.push(t);
                    }
                }
            }
        }
        cur = next;
        l += 1;
    }
    // 环内残留节点：最高层
    for m in modules {
        if !level.contains_key(m) {
            level.insert(m.clone(), l);
        }
    }
    level
}

// ─── 候选生成 + 全局一致性评分（方案 A：替代硬 if-else 选策略）────────

/// 角色分层候选：命名角色 → 层（表示/领域/基础设施）。
/// 作为候选之一，由全局评分决定是否采纳（非硬路径）。
fn build_role_layered(input: &SkeletonInput) -> SkeletonResult {
    let n = input.objects.len();
    let mut layers: [Vec<usize>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    for i in 0..n {
        let role = crate::naming::role_of(&input.objects[i].id);
        let idx = match role {
            "Controller" => 0, // 表示层
            "Entity" | "DTO" | "Component" => 1, // 领域层
            _ => 2, // 基础设施层（Repository/Service/Config/Util/Exception）
        };
        layers[idx].push(i);
    }
    let names = ["表示层", "领域层", "基础设施层"];
    let mut modules = Vec::new();
    let mut module_of: HashMap<String, String> = HashMap::new();
    for (idx, members) in layers.iter().enumerate() {
        if members.is_empty() {
            continue;
        }
        let id = format!("m-{}", idx + 1);
        for &i in members {
            module_of.insert(input.objects[i].id.clone(), id.clone());
        }
        modules.push(Module {
            id,
            name: names[idx].to_string(),
            level: Some(idx as i32),
            kind: "layer".to_string(),
            description: None,
        });
    }
    SkeletonResult { modules, module_of }
}

/// 全局一致性评分（候选架构的内部评价，不依赖 DS）——三个维度等权：
/// ① 层间单向性（正向依赖占比，越高越一致）；
/// ② 模块内聚性（模块内依赖占比，越高越内聚）；
/// ③ 命名一致性（模块内主导角色占比，越高越一致）。
fn score_candidate(input: &SkeletonInput, skeleton: &SkeletonResult) -> f64 {
    let n = input.objects.len();
    if n == 0 {
        return 0.0;
    }
    // 模块 id → level
    let mod_level: HashMap<&str, i32> = skeleton
        .modules
        .iter()
        .map(|m| (m.id.as_str(), m.level.unwrap_or(0)))
        .collect();

    // ① 层间单向性 + ② 模块内聚性
    let mut intra = 0u32;
    let mut inter_forward = 0u32;
    let mut inter_backward = 0u32;
    for &(f, t, w) in &input.deps {
        let fm = skeleton.module_of.get(&input.objects[f].id);
        let tm = skeleton.module_of.get(&input.objects[t].id);
        if let (Some(fm), Some(tm)) = (fm, tm) {
            if fm == tm {
                intra += w;
            } else {
                let fl = mod_level.get(fm.as_str()).copied().unwrap_or(0);
                let tl = mod_level.get(tm.as_str()).copied().unwrap_or(0);
                if fl <= tl {
                    inter_forward += w;
                } else {
                    inter_backward += w;
                }
            }
        }
    }
    let total_inter = inter_forward + inter_backward;
    let unidir = if total_inter == 0 { 1.0 } else { inter_forward as f64 / total_inter as f64 };
    let cohesion = if intra + total_inter == 0 { 0.0 } else { intra as f64 / (intra + total_inter) as f64 };

    // ③ 命名一致性：模块内主导角色占比（按对象数加权）
    let mut members_of: HashMap<&str, Vec<&str>> = HashMap::new();
    for (obj, mid) in &skeleton.module_of {
        members_of.entry(mid.as_str()).or_default().push(obj.as_str());
    }
    let mut name_consistent = 0usize;
    for (_, objs) in &members_of {
        let mut roles: HashMap<&str, usize> = HashMap::new();
        for o in objs {
            *roles.entry(crate::naming::role_of(o)).or_insert(0) += 1;
        }
        name_consistent += roles.values().max().copied().unwrap_or(0);
    }
    let name_consistency = name_consistent as f64 / n as f64;

    unidir + cohesion + name_consistency
}

/// 候选生成 + 全局一致性评分 + 选优（方案 A：替代硬 if-else 选策略）。
/// 生成 4 个候选（目录分层/角色分层/模块化/层聚合），评分选最优——不做「单路径早期决策」。
pub fn build_skeleton_best(input: &SkeletonInput) -> SkeletonResult {
    let candidates: Vec<SkeletonResult> = vec![
        build_skeleton_with_depth(input, 1, false, false), // 目录分层
        build_role_layered(input),                          // 角色分层
        build_skeleton(input, false, false),                // 模块化（机制 A）
        build_skeleton(input, true, true),                  // 层聚合（机制 B + 层聚合）
    ];
    let mut best: Option<(f64, SkeletonResult)> = None;
    for c in candidates {
        let s = score_candidate(input, &c);
        if best.as_ref().map_or(true, |(bs, _)| s > *bs) {
            best = Some((s, c));
        }
    }
    best.map(|(_, c)| c)
        .unwrap_or_else(|| build_skeleton(input, false, false))
}

// ─── 主流程 ─────────────────────────────────────────────────────

/// 构建 L2 骨架：目录候选 → 机制 A 粒度 → 机制 B 拆分 → 层聚合 → 拓扑分层
///
/// `enable_hub_split`：机制 B（拓扑源/汇拆分）开关。
/// `enable_layer_aggregation`：层聚合（跨包同角色合并为层）开关。
/// ⚠️ 层聚合是「视点选择」：对 DS=技术层的项目（PetClinic/JHipster）有效，对
/// DS=功能域的项目（Unibridge）反而打散域——需风格判定（后续），当前独立开关对比验证。
pub fn build_skeleton(
    input: &SkeletonInput,
    enable_hub_split: bool,
    enable_layer_aggregation: bool,
) -> SkeletonResult {
    // 机制 A：目录粒度选择（MQ 最优深度）
    let depth = choose_depth(input);
    build_skeleton_with_depth(input, depth, enable_hub_split, enable_layer_aggregation)
}

/// 按指定目录深度构建骨架（build_skeleton 的核心，depth 可指定——视点判定后决定深度）
pub fn build_skeleton_with_depth(
    input: &SkeletonInput,
    depth: usize,
    enable_hub_split: bool,
    enable_layer_aggregation: bool,
) -> SkeletonResult {
    let n = input.objects.len();
    if n == 0 {
        return SkeletonResult {
            modules: Vec::new(),
            module_of: HashMap::new(),
        };
    }

    let lang_common = lang_common_prefix(&input.objects);

    // 目录候选划分
    let mut partition = candidate_partition(&input.objects, &lang_common, depth);

    // 3. 机制 B：拓扑源/汇保守拆分 + 层聚合（可选）
    if enable_hub_split {
        partition = split_hub_authority(partition, input);
        if enable_layer_aggregation {
            partition = aggregate_layers(partition, input);
        }
    }

    // 4. 模块间依赖 + 分层
    let (deps, module_set) = module_deps(input, &partition);
    let mut module_list: Vec<String> = module_set.into_iter().collect();
    module_list.sort();
    let levels = assign_levels(&deps, &module_list);

    // 5. 组装输出（module_list 是原始 partition key，name 用可读名，key→id 单独映射）
    let mut modules = Vec::new();
    let mut key_to_id: HashMap<String, String> = HashMap::new();
    for (idx, key) in module_list.iter().enumerate() {
        let id = format!("m-{}", idx + 1);
        key_to_id.insert(key.clone(), id.clone());
        modules.push(Module {
            id,
            name: crate::naming::module_name(key),
            level: levels.get(key).copied(),
            kind: "layer".to_string(),
            description: None,
        });
    }

    // 对象 → 模块映射（partition key → id）
    let mut module_of: HashMap<String, String> = HashMap::new();
    for (key, members) in &partition {
        if let Some(mid) = key_to_id.get(key) {
            for &i in members {
                module_of.insert(input.objects[i].id.clone(), mid.clone());
            }
        }
    }

    SkeletonResult { modules, module_of }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn obj(id: &str, lang: &str) -> SkelObject {
        SkelObject {
            id: id.to_string(),
            path: id.to_string(),
            lang: lang.to_string(),
        }
    }

    #[test]
    fn test_dir_segments_java() {
        let o = obj("com.foo.Bar", "java");
        assert_eq!(dir_segments(&o), vec!["com".to_string(), "foo".to_string()]);
    }

    #[test]
    fn test_dir_segments_path() {
        let o = SkelObject {
            id: "src/web/app/core.ts".into(),
            path: "src/web/app/core.ts".into(),
            lang: "ts".into(),
        };
        assert_eq!(dir_segments(&o), vec!["src", "web", "app"]);
    }

    #[test]
    fn test_candidate_partition_depth() {
        let objs = vec![obj("com.foo.A", "java"), obj("com.foo.B", "java"), obj("com.bar.C", "java")];
        let lc = lang_common_prefix(&objs);
        let part = candidate_partition(&objs, &lc, 1);
        assert_eq!(part.len(), 2); // java/foo, java/bar
        // 模块名带语言前缀 + 相对段
        let names: Vec<&String> = part.iter().map(|(n, _)| n).collect();
        assert!(names.contains(&&"java/foo".to_string()));
        assert!(names.contains(&&"java/bar".to_string()));
    }

    #[test]
    fn test_dag_ratio_acyclic() {
        let mut deps = HashMap::new();
        deps.insert(("a".to_string(), "b".to_string()), 1u32);
        deps.insert(("b".to_string(), "c".to_string()), 1u32);
        assert_eq!(dag_acyclic_ratio(&deps), 1.0);
    }

    #[test]
    fn test_dag_ratio_cycle() {
        let mut deps = HashMap::new();
        deps.insert(("a".to_string(), "b".to_string()), 1u32);
        deps.insert(("b".to_string(), "a".to_string()), 1u32);
        assert!((dag_acyclic_ratio(&deps) - 0.0).abs() < 1e-9);
    }

    #[test]
    fn test_build_skeleton_simple() {
        // com.foo: A→B→C 链；com.bar: D → A（跨模块依赖，使 depth 2 有切分意义）
        let objs = vec![
            obj("com.foo.A", "java"),
            obj("com.foo.B", "java"),
            obj("com.foo.C", "java"),
            obj("com.bar.D", "java"),
        ];
        let deps = vec![(0, 1, 1), (1, 2, 1), (3, 0, 1)];
        let input = SkeletonInput { objects: objs, deps };
        let res = build_skeleton(&input, false, false);
        assert_eq!(res.modules.len(), 2); // com/foo, com/bar
        assert_eq!(res.module_of["com.foo.A"], res.module_of["com.foo.B"]);
        assert_ne!(res.module_of["com.foo.A"], res.module_of["com.bar.D"]);
        // 分层：D→A → com/bar 入度 0（level 0）、com/foo 入度 1（level 1）
        let m_bar = &res.module_of["com.bar.D"];
        let m_foo = &res.module_of["com.foo.A"];
        let l_bar = res.modules.iter().find(|m| &m.id == m_bar).unwrap().level;
        let l_foo = res.modules.iter().find(|m| &m.id == m_foo).unwrap().level;
        assert!(l_foo.unwrap() > l_bar.unwrap());
    }

    #[test]
    fn test_hub_split_no_false_positive_on_chain() {
        // com/foo: A→B→C（同层链，A→C 无直接边）；com/bar: D→A
        let objs = vec![
            obj("com.foo.A", "java"),
            obj("com.foo.B", "java"),
            obj("com.foo.C", "java"),
            obj("com.bar.D", "java"),
        ];
        let deps = vec![(0, 1, 1), (1, 2, 1), (3, 0, 1)];
        let input = SkeletonInput { objects: objs, deps };
        let res = build_skeleton(&input, true, true); // 机制 B + 层聚合
        // A→C 无直接边 → com/foo 不应被拆成 <hub>/<auth>
        assert_eq!(res.modules.len(), 2);
        assert!(res
            .modules
            .iter()
            .all(|m| !m.name.contains("<hub_") && !m.name.contains("<auth_")));
    }

    #[test]
    fn test_hub_split_cross_layer() {
        // com/x: Controller→{Service,EntityA,EntityB}（Controller hub、Entity auth，直接边存在）
        let objs = vec![
            obj("com.x.Controller", "java"),
            obj("com.x.Service", "java"),
            obj("com.x.EntityA", "java"),
            obj("com.x.EntityB", "java"),
        ];
        let deps = vec![(0, 1, 1), (0, 2, 1), (0, 3, 1), (1, 2, 1), (1, 3, 1)];
        let input = SkeletonInput { objects: objs, deps };
        let res = build_skeleton(&input, true, true);
        assert!(res.modules.iter().any(|m| m.name.contains("驱动器")));
        assert!(res.modules.iter().any(|m| m.name.contains("数据")));
        let c = &res.module_of["com.x.Controller"];
        let e = &res.module_of["com.x.EntityA"];
        assert_ne!(c, e);
    }

    #[test]
    fn test_assign_levels_chain() {
        let mut deps = HashMap::new();
        deps.insert(("controller".to_string(), "service".to_string()), 1u32);
        deps.insert(("service".to_string(), "repo".to_string()), 1u32);
        let mods = vec!["controller".to_string(), "service".to_string(), "repo".to_string()];
        let levels = assign_levels(&deps, &mods);
        assert_eq!(levels["controller"], 0);
        assert_eq!(levels["service"], 1);
        assert_eq!(levels["repo"], 2);
    }
}
