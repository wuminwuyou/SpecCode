//! MDG（Module Dependency Graph）— Bunch 输入
//!
//! MDG = (M, R)：M 为命名模块集（节点），R 为有序依赖对（边，可带权重）。
//! Bunch 论文：节点 = 类/文件/包，边 = 调用/继承/导入。本实现从 spec-scan 的
//! FileDependency[] 构建（边权重 = 聚合依赖计数）。

/// MDG 节点索引 → 名称
pub type NodeId = usize;

/// MDG 结构（有向图）
#[derive(Debug, Clone)]
pub struct ModuleDependencyGraph {
    /// 节点名称（模块路径/类名）
    pub nodes: Vec<String>,
    /// 邻接表：nodes[from] 的依赖 (to, weight)
    pub edges: Vec<Vec<(NodeId, u32)>>,
}

impl ModuleDependencyGraph {
    /// 从文件依赖列表构建（骨架，S1 实现聚合）
    pub fn from_file_dependencies(_deps: &[(String, String)]) -> Self {
        ModuleDependencyGraph {
            nodes: Vec::new(),
            edges: Vec::new(),
        }
    }

    /// 节点数
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }
}
