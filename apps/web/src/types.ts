// Layout 数据结构类型定义（服务层 /api/layout 返回，技术设计 §3.5 布局）

export interface Viewport {
  x: number;
  y: number;
  zoom: number;
}

export interface Position {
  x: number;
  y: number;
}

export interface Size {
  width: number;
  height: number;
}

export interface LayoutNode {
  label: string;
  description?: string;
  parent_id?: string;
  position: Position;
  collapsed: boolean;
  size?: Size;
  style_overrides?: Record<string, string>;
}

export interface LayoutEdge {
  source: string;
  target: string;
  type: 'smoothstep' | 'straight' | 'bezier';
  label?: string;
}

export interface LayoutFile {
  version: string;
  viewport: Viewport;
  nodes: Record<string, LayoutNode>;
  edges: Record<string, LayoutEdge>;
  /**
   * 架构类型（从 architecture.yaml 的 system.type 透传，snake_case）。
   * 决定是否启用「下层依赖上层」违规检测：
   *   layered / DDD-layered → 检测层序违规；
   *   modular-domains / 其他 → 模块平级，不按 Y 坐标判违规。
   */
  architecture_type?: string;
}

// 判断节点类型: l-* = layer, 其他 = card
export function isLayer(id: string): boolean {
  return id.startsWith('l-');
}
