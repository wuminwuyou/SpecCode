// 规约库（Specification Repository）可视化图 —— 按《SpecCode 前端视觉设计稿.md》实现
// 深色工程风 + 分层图布局 + 六维节点类型图例 + 四种关系类型 + 图谱探索（hover/click/dblclick/zoom）
// 数据：/api/spec-library/graph（文档层）+ documents（子条目数）

import { createContext, useCallback, useContext, useEffect, useMemo, useState } from 'react'
import ReactFlow, {
  Background,
  Controls,
  MarkerType,
  Handle,
  Position,
  ReactFlowProvider,
  useReactFlow,
  type NodeProps,
  type Edge,
  type Node,
  type NodeMouseHandler,
} from 'reactflow'
import {
  Box,
  Server,
  BriefcaseBusiness,
  BadgeCheck,
  FileText,
  Gauge,
  Star,
  RefreshCw,
} from 'lucide-react'
import 'reactflow/dist/style.css'
import {
  fetchSpecLibraryGraph,
  fetchSpecLibraryDocuments,
  fetchSpecLibrarySubgraph,
  rebuildSpecLibraryIndex,
  SpecLibraryNode,
  hasActiveProject,
  currentProjectPath,
} from '../api'
import {
  DIMENSIONS,
  DIMENSION_KEYS,
  LAYERS,
  LAYER_HEIGHT,
  NODE_DIMENSIONS,
  RELATIONS,
  relationKey,
  THEME,
} from './config'

// Lucide 图标映射
const ICONS: Record<string, typeof Box> = {
  Box,
  Server,
  BriefcaseBusiness,
  BadgeCheck,
  FileText,
  Gauge,
}

interface FlowNodeData {
  node: SpecLibraryNode
  childCount: number
}

// ─── 聚焦状态（单一来源：hover / selected 共用，节点自算 dim，避免批量改 rfNodes 导致闪烁循环）───
interface FocusState {
  focusId: string | null
  selectedId: string | null
  neighbors: Record<string, string[]>
}
const FocusCtx = createContext<FocusState>({ focusId: null, selectedId: null, neighbors: {} })
const useFocus = () => useContext(FocusCtx)

// ─── 节点卡片（设计稿 §十二：ID/名称/版本 三行 + star）───

function SpecNodeCard({ data, id }: NodeProps) {
  const d = data as unknown as FlowNodeData
  const n = d.node
  const { focusId, selectedId, neighbors } = useFocus()
  const dim = DIMENSIONS[n.dimension] ?? DIMENSIONS.engineering
  const Icon = ICONS[dim.icon] ?? FileText
  const connected = (focusId !== null && (focusId === id || (neighbors[focusId] ?? []).includes(id)))
  const dimmed = focusId !== null && !connected
  const hovered = focusId === id && selectedId !== id
  const selected = selectedId === id
  const base = {
    background: THEME.panel,
    border: `1px solid ${THEME.border}`,
    borderLeft: `3px solid ${dim.color}`,
    boxShadow: hovered || selected ? `0 0 0 1px ${dim.color}66, 0 8px 24px rgba(0,0,0,0.5)` : '0 2px 8px rgba(0,0,0,0.35)',
    opacity: dimmed ? 0.25 : 1,
    transition: 'opacity 0.12s, box-shadow 0.12s',
    borderRadius: 8,
  }
  return (
    <div
      style={{
        width: NODE_DIMENSIONS.width,
        height: NODE_DIMENSIONS.height,
        ...base,
      }}
      className="px-2.5 py-2"
    >
      {/* 第一行：图标 + ID + star */}
      <div className="flex items-center gap-1.5" style={{ height: 20 }}>
        <span
          className="flex items-center justify-center rounded"
          style={{ width: 18, height: 18, background: `${dim.color}1f`, color: dim.color }}
        >
          <Icon size={12} strokeWidth={2} />
        </span>
        <span
          className="truncate flex-1"
          style={{ fontSize: 10, fontWeight: 500, letterSpacing: '0.02em', color: THEME.textSecondary }}
        >
          {n.id.split(':').pop()}
        </span>
        <span
          className="px-1 rounded"
          style={{ fontSize: 9, color: dim.color, background: `${dim.color}1f`, border: `1px solid ${dim.color}44` }}
        >
          {n.spec_type ?? n.dimension}
        </span>
        <Star size={12} strokeWidth={2} color={selected ? '#FACC15' : THEME.textMuted} />
      </div>
      {/* 第二行：名称 */}
      <div
        className="truncate mt-1"
        style={{ fontSize: 13, fontWeight: 500, color: THEME.textPrimary }}
      >
        {n.name}
      </div>
      {/* 第三行：版本 + 子条目数 */}
      <div className="flex items-center justify-between mt-1" style={{ fontSize: 11, color: THEME.textMuted }}>
        <span>v1.0.0</span>
        <span>
          {n.dimension}
          {d.childCount > 0 ? ` · ${d.childCount} 条目` : ''}
        </span>
      </div>
      <Handle type="target" position={Position.Left} style={{ background: dim.color, width: 6, height: 6 }} />
      <Handle type="source" position={Position.Right} style={{ background: dim.color, width: 6, height: 6 }} />
    </div>
  )
}

const nodeTypes = { spec: SpecNodeCard }

// ─── 主视图（ReactFlowProvider 包裹：useReactFlow 需在 provider 内）───

export function SpecLibraryView() {
  return (
    <ReactFlowProvider>
      <SpecLibraryInner />
    </ReactFlowProvider>
  )
}

function SpecLibraryInner() {
  const [rfNodes, setRfNodes] = useState<Node[]>([])
  const [rfEdges, setRfEdges] = useState<Edge[]>([])
  const [dimCounts, setDimCounts] = useState<Record<string, number>>({})
  const [selectedId, setSelectedId] = useState<string | null>(null)
  const [status, setStatus] = useState('加载中…')
  const [focusedDoc, setFocusedDoc] = useState<SpecLibraryNode | null>(null)
  const [edgeTooltip, setEdgeTooltip] = useState<{
    x: number
    y: number
    from: string
    to: string
    type: string
  } | null>(null)
  const { fitView } = useReactFlow()

  // 分层布局：六维 → 五层，同层水平排列
  const buildLayout = useCallback(
    (docs: SpecLibraryNode[], childCounts: Record<string, number>, edges: Edge[]) => {
      const perLayer = new Map<string, SpecLibraryNode[]>()
      for (const n of docs) {
        const layer = DIMENSIONS[n.dimension]?.layer ?? 'Application'
        if (!perLayer.has(layer)) perLayer.set(layer, [])
        perLayer.get(layer)!.push(n)
      }
      const nodes: Node[] = []
      for (const [layer, list] of perLayer) {
        const layerIdx = LAYERS.indexOf(layer as (typeof LAYERS)[number])
        const y = layerIdx * LAYER_HEIGHT + 40
        list.forEach((n, i) => {
          const x = i * (NODE_DIMENSIONS.width + 24) + 30
          nodes.push({
            id: n.id,
            type: 'spec',
            position: { x, y },
            data: { node: n, childCount: childCounts[n.id] ?? 0 } satisfies FlowNodeData,
          })
        })
      }
      return { nodes, edges }
    },
    [],
  )

  const load = useCallback(async () => {
    if (!hasActiveProject()) {
      // 默认无项目：不加载 SpecCode 的规约库
      setRfNodes([])
      setRfEdges([])
      setDimCounts({})
      setFocusedDoc(null)
      setStatus('未打开项目')
      return
    }
    try {
      const [g, docs] = await Promise.all([fetchSpecLibraryGraph(), fetchSpecLibraryDocuments()])
      const counts: Record<string, number> = {}
      for (const k of DIMENSION_KEYS) counts[k] = 0
      for (const n of g.nodes) counts[n.dimension] = (counts[n.dimension] ?? 0) + 1
      setDimCounts(counts)

      const childCounts: Record<string, number> = {}
      for (const d of docs) childCounts[d.node.id] = d.child_count

      const edges: Edge[] = g.edges.map((e, i) => {
        const r = RELATIONS[relationKey(e.type)]
        return {
          id: `e${i}`,
          source: e.from,
          target: e.to,
          type: 'smoothstep',
          markerEnd: r.marker === 'arrow' ? { type: MarkerType.ArrowClosed, color: r.color, width: 16, height: 16 } : undefined,
          style: {
            stroke: r.color,
            strokeWidth: 1.4,
            strokeDasharray: r.strokeDasharray,
            opacity: 0.85,
          },
          data: { edgeType: e.type, from: e.from, to: e.to },
        }
      })

      const { nodes } = buildLayout(g.nodes, childCounts, edges)
      setRfNodes(nodes)
      setRfEdges(edges)
      setStatus(`${g.nodes.length} 规约 · ${edges.length} 关系`)
      requestAnimationFrame(() => fitView({ padding: 0.2, duration: 300 }))
    } catch {
      setStatus('离线（需 spec-server 8080）')
    }
  }, [buildLayout, fitView])

  useEffect(() => {
    load()
    const onChanged = () => load()
    window.addEventListener('project-changed', onChanged)
    return () => window.removeEventListener('project-changed', onChanged)
  }, [load])

  // 双击文档 → 条目聚焦子图（Bug2：从文档打开为条目图）
  const loadFocused = useCallback(
    async (doc: SpecLibraryNode) => {
      try {
        const sg = await fetchSpecLibrarySubgraph(doc.id)
        const entries: Node[] = sg.nodes.map((n, i) => ({
          id: n.id,
          type: 'spec',
          position: { x: i * (NODE_DIMENSIONS.width + 24) + 30, y: 60 },
          data: { node: n, childCount: 0 } satisfies FlowNodeData,
        }))
        const edges: Edge[] = sg.edges.map((e, i) => {
          const r = RELATIONS[relationKey(e.type)]
          return {
            id: `fe${i}`,
            source: e.from,
            target: e.to,
            type: 'smoothstep',
            markerEnd:
              r.marker === 'arrow'
                ? { type: MarkerType.ArrowClosed, color: r.color, width: 16, height: 16 }
                : undefined,
            style: { stroke: r.color, strokeWidth: 1.4, strokeDasharray: r.strokeDasharray },
            data: { edgeType: e.type, from: e.from, to: e.to },
          }
        })
        setFocusedDoc(doc)
        setRfNodes(entries)
        setRfEdges(edges)
        setSelectedId(null)
        setStatus(`条目聚焦：${doc.name}（${entries.length} 条目 · ${edges.length} 关系）`)
        requestAnimationFrame(() => fitView({ padding: 0.3, duration: 300 }))
      } catch {
        setStatus('离线')
      }
    },
    [fitView],
  )

  // 返回规约图全景
  const backToOverview = useCallback(() => {
    setFocusedDoc(null)
    load()
  }, [load])

  // 交互：单一 focusId（hover 或 selected），节点经 context 自算 dim——不改 rfNodes，杜绝闪烁循环
  const [focusId, setFocusId] = useState<string | null>(null)

  // 邻居表（node id → 相邻 id 列表）
  const neighbors = useMemo(() => {
    const m: Record<string, string[]> = {}
    for (const e of rfEdges) {
      ;(m[e.source] ??= []).push(e.target)
      ;(m[e.target] ??= []).push(e.source)
    }
    return m
  }, [rfEdges])

  const onNodeMouseEnter: NodeMouseHandler = useCallback((_e, node) => {
    setFocusId(node.id)
  }, [])

  // hover 离开：清除 focus（selected 由 onNodeClick 单独维护）
  const onNodeMouseLeave = useCallback(() => {
    setFocusId(null)
  }, [])

  const onNodeClick: NodeMouseHandler = useCallback(
    (_e, node) => {
      setSelectedId((prev) => {
        const next = prev === node.id ? null : node.id
        setFocusId(next)
        return next
      })
    },
    [],
  )

  // 双击：文档 → 条目聚焦子图（下钻）；条目 → 打开 md 全文
  const onNodeDoubleClick: NodeMouseHandler = useCallback(
    (_e, node) => {
      const n = (node.data as FlowNodeData).node
      if (n.kind === 'document') {
        loadFocused(n)
        return
      }
      // 条目 → 打开所属文档全文（path 相对项目根 → 拼当前项目绝对路径）
      // library.db 的 path 形如 `规约库测试数据集-智影随行\xxx.md`，去掉项目前缀后拼 currentProjectPath
      const rel = n.path.replace(/\\/g, '/').replace(/^[^/]+\//, '')
      const full = currentProjectPath
        ? `${currentProjectPath}/${rel}`
        : `C:/Users/wumingwuyou/Desktop/ArchitectPilot/SpecCode/spec-library/${n.path}`
      window.dispatchEvent(new CustomEvent('open-file', { detail: { name: n.name, path: full } }))
    },
    [loadFocused],
  )

  const onRebuild = async () => {
    const s = await rebuildSpecLibraryIndex()
    setStatus(`重建完成：${s.documents} 文档 · ${s.nodes} 节点 · ${s.edges} 边`)
    load()
  }

  // 边 tooltip
  const onEdgeMouseEnter = useCallback(
    (_e: React.MouseEvent, edge: Edge) => {
      const d = edge.data as { edgeType?: string; from?: string; to?: string }
      setEdgeTooltip({
        x: _e.clientX,
        y: _e.clientY,
        from: d?.from ?? edge.source,
        to: d?.to ?? edge.target,
        type: relationKey(d?.edgeType ?? ''),
      })
    },
    [],
  )
  const onEdgeMouseLeave = useCallback(() => setEdgeTooltip(null), [])

  return (
    <div className="h-full flex flex-col" style={{ background: THEME.bg }}>
      {/* 顶部 Legend（设计稿 §三） */}
      <div
        className="flex items-center gap-6 px-4 py-2 flex-shrink-0 mx-3 mt-3"
        style={{
          border: `1px solid ${THEME.border}`,
          borderRadius: 8,
          background: 'rgba(10,20,31,0.75)',
          backdropFilter: 'blur(12px)',
        }}
      >
        <div className="flex items-center gap-2">
          <span style={{ fontSize: 11, color: THEME.textSecondary }}>节点类型</span>
          {DIMENSION_KEYS.map((k) => (
            <span key={k} className="flex items-center gap-1" style={{ fontSize: 11, color: THEME.textSecondary }}>
              <span className="inline-block rounded-sm" style={{ width: 10, height: 10, background: DIMENSIONS[k].color }} />
              {k} <span style={{ color: THEME.textMuted }}>{dimCounts[k] ?? 0}</span>
            </span>
          ))}
        </div>
        <div style={{ width: 1, height: 20, background: THEME.border }} />
        <div className="flex items-center gap-3">
          <span style={{ fontSize: 11, color: THEME.textSecondary }}>关系类型</span>
          {Object.entries(RELATIONS).map(([k, r]) => (
            <span key={k} className="flex items-center gap-1.5" style={{ fontSize: 11, color: THEME.textSecondary }}>
              <svg width="28" height="8">
                <line
                  x1="0" y1="4" x2="28" y2="4"
                  stroke={r.color}
                  strokeWidth="1.6"
                  strokeDasharray={r.strokeDasharray}
                />
              </svg>
              {r.label.split(' ')[1] ?? k}
            </span>
          ))}
        </div>
        <div className="flex-1" />
        <span style={{ fontSize: 11, color: THEME.textMuted }}>{status}</span>
        <button
          onClick={onRebuild}
          className="flex items-center gap-1 px-2 py-1 rounded"
          style={{ fontSize: 11, color: THEME.textSecondary, border: `1px solid ${THEME.border}`, background: THEME.panel2 }}
        >
          <RefreshCw size={11} /> 重建索引
        </button>
      </div>

      {/* 聚焦面包屑（双击下钻后显示） */}
      {focusedDoc && (
        <div
          className="flex items-center gap-2 px-4 py-1.5 flex-shrink-0"
          style={{ fontSize: 12, color: THEME.textSecondary, borderBottom: `1px solid ${THEME.border}` }}
        >
          <button
            onClick={backToOverview}
            className="px-2 py-0.5 rounded"
            style={{ border: `1px solid ${THEME.border}`, background: THEME.panel2, color: THEME.textSecondary }}
          >
            ← 规约库
          </button>
          <span style={{ color: THEME.textMuted }}>规约库 /</span>
          <span style={{ color: THEME.textPrimary }}>{focusedDoc.name}</span>
          <span className="flex-1" />
          <span style={{ fontSize: 11, color: THEME.textMuted }}>双击条目打开全文</span>
        </div>
      )}

      {/* 核心图谱（FocusCtx：节点经 context 自算高亮/dim，单一 focus 来源） */}
      <div className="flex-1 min-h-0">
        <FocusCtx.Provider value={{ focusId, selectedId, neighbors }}>
        <ReactFlow
          nodes={rfNodes}
          edges={rfEdges}
          nodeTypes={nodeTypes}
          onNodeMouseEnter={onNodeMouseEnter}
          onNodeMouseLeave={onNodeMouseLeave}
          onNodeClick={onNodeClick}
          onNodeDoubleClick={onNodeDoubleClick}
          onEdgeMouseEnter={onEdgeMouseEnter}
          onEdgeMouseLeave={onEdgeMouseLeave}
          minZoom={0.1}
          maxZoom={2.5}
          proOptions={{ hideAttribution: true }}
          fitView
          defaultEdgeOptions={{ type: 'smoothstep' }}
        >
          <Background color="#1a2634" gap={24} size={1} />
          <Controls
            showInteractive={false}
            style={{
              background: THEME.panel,
              border: `1px solid ${THEME.border}`,
              borderRadius: 8,
              color: THEME.textSecondary,
            }}
          />
        </ReactFlow>
        </FocusCtx.Provider>
      </div>

      {/* 边 tooltip */}
      {edgeTooltip && (
        <div
          className="fixed z-50 pointer-events-none px-3 py-2 rounded-md"
          style={{
            left: edgeTooltip.x + 12,
            top: edgeTooltip.y + 12,
            background: THEME.panel2,
            border: `1px solid ${THEME.border}`,
            fontSize: 11,
            color: THEME.textSecondary,
            boxShadow: '0 8px 24px rgba(0,0,0,0.5)',
          }}
        >
          <div style={{ color: THEME.textPrimary, fontWeight: 500 }}>
            {RELATIONS[edgeTooltip.type].label}
          </div>
          <div className="mt-1">
            {edgeTooltip.from} <span style={{ color: THEME.textMuted }}>↓</span> {edgeTooltip.to}
          </div>
        </div>
      )}
    </div>
  )
}
