//! Stage 2 组件发现 — Bunch 优化目标（MDG 聚类 + TurboMQ）
//!
//! 在 L2 模块（骨架）内，用 Bunch（MDG 构建 + TurboMQ 目标函数 + 凝聚层次聚类）发现 L3 组件，
//! 替代「目录段提取 + B-LCC」，用全局内聚-耦合权衡发现组件边界。见《SpecCode架构恢复算法开发.md》§2-§6。
//!
//! 对应规范文档 §5.5：MVP 粒度判据 = L2 模块内图聚类定 L3 候选组件。
//!
//! S1 Bunch 复现：MDG 构建 + TurboMQ + 凝聚层次聚类；GA 后置（论文实证爬山一致优于 GA）。

mod mdg;
mod turbo_mq;
mod search;

use std::collections::HashMap;

use spec_domain::ir::{Component, Module};
use spec_scan::ScanResult;

use super::skeleton::SkeletonInput;

pub use mdg::ModuleDependencyGraph;
pub use search::Agglomeration;
pub use turbo_mq::{turbo_mq, Partition};

/// L3 组件发现（管线兼容入口，基于 spec-scan）
/// ⚠️ 占位：正式管线（M1）将 ScanResult 转换后调用 discover_components。
pub fn discover_modules(_scan: &ScanResult, _modules: &[Module]) -> Vec<Component> {
    Vec::new()
}

/// 对象目录子包键：Java 取包段最后一段（`org.apache.catalina.core.X` → `core`），
/// 其他语言取路径目录段最后一段（`src/frontend/app.ts` → `frontend`）。
/// 用于超大模块粗化分组（规模化兜底）。
fn sub_package(obj: &super::skeleton::SkelObject) -> String {
    let mut segs: Vec<&str> = if obj.lang == "java" {
        obj.id.split('.').collect()
    } else {
        obj.id.split('/').collect()
    };
    segs.pop(); // 去掉末段：Java=类名，其他=文件名
    segs.last()
        .map(|s| s.to_string())
        .unwrap_or_else(|| "<default>".to_string())
}

/// L3 组件发现：每个 L2 模块内独立子图 → 凝聚层次聚类 → 组件
///
/// `module_of`：对象 id → 模块 id（骨架 S2 输出）。组件不跨模块（§5.4）。
pub fn discover_components(
    input: &SkeletonInput,
    module_of: &HashMap<String, String>,
) -> Vec<Component> {
    // 对象索引 → 模块
    let mut idx_module: HashMap<usize, String> = HashMap::new();
    for (i, obj) in input.objects.iter().enumerate() {
        if let Some(m) = module_of.get(&obj.id) {
            idx_module.insert(i, m.clone());
        }
    }
    // 每模块成员对象索引
    let mut mod_members: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, m) in &idx_module {
        mod_members.entry(m.clone()).or_default().push(*i);
    }

    let mut components = Vec::new();
    let mut cid = 0usize;
    for (module_id, mut members) in mod_members {
        members.sort_unstable();
        let m = members.len();
        if m == 0 {
            continue;
        }
        // 超大模块（>100 对象）：凝聚聚类 O(n³) 不可行 → 按目录子包分组为组件
        //（规模化兜底，工程阈值非架构判据——v2.2 Tomcat catalina 608 对象超时）
        if m > 100 {
            let mut groups: HashMap<String, Vec<usize>> = HashMap::new();
            for &gi in &members {
                let key = sub_package(&input.objects[gi]);
                groups.entry(key).or_default().push(gi);
            }
            for (_name, g) in groups {
                cid += 1;
                let pkg_ids: Vec<String> =
                    g.iter().map(|&i| input.objects[i].id.clone()).collect();
                components.push(Component {
                    id: format!("c-{}", cid),
                    name: crate::naming::component_name(&pkg_ids),
                    module_id: module_id.clone(),
                    packages: pkg_ids.clone(),
                    description: Some(crate::naming::component_desc(&pkg_ids)),
                });
            }
            continue;
        }
        // 模块内子图（仅模块内依赖边）
        let local_index: HashMap<usize, usize> =
            members.iter().enumerate().map(|(li, &gi)| (gi, li)).collect();
        let sub_deps_local: Vec<(usize, usize, u32)> = input
            .deps
            .iter()
            .filter(|&&(f, t, _)| idx_module.get(&f) == Some(&module_id) && idx_module.get(&t) == Some(&module_id))
            .map(|&(f, t, w)| (local_index[&f], local_index[&t], w))
            .collect();
        let nodes: Vec<String> = members.iter().map(|&i| input.objects[i].id.clone()).collect();
        let mdg = ModuleDependencyGraph::from_deps(nodes, &sub_deps_local);

        // 模块内聚类：小模块自然收敛（凝聚聚类 best_k 若为退化则单组件）
        let agg = search::agglomerate(&mdg);
        let partition = agg.best_partition;
        let k = partition.iter().max().map(|&x| x + 1).unwrap_or(0);
        for c in 0..k {
            let comp_members: Vec<usize> = (0..m)
                .filter(|&i| partition[i] == c)
                .map(|i| members[i])
                .collect();
            if comp_members.is_empty() {
                continue;
            }
            cid += 1;
            let pkg_ids: Vec<String> =
                comp_members.iter().map(|&i| input.objects[i].id.clone()).collect();
            components.push(Component {
                id: format!("c-{}", cid),
                name: crate::naming::component_name(&pkg_ids),
                module_id: module_id.clone(),
                packages: pkg_ids.clone(),
                description: Some(crate::naming::component_desc(&pkg_ids)),
            });
        }
    }
    components
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::skeleton::SkelObject;

    #[test]
    fn test_discover_components_two_modules() {
        // 模块 m1：a→b；模块 m2：c→d（各自内聚）
        let objects = vec![
            SkelObject { id: "com.foo.A".into(), path: "".into(), lang: "java".into() },
            SkelObject { id: "com.foo.B".into(), path: "".into(), lang: "java".into() },
            SkelObject { id: "com.bar.C".into(), path: "".into(), lang: "java".into() },
            SkelObject { id: "com.bar.D".into(), path: "".into(), lang: "java".into() },
        ];
        let deps = vec![(0, 1, 1), (2, 3, 1)];
        let input = SkeletonInput { objects, deps };
        let module_of = HashMap::from([
            ("com.foo.A".to_string(), "m1".to_string()),
            ("com.foo.B".to_string(), "m1".to_string()),
            ("com.bar.C".to_string(), "m2".to_string()),
            ("com.bar.D".to_string(), "m2".to_string()),
        ]);
        let comps = discover_components(&input, &module_of);
        // n=2 时 best_k=1 → 每模块单组件
        assert_eq!(comps.len(), 2);
        for c in &comps {
            assert!(c.module_id == "m1" || c.module_id == "m2");
            assert_eq!(c.packages.len(), 2);
        }
    }
}
