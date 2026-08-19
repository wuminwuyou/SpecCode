// 规约库可视化配置（设计稿：所有颜色/关系类型集中管理）
// 设计稿《SpecCode 前端视觉设计稿.md》——Dark Engineering UI

// ─── 主题色（设计稿 §二）───
export const THEME = {
  bg: '#050B12',
  bg2: '#07111A',
  bg3: '#09131C',
  panel: '#0A141F',
  panel2: '#0D1823',
  border: 'rgba(255,255,255,0.08)',
  textPrimary: '#E6EDF5',
  textSecondary: '#94A3B8',
  textMuted: '#64748B',
} as const

// ─── 六维节点类型（设计稿 §3.1：颜色 + 图标）───
export interface DimensionConfig {
  color: string
  icon: string // Lucide icon 名
  layer: string // 分层布局映射
}

export const DIMENSIONS: Record<string, DimensionConfig> = {
  architecture: { color: '#3B82F6', icon: 'Box', layer: 'Domain' }, // 蓝
  operations: { color: '#22C55E', icon: 'Server', layer: 'Infrastructure' }, // 绿
  product: { color: '#F59E0B', icon: 'BriefcaseBusiness', layer: 'Product' }, // 橙
  quality: { color: '#A855F7', icon: 'BadgeCheck', layer: 'Interface' }, // 紫
  engineering: { color: '#06B6D4', icon: 'FileText', layer: 'Application' }, // 青
  nonfunctional: { color: '#EF4444', icon: 'Gauge', layer: 'Interface' }, // 红
}

export const DIMENSION_KEYS = Object.keys(DIMENSIONS)

// 分层顺序（设计稿 §十九：Product → Interface → Application → Domain → Infrastructure）
export const LAYERS = ['Product', 'Interface', 'Application', 'Domain', 'Infrastructure'] as const
export const LAYER_HEIGHT = 150
export const NODE_WIDTH = 240
export const NODE_ROW_GAP = 30

// ─── 四种关系类型（设计稿 §十七/§十八：线型 + 颜色）───
export interface RelationConfig {
  label: string
  color: string
  strokeDasharray: string // SVG stroke pattern
  marker: 'arrow' | 'none'
}

export const RELATIONS: Record<string, RelationConfig> = {
  depends_on: { label: '依赖 Dependency', color: '#CBD5E1', strokeDasharray: '0', marker: 'arrow' },
  related: { label: '关联 Association', color: '#60A5FA', strokeDasharray: '8 6', marker: 'arrow' },
  references: { label: '引用 Reference', color: '#A78BFA', strokeDasharray: '2 5', marker: 'arrow' },
  implements: { label: '实现', color: '#22D3EE', strokeDasharray: '2 5', marker: 'arrow' },
  contains: { label: '包含 Containment', color: '#22D3EE', strokeDasharray: '12 5 2 5', marker: 'none' },
}

/** 后端边 type → 关系类型（未命中归为 related） */
export function relationKey(type: string): string {
  if (RELATIONS[type]) return type
  return 'related'
}

/** 节点尺寸（设计稿：节点卡片三行） */
export const NODE_DIMENSIONS = { width: 240, height: 78 }
