// 自定义二次贝塞尔曲线边（reactflow@11 实现，迁移自 architect-pilot 前端）
// 利用曲率偏移实现扇形展开：CP = M + curvature × perp
import { BaseEdge, type EdgeProps } from 'reactflow'

export default function CurvedEdge({
  id,
  sourceX,
  sourceY,
  targetX,
  targetY,
  label,
  style,
  markerEnd,
  data,
}: EdgeProps) {
  const curvature: number = (data as any)?.curvature ?? 0

  const dx = targetX - sourceX
  const dy = targetY - sourceY
  const dist = Math.sqrt(dx * dx + dy * dy) || 1
  const perpX = -dy / dist
  const perpY = dx / dist

  const midX = (sourceX + targetX) / 2
  const midY = (sourceY + targetY) / 2
  const cpX = midX + curvature * perpX
  const cpY = midY + curvature * perpY

  const path = `M ${sourceX} ${sourceY} Q ${cpX} ${cpY} ${targetX} ${targetY}`
  const labelX = cpX + curvature * perpX * 0.15
  const labelY = cpY + curvature * perpY * 0.15

  return (
    <BaseEdge
      id={id}
      path={path}
      label={label}
      labelX={labelX}
      labelY={labelY}
      style={style}
      markerEnd={markerEnd}
    />
  )
}
