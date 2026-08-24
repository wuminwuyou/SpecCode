//! 检索配置（对应建库方案 §3.1 SchemeConfig 的检索部分；S2G 默认 = FTS + multi_signal 种子 + 图扩散）。

#[derive(Debug, Clone)]
pub struct QueryConfig {
    pub thesaurus: bool,
    pub multi_signal: bool,
    pub graph_diffusion: bool,
    pub graph_seed_n: usize,
    pub seed_max_per_doc: usize,
    pub graph_quota: usize,
    pub edge_hint_boost: f64,
    pub edge_authority_norm: bool,
    pub max_top_n: usize,
    pub max_top_k: usize,     // 显示返回条数（--top-k 控制）
    pub k_internal: usize,    // 图融合内部 base 尺寸（固定 10，与显示 k 解耦——避免改 k 改变算法）
    pub and_min_pool: usize,
    pub fts_weights: (f64, f64, f64, f64),
    pub noise_penalty: f64,   // 噪音节（变更记录/变更历史/changelog 等）降权系数（<1 降权）
}

impl Default for QueryConfig {
    fn default() -> Self {
        // S2G：FTS 第一跳 + multi_signal 种子源 + 文档层图扩散（edge-hint + hub 归一化 + 配额追加）
        QueryConfig {
            thesaurus: true,
            multi_signal: true,
            graph_diffusion: true,
            graph_seed_n: 50,
            seed_max_per_doc: 5,
            graph_quota: 3,
            edge_hint_boost: 2.0,
            edge_authority_norm: true,
            max_top_n: 50,
            max_top_k: 10,
            k_internal: 10,
            and_min_pool: 5,
            fts_weights: (5.0, 3.0, 2.0, 1.0),
            noise_penalty: 0.1, // 变更记录等噪音节 × 0.1（命中实质内容节优先）
        }
    }
}

impl QueryConfig {
    pub fn weights_sql(&self) -> String {
        format!(
            "{},{},{},{}",
            self.fts_weights.0, self.fts_weights.1, self.fts_weights.2, self.fts_weights.3
        )
    }
}
