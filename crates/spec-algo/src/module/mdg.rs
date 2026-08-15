//! MDG（Module Dependency Graph）— Bunch 输入
//!
//! MDG = (M, R)：M 为节点（类/文件/包），R 为有序依赖对（可带权重）。
//! 官方 MDG 解析（DependencyFileParser）：自反边跳过、重复依赖权重累加、默认权重 1。
//! 见《SpecCode架构恢复算法开发.md》§2.7。

/// MDG 节点索引 → 名称
pub type NodeId = usize;

/// MDG 结构（有向图）
#[derive(Debug, Clone)]
pub struct ModuleDependencyGraph {
    /// 节点名称（类全名/文件路径）
    pub nodes: Vec<String>,
    /// 邻接表：nodes[from] 的依赖 (to, weight)（forward 边，已聚合）
    pub edges: Vec<Vec<(NodeId, u32)>>,
    /// 反向邻接：nodes[to] 被 (from, weight) 依赖（back edges，已聚合）
    pub back_edges: Vec<Vec<(NodeId, u32)>>,
}

impl ModuleDependencyGraph {
    /// 从节点 + 依赖列表构建（deps 索引对应 nodes；同 (from,to) 权重累加；自反边跳过）
    pub fn from_deps(nodes: Vec<String>, deps: &[(usize, usize, u32)]) -> Self {
        let n = nodes.len();
        let mut edges: Vec<Vec<(NodeId, u32)>> = vec![Vec::new(); n];
        let mut back: Vec<Vec<(NodeId, u32)>> = vec![Vec::new(); n];
        for &(f, t, w) in deps {
            if f == t || f >= n || t >= n {
                continue; // 自反/越界跳过（官方：自反边跳过）
            }
            // forward 边聚合
            if let Some(idx) = edges[f].iter().position(|(tt, _)| *tt == t) {
                edges[f][idx].1 += w;
            } else {
                edges[f].push((t, w));
            }
            // back edge 聚合
            if let Some(idx) = back[t].iter().position(|(ff, _)| *ff == f) {
                back[t][idx].1 += w;
            } else {
                back[t].push((f, w));
            }
        }
        ModuleDependencyGraph { nodes, edges, back_edges: back }
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_from_deps_aggregates_duplicates() {
        let nodes = vec!["a".to_string(), "b".to_string(), "c".to_string()];
        let deps = vec![(0, 1, 2), (0, 1, 3), (1, 2, 1), (0, 0, 5)];
        let g = ModuleDependencyGraph::from_deps(nodes, &deps);
        // a→b 权重累加 2+3=5；自反 a→a 跳过
        assert_eq!(g.edges[0], vec![(1, 5)]);
        assert_eq!(g.edges[1], vec![(2, 1)]);
        assert!(g.edges[2].is_empty());
        // back edges
        assert!(g.back_edges[0].is_empty());
        assert_eq!(g.back_edges[1], vec![(0, 5)]);
        assert_eq!(g.back_edges[2], vec![(1, 1)]);
    }
}
