// Theme 定义（迁移自 architect-pilot 前端，与设计文档 §3.4.2 一致）

export const theme = {
  layerGroup: {
    minWidth: 400,
    minHeight: 120,
    padding: 24,
    backgroundColor: '#f8fafc',
    borderColor: '#cbd5e1',
    borderWidth: 2,
    borderRadius: 12,
    fontSize: 14,
    fontWeight: 600,
    color: '#334155',
    headerHeight: 30,
  },

  card: {
    width: 200,
    height: 100,
    backgroundColor: '#ffffff',
    borderColor: '#e2e8f0',
    borderWidth: 1,
    borderRadius: 8,
    fontSize: 13,
    fontWeight: 400,
    color: '#1e293b',
  },

  cardSelected: {
    borderColor: '#3b82f6',
    borderWidth: 2,
    boxShadow: '0 0 0 2px rgba(59,130,246,0.2)',
  },

  cardViolation: {
    borderColor: '#ef4444',
    backgroundColor: '#fef2f2',
  },

  edge: {
    stroke: '#94a3b8',
    strokeWidth: 2,
    animated: false,
  },

  edgeViolation: {
    stroke: '#ef4444',
    strokeWidth: 2,
    animated: true,
  },
} as const;

// 层颜色映射：不同层用不同颜色区分
export const layerColors: Record<string, string> = {
  'l-present': '#eff6ff',   // 浅蓝 - 表示层
  'l-application': '#f0fdf4', // 浅绿 - 应用层
  'l-domain': '#fefce8',      // 浅黄 - 领域层
  'l-infrastructure': '#fef2f2', // 浅红 - 基础设施层
};

export function getLayerColor(layerId: string): string {
  return layerColors[layerId] || '#f8fafc';
}
