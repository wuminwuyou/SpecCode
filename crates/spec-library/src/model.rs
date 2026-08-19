//! 规约库数据模型（《SpecCode 规约库设计.md》§5.2）
//! 规约 = 稳定 ID + 可判定壳 + 自由核——nodes 存壳，核留在原文件。

use serde::{Deserialize, Serialize};

/// 规约节点（壳）：条目或文档
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpecNode {
    /// 稳定 ID（如 `doc:engineering:tech-design` / `product:login:FR-001`）
    pub id: String,
    /// 节点类型：document / module / interface / feature / story / test_case / tech_rule
    pub kind: String,
    /// 六维维度：architecture / operations / product / quality / engineering / nonfunctional
    pub dimension: String,
    /// 文档类型：algorithm / decision / design / spec / prd / analysis / guide / log（frontmatter type）
    pub spec_type: Option<String>,
    pub name: String,
    /// 相对规约库根的路径（如 specs/product/login.md）
    pub path: String,
    /// 父文档节点 id（两级图 containment）
    pub parent: Option<String>,
    /// 强度（语义型）：MUST / SHOULD / MAY
    pub strength: Option<String>,
    /// 优先级：P1 / P2 / P3
    pub priority: Option<String>,
    /// 摘要/场景骨架（壳，供 FTS5 检索）
    pub summary: Option<String>,
    /// 状态：draft / active / deprecated
    pub status: Option<String>,
}

/// ID 规范化：空格/特殊字符 → `-`（供边引用/跨文档寻址）
pub fn slug(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect::<String>()
}

impl SpecNode {
    pub fn document(dimension: &str, name: &str, path: &str) -> Self {
        Self {
            id: format!("doc:{dimension}:{}", slug(name)),
            kind: "document".into(),
            dimension: dimension.into(),
            spec_type: None,
            name: name.into(),
            path: path.into(),
            parent: None,
            strength: None,
            priority: None,
            summary: None,
            status: None,
        }
    }
}

/// 规约边（关系）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpecEdge {
    pub from: String,
    pub to: String,
    /// depends_on / references / implements / related
    pub r#type: String,
    /// 来源（relations/graph.yaml 或自动推导）
    pub source: Option<String>,
}

/// 文档级版本快照（§3.3，每规约 semver）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpecVersion {
    pub doc_id: String,
    pub version: String,
    /// 该版本下节点内容 hash 快照（JSON: node_id → hash）
    pub snapshot: String,
}

/// 条目级变更记录（§3.9 delta 定稿追溯）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpecDelta {
    pub node_id: String,
    /// ADDED / MODIFIED / REMOVED
    pub op: String,
    pub at: String,
    pub reason: Option<String>,
}

/// 同指条目（§3.9 别名表）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpecAlias {
    pub entry_id: String,
    pub alias_of: String,
    pub confidence: f64,
    pub reason: Option<String>,
}

/// 语义冲突（§3.9 冲突队列）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpecConflict {
    pub entry_a: String,
    pub entry_b: String,
    /// pending / resolved / dismissed
    pub status: String,
    /// 矛盾信号类型：数值 / 强度 / 枚举 / 方向
    pub signal: String,
    pub rationale: Option<String>,
}

/// 索引重建统计
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct IndexStats {
    pub nodes: usize,
    pub edges: usize,
    pub documents: usize,
    pub errors: usize,
}
