// 规约库视图（阶段二，P3）——控制台主画布 = 规约图（文档节点 + 边，维度分区着色）
// 点击文档节点 → 打开文档（复用 open-file 事件，如文件打开）；架构文档下钻架构图
// 数据：/api/spec-library/graph（文档层）

import { useEffect, useState } from 'react'
import ReactFlow, {
  Background,
  Controls,
  MarkerType,
  Handle,
  Position,
  type NodeProps,
  type Edge,
  type Node,
} from 'reactflow'
import 'reactflow/dist/style.css'
import { fetchSpecLibraryGraph, rebuildSpecLibraryIndex, SpecLibraryNode } from '../api'

// 六维维度 → 颜色（规约库图分组着色）
const DIM_COLORS: Record<string, string> = {
  architecture: '#58a6ff', // 蓝
  operations: '#3fb950', // 绿
  product: '#d29922', // 黄
  quality: '#f85149', // 红
  engineering: '#a371f7', // 紫
  nonfunctional: '#56d4dd', // 青
}
const DIM_COLORS_ARRAY = Object.entries(DIM_COLORS)

const kindIcon = (kind: string) => (kind === 'document' ? '📄' : '📑')

function DocNode({ data }: NodeProps) {
  const n = data as unknown as { node: SpecLibraryNode; childCount: number }
  const color = DIM_COLORS[n.node.dimension] ?? '#8b949e'
  return (
    <div
      className="rounded-md border px-3 py-2 text-xs"
      style={{
        borderColor: color,
        borderLeft: `3px solid ${color}`,
        background: '#161b22',
        width: 200,
        boxShadow: '0 1px 3px rgba(0,0,0,0.4)',
      }}
    >
      <div className="flex items-center gap-1.5">
        <span>{kindIcon(n.node.kind)}</span>
        <span className="font-semibold truncate text-sc-text">{n.node.name}</span>
      </div>
      <div className="text-[10px] text-sc-muted mt-0.5">
        {n.node.dimension}
        {n.childCount > 0 ? ` · ${n.childCount} 条目` : ''}
      </div>
      <Handle type="target" position={Position.Left} style={{ background: color }} />
      <Handle type="source" position={Position.Right} style={{ background: color }} />
    </div>
  )
}

const nodeTypes = { doc: DocNode }

export function SpecLibraryView() {
  const [nodes, setNodes] = useState<Node[]>([])
  const [edges, setEdges] = useState<Edge[]>([])
  const [status, setStatus] = useState('加载中…')

  const load = async () => {
    try {
      const g = await fetchSpecLibraryGraph()
      // 分层布局：按维度分区
      type Grouped = SpecLibraryNode & { childCount: number }
      const groups = new Map<string, Grouped[]>()
      for (const n of g.nodes) {
        if (!groups.has(n.dimension)) groups.set(n.dimension, [])
        groups.get(n.dimension)!.push({ ...n, childCount: 0 })
      }
      let x = 0
      let y = 0
      const colW = 240
      const rowH = 90
      const rfNodes: Node[] = []
      groups.forEach((list, dim) => {
        x = 0
        list.forEach((n) => {
          rfNodes.push({
            id: n.id,
            type: 'doc',
            position: {
              x: x * colW + (DIM_COLORS_ARRAY.findIndex(([d]) => d === dim) % 2) * 1200,
              y: y * rowH,
            },
            data: { node: n, childCount: n.childCount },
          })
          x++
          y++
        })
      })
      const rfEdges: Edge[] = g.edges.map((e, i) => ({
        id: `e${i}`,
        source: e.from,
        target: e.to,
        label: e.type,
        markerEnd: { type: MarkerType.ArrowClosed },
        style: { stroke: '#8b949e', strokeWidth: 1.2 },
        labelStyle: { fill: '#6e7681', fontSize: 10 },
      }))
      setNodes(rfNodes)
      setEdges(rfEdges)
      setStatus(`${g.nodes.length} 文档 · ${g.edges.length} 边`)
    } catch {
      setStatus('离线（需 spec-server 8080）')
    }
  }

  useEffect(() => {
    load()
  }, [])

  const onNodeClick = (_e: React.MouseEvent, node: Node) => {
    // 点击文档节点 → 打开文档（如文件打开；架构文档后续下钻架构图）
    const n = (node.data as { node: SpecLibraryNode }).node
    window.dispatchEvent(
      new CustomEvent('open-file', {
        detail: { name: n.name, path: `C:/Users/wumingwuyou/Desktop/ArchitectPilot/SpecCode/spec-library/${n.path}` },
      }),
    )
  }

  const onRebuild = async () => {
    const s = await rebuildSpecLibraryIndex()
    setStatus(`重建完成：${s.documents} 文档 · ${s.nodes} 节点`)
    load()
  }

  return (
    <div className="h-full flex flex-col">
      <div className="h-9 flex items-center gap-2 px-3 border-b border-sc-border bg-sc-elevated flex-shrink-0 text-xs">
        <span className="text-sc-text font-medium">规约库</span>
        <span className="text-sc-muted">{status}</span>
        <div className="flex-1" />
        {/* 维度图例 */}
        {Object.entries(DIM_COLORS).map(([d, c]) => (
          <span key={d} className="flex items-center gap-1 text-sc-secondary">
            <span className="w-2 h-2 rounded-full" style={{ background: c }} />
            {d}
          </span>
        ))}
        <button
          onClick={onRebuild}
          className="px-2 py-0.5 rounded border border-sc-border text-sc-secondary hover:bg-sc-hover"
        >
          ↻ 重建索引
        </button>
      </div>
      <div className="flex-1 min-h-0">
        <ReactFlow
          nodes={nodes}
          edges={edges}
          nodeTypes={nodeTypes}
          onNodeClick={onNodeClick}
          fitView
          minZoom={0.1}
          maxZoom={2}
          proOptions={{ hideAttribution: true }}
        >
          <Background color="#21262d" gap={20} />
          <Controls />
        </ReactFlow>
      </div>
    </div>
  )
}
