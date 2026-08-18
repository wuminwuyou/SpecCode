// 层节点（reactflow@11 实现，迁移自 architect-pilot 前端）
import { memo } from 'react'
import { Handle, Position, type NodeProps } from 'reactflow'
import { theme, getLayerColor } from '../theme'

type LayerNodeData = {
  label: string
  width: number
  height: number
  collapsed: boolean
}

const LayerNode = memo(({ data, selected }: NodeProps) => {
  const { label, width, height, collapsed } = data as LayerNodeData
  const color = getLayerColor(label)
  const displayHeight = collapsed ? theme.layerGroup.headerHeight : height

  return (
    <div
      style={{
        minWidth: Math.max(width, theme.layerGroup.minWidth),
        height: displayHeight,
        // 设计稿 §15：低饱和语义色用于边框/标题，不全填充纯色
        backgroundColor: 'rgba(22, 27, 34, 0.6)',
        border: `1px solid ${selected ? '#3b82f6' : color}`,
        borderRadius: theme.layerGroup.borderRadius,
        boxShadow: selected ? '0 0 0 1px rgba(59,130,246,0.35)' : undefined,
        overflow: 'hidden',
        transition: 'height 0.3s ease',
      }}
    >
      <div
        style={{
          height: theme.layerGroup.headerHeight,
          padding: '0 10px',
          display: 'flex',
          alignItems: 'center',
          gap: 6,
          fontSize: theme.layerGroup.fontSize,
          fontWeight: theme.layerGroup.fontWeight,
          color,
          borderBottom: collapsed ? 'none' : `1px solid ${color}40`,
          userSelect: 'none',
          whiteSpace: 'nowrap',
        }}
      >
        <span style={{ fontSize: 10, opacity: 0.7 }}>▣</span>
        {label}
      </div>
      <Handle type="source" position={Position.Right} style={{ opacity: 0 }} />
      <Handle type="target" position={Position.Left} style={{ opacity: 0 }} />
    </div>
  )
})

LayerNode.displayName = 'LayerNode'
export default LayerNode
