// Theme 定义（SpecCode 前端视觉设计稿 §14-§17）——深色 IDE 节点 + 低饱和语义色
// 画布深色 + 节点 #161b22 + 语义色边框 + 细边（非彩色流程图）

export const theme = {
  layerGroup: {
    minWidth: 400,
    minHeight: 120,
    backgroundColor: 'rgba(22, 27, 34, 0.6)',
    borderColor: '#30363d',
    borderWidth: 1,
    borderRadius: 4,
    fontSize: 12,
    fontWeight: 600,
    color: '#e6edf3',
    headerHeight: 30,
  },

  card: {
    width: 200,
    height: 100,
    backgroundColor: '#161b22',
    borderColor: '#30363d',
    borderWidth: 1,
    borderRadius: 5,
    fontSize: 13,
    fontWeight: 400,
    color: '#e6edf3',
  },

  cardSelected: {
    borderColor: '#3b82f6',
    borderWidth: 2,
    boxShadow: '0 0 0 1px rgba(59,130,246,0.35)',
  },

  cardViolation: {
    borderColor: '#f85149',
  },

  edge: {
    stroke: '#8b949e',
    strokeWidth: 1.5,
    animated: false,
  },

  edgeViolation: {
    stroke: '#f85149',
    strokeWidth: 1.5,
    animated: true,
  },
} as const;

// 层语义色（设计稿 §15：低饱和，用于边框/标题/少量 icon，不全填充）
export function getLayerColor(label: string): string {
  const l = label.toLowerCase()
  if (l.includes('server') || l.includes('application') || l.includes('web')) return '#3b82f6'
  if (l.includes('domain')) return '#d29922'
  if (l.includes('infra') || l.includes('scan')) return '#a371f7'
  if (l.includes('algo') || l.includes('llm') || l.includes('service')) return '#3fb950'
  return '#6e7681'
}
