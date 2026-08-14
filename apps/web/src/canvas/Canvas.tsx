// React Flow 架构图画布（技术设计 4.2 画布）
// 主呈现：层/卡节点 + 关系边。渲染实现随 M1 落地。

import { useCallback, useState } from 'react'
import ReactFlow, {
  Background,
  Controls,
  type Node,
  type Edge,
} from 'reactflow'
import 'reactflow/dist/style.css'

export function Canvas() {
  const [nodes] = useState<Node[]>([])
  const [edges] = useState<Edge[]>([])

  return (
    <ReactFlow
      nodes={nodes}
      edges={edges}
      fitView
      nodesDraggable
    >
      <Background />
      <Controls />
    </ReactFlow>
  )
}
