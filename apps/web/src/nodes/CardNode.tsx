// 卡节点（reactflow@11 实现，迁移自 architect-pilot 前端）
import { memo } from 'react'
import { Handle, Position, type NodeProps } from 'reactflow'
import { theme } from '../theme'

type CardNodeData = {
  label: string
  description?: string
  styleOverrides?: Record<string, string>
}

const CardNode = memo(({ data, selected }: NodeProps) => {
  const { label, description, styleOverrides } = data as CardNodeData

  const isStyle = {
    backgroundColor: styleOverrides?.backgroundColor || theme.card.backgroundColor,
    borderColor: selected
      ? theme.cardSelected.borderColor
      : styleOverrides?.borderColor || theme.card.borderColor,
    borderWidth: selected ? theme.cardSelected.borderWidth : theme.card.borderWidth,
    boxShadow: selected ? theme.cardSelected.boxShadow : undefined,
  }

  return (
    <div
      style={{
        width: theme.card.width,
        minHeight: theme.card.height,
        backgroundColor: isStyle.backgroundColor,
        border: `${isStyle.borderWidth}px solid ${isStyle.borderColor}`,
        borderRadius: theme.card.borderRadius,
        boxShadow: isStyle.boxShadow,
        padding: '12px 14px',
        display: 'flex',
        flexDirection: 'column',
        justifyContent: 'center',
        cursor: 'grab',
      }}
    >
      <div
        style={{
          fontSize: theme.card.fontSize,
          fontWeight: theme.card.fontWeight,
          color: theme.card.color,
          marginBottom: 2,
          wordBreak: 'break-word',
          lineHeight: 1.3,
        }}
      >
        {label}
      </div>
      {description && (
        <div
          style={{
            fontSize: 11,
            color: '#94a3b8',
            marginTop: 4,
            lineHeight: 1.3,
            overflow: 'hidden',
            textOverflow: 'ellipsis',
            display: '-webkit-box',
            WebkitLineClamp: 2,
            WebkitBoxOrient: 'vertical',
          }}
        >
          {description}
        </div>
      )}
      <Handle type="target" position={Position.Top} style={{ width: 8, height: 8, background: '#3b82f6' }} />
      <Handle type="source" position={Position.Bottom} style={{ width: 8, height: 8, background: '#ef4444' }} />
    </div>
  )
})

CardNode.displayName = 'CardNode'
export default CardNode
