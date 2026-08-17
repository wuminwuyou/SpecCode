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
        backgroundColor: color,
        border: `${theme.layerGroup.borderWidth}px solid ${selected ? '#3b82f6' : theme.layerGroup.borderColor}`,
        borderRadius: theme.layerGroup.borderRadius,
        boxShadow: selected ? '0 0 0 2px rgba(59,130,246,0.3)' : undefined,
        overflow: 'hidden',
        transition: 'height 0.3s ease',
      }}
    >
      <div
        style={{
          height: theme.layerGroup.headerHeight,
          padding: `0 ${theme.layerGroup.padding}px`,
          display: 'flex',
          alignItems: 'center',
          fontSize: theme.layerGroup.fontSize,
          fontWeight: theme.layerGroup.fontWeight,
          color: theme.layerGroup.color,
          borderBottom: collapsed ? 'none' : `1px solid ${theme.layerGroup.borderColor}`,
          userSelect: 'none',
          whiteSpace: 'nowrap',
        }}
      >
        {label}
      </div>
      <Handle type="source" position={Position.Right} style={{ opacity: 0 }} />
      <Handle type="target" position={Position.Left} style={{ opacity: 0 }} />
    </div>
  )
})

LayerNode.displayName = 'LayerNode'
export default LayerNode
