//! 布局引擎（服务层，Rust）— architecture.yaml → layout.yaml 的翻译
//!
//! 迁移自 architect-pilot/crates/infra/src/layout（旧内核布局，按技术设计应归服务层）。
//! 职责：规约（modules/components/relations）→ 自动布局坐标（layout.yaml）。
//! 渲染由外壳（TS React Flow）消费 layout.yaml，本模块不负责渲染。

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

// ─── 布局常量（技术设计 §3.5.1）────────────────────────────────

pub struct LayoutConstants;
impl LayoutConstants {
    pub const CANVAS_MARGIN: f64 = 40.0;
    pub const LAYER_GAP: f64 = 60.0;
    pub const CARD_GAP: f64 = 20.0;
    pub const LAYER_PADDING_TOP: f64 = 48.0;
    pub const LAYER_PADDING_BOTTOM: f64 = 24.0;
    pub const LAYER_PADDING_LEFT: f64 = 24.0;
    pub const CARD_WIDTH: f64 = 200.0;
    pub const CARD_HEIGHT: f64 = 100.0;
    pub const LAYER_MIN_WIDTH: f64 = 400.0;
}

// ─── layout.yaml 类型 ─────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Position {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Size {
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LayoutNode {
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    pub position: Position,
    pub collapsed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<Size>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style_overrides: Option<HashMap<String, String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LayoutEdge {
    pub source: String,
    pub target: String,
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub edge_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Viewport {
    pub x: f64,
    pub y: f64,
    pub zoom: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Layout {
    pub version: String,
    pub viewport: Viewport,
    pub nodes: HashMap<String, LayoutNode>,
    pub edges: HashMap<String, LayoutEdge>,
    /// 架构类型（从 architecture.yaml 的 system 读取；前端据此决定是否启用
    /// 「下层依赖上层」违规检测——layered/DDD-layered 才检测，modular-domains 平级不检测）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub architecture_type: Option<String>,
}

// ─── 中间架构（从 architecture.yaml 解析）────────────────────────

/// 布局节点（module 或 component）
struct LNode {
    id: String,
    name: String,
    level: u32,
    parent: Option<String>,
}

/// 布局边
struct LEdge {
    source: String,
    target: String,
    label: Option<String>,
}

/// 从 architecture.yaml 解析 → 中间架构（modules=layers、components=cards、relations=edges）
/// 返回 (layers, cards, edges, architecture_type)
fn parse_arch(yaml: &str) -> Result<(Vec<LNode>, Vec<LNode>, Vec<LEdge>, Option<String>), String> {
    let value: serde_yaml::Value =
        serde_yaml::from_str(yaml).map_err(|e| format!("YAML 解析失败: {}", e))?;

    let mut layers = Vec::new();
    let mut cards = Vec::new();
    let mut edges = Vec::new();

    // 架构类型：优先取 system.type（LLM 版已写入），兼容旧格式 system.name 含分层关键词
    let architecture_type = value
        .get("system")
        .and_then(|s| s.get("type"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    if let Some(modules) = value.get("modules").and_then(|m| m.as_sequence()) {
        for m in modules {
            let id = m.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let name = m.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let level = m.get("level").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            layers.push(LNode { id: id.clone(), name, level, parent: None });
            if let Some(comps) = m.get("components").and_then(|c| c.as_sequence()) {
                for c in comps {
                    let cid = c.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    let cname = c.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    cards.push(LNode { id: cid, name: cname, level, parent: Some(id.clone()) });
                }
            }
        }
    }
    // 兼容旧格式 layers/cards
    if layers.is_empty() {
        if let Some(ls) = value.get("layers").and_then(|v| v.as_sequence()) {
            for l in ls {
                let id = l.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let name = l.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let level = l.get("level").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                layers.push(LNode { id: id.clone(), name, level, parent: None });
                if let Some(cs) = l.get("cards").and_then(|c| c.as_sequence()) {
                    for c in cs {
                        let cid = c.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                        let cname = c.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                        cards.push(LNode { id: cid, name: cname, level, parent: Some(id.clone()) });
                    }
                }
            }
        }
    }
    // relations（from/to 或 source/target）
    if let Some(rels) = value.get("relations").and_then(|r| r.as_sequence()) {
        for r in rels {
            let from = r
                .get("from")
                .or_else(|| r.get("source"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let to = r
                .get("to")
                .or_else(|| r.get("target"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let label = r
                .get("type")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            if !from.is_empty() && !to.is_empty() {
                edges.push(LEdge { source: from, target: to, label });
            }
        }
    }
    Ok((layers, cards, edges, architecture_type))
}

// ─── 布局引擎 ──────────────────────────────────────────────────

pub struct LayoutEngine;

impl LayoutEngine {
    /// 从 architecture.yaml 文件生成 layout.yaml
    pub fn generate_from_yaml(arch_yaml: &str, old_layout: Option<&Layout>) -> Result<Layout, String> {
        let (layers, cards, edges, architecture_type) = parse_arch(arch_yaml)?;
        let mut layout = Self::generate(&layers, &cards, &edges, old_layout);
        layout.architecture_type = architecture_type;
        Ok(layout)
    }

    pub(crate) fn generate(
        layers: &[LNode],
        cards: &[LNode],
        edges: &[LEdge],
        old_layout: Option<&Layout>,
    ) -> Layout {
        let existing_nodes: HashMap<String, LayoutNode> = old_layout
            .map(|l| l.nodes.clone())
            .unwrap_or_default();
        let existing_edges: HashMap<String, LayoutEdge> = old_layout
            .map(|l| l.edges.clone())
            .unwrap_or_default();
        let viewport = old_layout
            .map(|l| l.viewport.clone())
            .unwrap_or_default();

        // Step 1: 层按 level 排序
        let mut sorted_layers: Vec<&LNode> = layers.iter().collect();
        sorted_layers.sort_by_key(|l| l.level);

        // Step 2: card → layer 映射
        let mut layer_cards: HashMap<&str, Vec<&LNode>> = HashMap::new();
        for card in cards {
            if let Some(parent) = &card.parent {
                layer_cards.entry(parent.as_str()).or_default().push(card);
            }
        }

        // Step 3: 层位置 + 尺寸
        let mut layer_positions: HashMap<String, Position> = HashMap::new();
        let mut layer_sizes: HashMap<String, Size> = HashMap::new();
        let mut cumulative_y = LayoutConstants::CANVAS_MARGIN;
        for layer in &sorted_layers {
            let cs = layer_cards.get(layer.id.as_str());
            let (width, height) = Self::compute_layer_size(cs.map(|v| v.as_slice()).unwrap_or(&[]));
            if let Some(old) = existing_nodes.get(&layer.id) {
                layer_positions.insert(layer.id.clone(), old.position.clone());
                layer_sizes.insert(layer.id.clone(), old.size.clone().unwrap_or(Size { width, height }));
            } else {
                layer_positions.insert(layer.id.clone(), Position { x: LayoutConstants::CANVAS_MARGIN, y: cumulative_y });
                layer_sizes.insert(layer.id.clone(), Size { width, height });
                cumulative_y = cumulative_y + height + LayoutConstants::LAYER_GAP;
            }
        }

        // Step 4: 卡位置（**相对父层坐标**——React Flow 12 子节点 position 相对父节点，
        // extent:'parent' 限制在父范围内；前端层前卡后排序保证父子顺序）
        let mut card_positions: HashMap<String, Position> = HashMap::new();
        for layer in &sorted_layers {
            let cs = layer_cards.get(layer.id.as_str());
            let cs = cs.map(|v| v.as_slice()).unwrap_or(&[]);
            for (index, card) in cs.iter().enumerate() {
                // 忽略旧 position（从零生成，避免旧数据干扰）
                card_positions.insert(
                    card.id.clone(),
                    Position {
                        x: LayoutConstants::LAYER_PADDING_LEFT
                            + index as f64 * (LayoutConstants::CARD_WIDTH + LayoutConstants::CARD_GAP),
                        y: LayoutConstants::LAYER_PADDING_TOP,
                    },
                );
            }
        }

        // Step 5: 构建 nodes（层节点 id 加 `l-` 前缀——前端 isLayer 约定 l-* 识别 LayerGroup）
        let mut nodes: HashMap<String, LayoutNode> = HashMap::new();
        for layer in &sorted_layers {
            let pos = layer_positions.get(&layer.id).cloned().unwrap_or(Position { x: 0.0, y: 0.0 });
            let size = layer_sizes.get(&layer.id).cloned();
            let style_overrides = existing_nodes.get(&layer.id).and_then(|n| n.style_overrides.clone());
            nodes.insert(
                format!("l-{}", layer.id),
                LayoutNode {
                    label: layer.name.clone(),
                    description: None,
                    parent_id: None,
                    position: pos,
                    collapsed: existing_nodes.get(&layer.id).map(|n| n.collapsed).unwrap_or(false),
                    size,
                    style_overrides,
                },
            );
        }
        for card in cards {
            let pos = card_positions.get(&card.id).cloned().unwrap_or(Position { x: 0.0, y: 0.0 });
            let style_overrides = existing_nodes.get(&card.id).and_then(|n| n.style_overrides.clone());
            nodes.insert(
                card.id.clone(),
                LayoutNode {
                    label: card.name.clone(),
                    description: None,
                    parent_id: card.parent.as_ref().map(|p| format!("l-{}", p)),
                    position: pos,
                    collapsed: false,
                    size: Some(Size { width: LayoutConstants::CARD_WIDTH, height: LayoutConstants::CARD_HEIGHT }),
                    style_overrides,
                },
            );
        }

        // Step 6: 构建 edges
        let mut layout_edges: HashMap<String, LayoutEdge> = HashMap::new();
        for edge in edges {
            let key = format!("{}--{}", edge.source, edge.target);
            if let Some(old) = existing_edges.get(&key) {
                layout_edges.insert(key, old.clone());
            } else {
                layout_edges.insert(
                    key,
                    LayoutEdge {
                        source: edge.source.clone(),
                        target: edge.target.clone(),
                        edge_type: Some("smoothstep".to_string()),
                        label: edge.label.clone(),
                    },
                );
            }
        }

        // Step 7: 清理孤儿（层节点 key 为 l-{id}，须与输出前缀一致）
        let arch_ids: std::collections::HashSet<String> = layers
            .iter()
            .map(|l| format!("l-{}", l.id))
            .chain(cards.iter().map(|c| c.id.clone()))
            .collect();
        nodes.retain(|id, _| arch_ids.contains(id));
        layout_edges.retain(|_, e| arch_ids.contains(&e.source) && arch_ids.contains(&e.target));

        Layout {
            version: "1.0".to_string(),
            viewport,
            nodes,
            edges: layout_edges,
            architecture_type: None,
        }
    }

    /// 层尺寸：宽 = 最大卡片行宽，高 = 顶部内边距 + 卡高 + 底部内边距
    fn compute_layer_size(cards: &[&LNode]) -> (f64, f64) {
        let count = cards.len() as f64;
        let width = (LayoutConstants::LAYER_PADDING_LEFT
            + count * LayoutConstants::CARD_WIDTH
            + (count - 1.0).max(0.0) * LayoutConstants::CARD_GAP
            + LayoutConstants::LAYER_PADDING_LEFT)
            .max(LayoutConstants::LAYER_MIN_WIDTH);
        let height = LayoutConstants::LAYER_PADDING_TOP
            + LayoutConstants::CARD_HEIGHT
            + LayoutConstants::LAYER_PADDING_BOTTOM;
        (width, height)
    }
}
