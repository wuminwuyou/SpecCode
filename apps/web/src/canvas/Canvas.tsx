// React Flow 架构图画布（技术设计 4.2 画布）
// 获取服务层 /api/layout → 转换 React Flow 节点/边 → 渲染。
// M2 规则校验：违规由服务端 /api/check 判定（架构.yaml 的 DENY 规则驱动），
// New=红（拦截）、Known=琥珀（存量技术债）；建基线 / rebase 按钮。

import { useCallback, useEffect, useState } from 'react'
import ReactFlow, {
  Background,
  Controls,
  MiniMap,
  useNodesState,
  useEdgesState,
  type Node,
  type Edge,
  BackgroundVariant,
  MarkerType,
} from 'reactflow'
import 'reactflow/dist/style.css'

import type { LayoutFile } from '../types'
import * as api from '../api'
import type { CheckResult, CheckViolation } from '../api'
import CardNode from '../nodes/CardNode'
import LayerNode from '../nodes/LayerNode'
import CurvedEdge from '../nodes/CurvedEdge'
import { getLayerColor } from '../theme'

// ─── 边颜色映射 ───
const EDGE_COLORS: Record<string, string> = {
  CALL: '#3b82f6',
  DEPENDS_ON: '#94a3b8',
  IMPLEMENTS: '#22c55e',
  EXTENDS: '#a855f7',
}
const VIOLATION_NEW = '#f85149' // 新增违规（拦截，设计稿 §4 Error）
const VIOLATION_KNOWN = '#d29922' // 存量违规（技术债，设计稿 §4 Warning）

function getEdgeColor(label?: string): string {
  return EDGE_COLORS[label || ''] || '#94a3b8'
}

/** 违规 → (edgeKey→color, nodeId→color)：服务端 from/to = layout 节点 id */
function violationMaps(check: CheckResult | null): {
  edgeColors: Record<string, string>
  nodeColors: Record<string, string>
} {
  const edgeColors: Record<string, string> = {}
  const nodeColors: Record<string, string> = {}
  if (!check) return { edgeColors, nodeColors }
  const apply = (v: CheckViolation) => {
    const color = v.level === 'New' ? VIOLATION_NEW : VIOLATION_KNOWN
    edgeColors[`${v.from}--${v.to}`] = color
    if (!nodeColors[v.from]) nodeColors[v.from] = color
    if (!nodeColors[v.to]) nodeColors[v.to] = color
  }
  check.new_violations.forEach(apply)
  check.known_violations.forEach(apply)
  return { edgeColors, nodeColors }
}

/**
 * 将 layout.yaml 转为 React Flow 节点和贝塞尔曲线边。
 * 边扇出：同一对 (sourceLayer, targetLayer) 间 N 条边分配曲率偏移
 *   curvature = (i − (N−1)/2) × SPREAD，SPREAD = max(60, avgDist × 0.10)
 */
function layoutToFlow(layout: LayoutFile, check: CheckResult | null): { nodes: Node[]; edges: Edge[] } {
  const flowNodes: Node[] = []
  const flowEdges: Edge[] = []
  const { edgeColors, nodeColors } = violationMaps(check)

  // card → layer 映射（YAML snake_case: parent_id）
  const cardLayer: Record<string, string> = {}
  for (const [id, node] of Object.entries(layout.nodes)) {
    const parentId: string | undefined = (node as any).parent_id
    if (parentId) cardLayer[id] = parentId
  }

  // 节点（层前卡后——React Flow 要求父节点先于子节点）
  const sortedNodeEntries = Object.entries(layout.nodes).sort((a, b) => {
    const aLayer = a[0].startsWith('l-') ? 0 : 1
    const bLayer = b[0].startsWith('l-') ? 0 : 1
    return aLayer - bLayer
  })
  for (const [id, node] of sortedNodeEntries) {
    const isLayer = id.startsWith('l-')
    const parentId: string | undefined = (node as any).parent_id
    const existingOverrides: Record<string, string> | undefined = (node as any).style_overrides
    const color = nodeColors[id]
    let styleOverrides = { ...existingOverrides }
    if (color === VIOLATION_NEW) {
      styleOverrides = { ...styleOverrides, borderColor: VIOLATION_NEW, backgroundColor: '#fef2f2' }
    } else if (color === VIOLATION_KNOWN) {
      styleOverrides = { ...styleOverrides, borderColor: VIOLATION_KNOWN, backgroundColor: '#fffbeb' }
    }
    const finalOverrides = Object.keys(styleOverrides).length > 0 ? styleOverrides : undefined
    flowNodes.push({
      id,
      type: isLayer ? 'layerNode' : 'cardNode',
      position: { x: node.position.x, y: node.position.y },
      data: {
        label: node.label,
        description: node.description,
        width: node.size?.width || (isLayer ? 400 : 200),
        height: node.size?.height || (isLayer ? 200 : 100),
        collapsed: node.collapsed || false,
        styleOverrides: finalOverrides,
      },
      parentId: parentId || undefined,
      style: { zIndex: isLayer ? -1 : 0 },
      extent: parentId ? 'parent' : undefined,
    })
  }

  // 边按 (sourceLayer, targetLayer) 分组计算曲率
  const edgeList = Object.entries(layout.edges)
  const groups = new Map<string, Array<{ key: string; edge: typeof edgeList[0][1]; index: number }>>()
  for (const [key, edge] of edgeList) {
    const srcLayer = cardLayer[edge.source] || edge.source
    const tgtLayer = cardLayer[edge.target] || edge.target
    const groupKey = `${srcLayer}→${tgtLayer}`
    if (!groups.has(groupKey)) groups.set(groupKey, [])
    groups.get(groupKey)!.push({ key, edge, index: 0 })
  }
  const BASE_SPREAD = 60
  const groupSpreads = new Map<string, number>()
  for (const [groupKey, group] of groups) {
    let totalDist = 0
    let count = 0
    for (const item of group) {
      const srcNode = layout.nodes[item.edge.source]
      const tgtNode = layout.nodes[item.edge.target]
      if (srcNode && tgtNode) {
        const dx = tgtNode.position.x - srcNode.position.x
        const dy = tgtNode.position.y - srcNode.position.y
        totalDist += Math.sqrt(dx * dx + dy * dy)
        count++
      }
    }
    const avgDist = count > 0 ? totalDist / count : 200
    groupSpreads.set(groupKey, Math.max(BASE_SPREAD, avgDist * 0.10))
  }
  for (const [groupKey, group] of groups) {
    const SPREAD = groupSpreads.get(groupKey) || BASE_SPREAD
    const N = group.length
    group.forEach((item, i) => { item.index = i })
    for (const item of group) {
      const { edge, index: i } = item
      const curvature = (i - (N - 1) / 2) * SPREAD
      const edgeId = `${edge.source}--${edge.target}`
      const color = edgeColors[edgeId] || getEdgeColor(edge.label)
      const isNew = edgeColors[edgeId] === VIOLATION_NEW
      const isKnown = edgeColors[edgeId] === VIOLATION_KNOWN
      flowEdges.push({
        id: edgeId,
        source: edge.source,
        target: edge.target,
        type: 'curvedEdge',
        label: isNew ? `⚠ ${edge.label || 'VIOLATION'}` : edge.label,
        data: { curvature, groupSize: N, violation: isNew || isKnown },
        animated: isNew,
        style: {
          stroke: color,
          strokeWidth: isNew ? 2.5 : isKnown ? 2 : 1.5,
        },
        markerEnd: { type: MarkerType.ArrowClosed, color },
      })
    }
  }
  return { nodes: flowNodes, edges: flowEdges }
}

const nodeTypes = { layerNode: LayerNode, cardNode: CardNode }
const edgeTypes = { curvedEdge: CurvedEdge }

export function Canvas() {
  const [layout, setLayout] = useState<LayoutFile | null>(null)
  const [check, setCheck] = useState<CheckResult | null>(null)
  const [loading, setLoading] = useState(true)
  const [apiAvailable, setApiAvailable] = useState(false)

  const [nodes, setNodes, onNodesChange] = useNodesState<Node>([])
  const [edges, setEdges, onEdgesChange] = useEdgesState<Edge>([])

  const loadAll = useCallback(async () => {
    if (!api.hasActiveProject()) {
      // 默认无项目：不加载 SpecCode，显示占位
      setLoading(false)
      setLayout(null)
      setCheck(null)
      setApiAvailable(true)
      setNodes([])
      setEdges([])
      return
    }
    setLoading(true)
    try {
      const [l, c] = await Promise.all([api.fetchLayout(), api.fetchCheck()])
      setLayout(l)
      setCheck(c)
      setApiAvailable(true)
      setLoading(false)
    } catch {
      setApiAvailable(false)
      setLayout(null)
      setCheck(null)
      setLoading(false)
    }
  }, [])

  useEffect(() => { loadAll() }, [loadAll])

  // M3 事件协调：规约保存 / 项目切换 → 重新加载
  useEffect(() => {
    const onReload = () => loadAll()
    window.addEventListener('spec-saved', onReload)
    window.addEventListener('project-changed', onReload)
    return () => {
      window.removeEventListener('spec-saved', onReload)
      window.removeEventListener('project-changed', onReload)
    }
  }, [loadAll])

  // layout / check 变化 → 重建节点与边（服务端违规驱动染色）
  useEffect(() => {
    if (!layout) return
    const { nodes: newNodes, edges: newEdges } = layoutToFlow(layout, check)
    setNodes(newNodes)
    setEdges(newEdges)
  }, [layout, check, setNodes, setEdges])

  const refreshCheck = useCallback(() => {
    api.fetchCheck().then(setCheck).catch(console.error)
  }, [])

  // M3 非核心：Regenerate 确认（避免误覆盖画布布局）
  const handleRegenerate = useCallback(() => {
    if (!window.confirm('重新生成布局将覆盖当前画布布局，继续？')) return
    api.regenerateLayout().then(setLayout).catch(console.error)
  }, [setLayout])

  // M3 B2：画布架构编辑（重命名/删除选中节点 → 服务端改规约 → 双向刷新）
  const [selectedId, setSelectedId] = useState<string | null>(null)

  const handleRename = async () => {
    if (!selectedId) return
    const node = nodes.find((n) => n.id === selectedId)
    const cur = (node?.data as { label?: string } | undefined)?.label ?? selectedId
    const newName = window.prompt('新名称：', cur)
    if (!newName) return
    try {
      await api.editSpec({ rename: { id: selectedId, new_name: newName } })
      await loadAll()
      window.dispatchEvent(new Event('spec-saved'))
    } catch (e: unknown) {
      alert(`重命名失败: ${(e as Error).message}`)
    }
  }

  const handleDelete = async () => {
    if (!selectedId) return
    if (!window.confirm(`删除节点 ${selectedId}？（相关 relation/rule 一并移除）`)) return
    try {
      await api.editSpec({ delete: { id: selectedId } })
      setSelectedId(null)
      await loadAll()
      window.dispatchEvent(new Event('spec-saved'))
    } catch (e: unknown) {
      alert(`删除失败: ${(e as Error).message}`)
    }
  }

  const handleSave = useCallback(async () => {
    if (!layout || !apiAvailable) return
    try {
      const newNodes: Record<string, any> = {}
      for (const node of nodes) {
        const data = node.data as any
        newNodes[node.id] = {
          label: data.label as string,
          description: data.description as string | undefined,
          parent_id: node.parentId || undefined,
          position: node.position,
          collapsed: (data.collapsed as boolean) || false,
          size: data.size as any,
          style_overrides: data.styleOverrides as Record<string, string> | undefined,
        }
      }
      const newEdges: Record<string, any> = {}
      for (const edge of edges) {
        newEdges[edge.id] = {
          source: edge.source,
          target: edge.target,
          type: edge.type || 'smoothstep',
          label: (edge.label as string) || undefined,
        }
      }
      const updated: LayoutFile = { ...layout, nodes: newNodes, edges: newEdges }
      await api.saveLayout(updated)
      setLayout(updated)
    } catch (e: any) {
      console.error('Save failed:', e)
    }
  }, [layout, nodes, edges, apiAvailable])

  const handleBaseline = useCallback(async () => {
    try {
      await api.createBaseline()
      refreshCheck()
    } catch (e: any) {
      console.error('Create baseline failed:', e)
    }
  }, [refreshCheck])

  const handleRebase = useCallback(async () => {
    try {
      await api.rebaseBaseline()
      refreshCheck()
    } catch (e: any) {
      console.error('Rebase failed:', e)
    }
  }, [refreshCheck])

  // Ctrl+S 保存 / Ctrl+R 重新生成
  useEffect(() => {
    const handler = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key === 's') {
        e.preventDefault()
        handleSave()
      }
      if ((e.ctrlKey || e.metaKey) && e.key === 'r' && apiAvailable) {
        e.preventDefault()
        handleRegenerate()
      }
    }
    window.addEventListener('keydown', handler)
    return () => window.removeEventListener('keydown', handler)
  }, [handleSave, apiAvailable, handleRegenerate])

  if (loading) {
    return (
      <div style={styles.centerScreen}>
        <div style={styles.spinner} />
        <div style={{ marginTop: 16, color: '#64748b', fontSize: 16 }}>
          Loading architecture layout...
        </div>
      </div>
    )
  }

  if (!api.hasActiveProject()) {
    return (
      <div style={styles.centerScreen}>
        <div style={{ fontSize: 28, marginBottom: 12 }}>📂</div>
        <div style={{ color: '#94a3b8', fontSize: 16 }}>未打开项目</div>
        <div style={{ color: '#64748b', fontSize: 13, marginTop: 8 }}>
          点击顶部「打开文件夹」选择项目（含 .speccode 规约库）后，架构画布在此显示
        </div>
      </div>
    )
  }

  const nodeCount = layout ? Object.keys(layout.nodes).length : 0
  const edgeCount = layout ? Object.keys(layout.edges).length : 0
  const newCount = check?.new_count ?? 0
  const knownCount = check?.known_count ?? 0
  const warnings = check?.warnings ?? []

  return (
    <div style={styles.container}>
      <div style={styles.toolbar}>
        <span style={styles.title}>
          SpecCode — {nodeCount} nodes, {edgeCount} edges
          {layout?.architecture_type ? ` · ${layout.architecture_type}` : ''}
          {newCount > 0 && (
            <span style={{ color: '#ef4444', marginLeft: 8, fontWeight: 700 }}>
              ⚠ {newCount} new
            </span>
          )}
          {knownCount > 0 && (
            <span style={{ color: '#f59e0b', marginLeft: 8, fontWeight: 600 }}>
              {knownCount} known
            </span>
          )}
          {warnings.length > 0 && (
            <span style={{ color: '#8b5cf6', marginLeft: 8 }} title={warnings.join('\n')}>
              ⚠ {warnings.length} rule warnings
            </span>
          )}
          {!apiAvailable && <span style={{ color: '#f59e0b', marginLeft: 8 }}>(offline)</span>}
        </span>
        <div style={styles.toolbarRight}>
          {apiAvailable && (
            <>
              {!check?.has_baseline && (
                <button onClick={handleBaseline} style={styles.btn} title="把当前全部违规设为存量技术债">
                  🏗 Create Baseline
                </button>
              )}
              {check?.has_baseline && (
                <button onClick={handleRebase} style={styles.btn} title="覆盖基线为当前状态">
                  🔁 Rebase
                </button>
              )}
              <button onClick={handleSave} style={styles.btn} title="Ctrl+S">💾 Save</button>
              <button onClick={handleRegenerate} style={styles.btn} title="Ctrl+R">🔄 Regenerate</button>
              {selectedId && (
                <>
                  <button onClick={handleRename} style={styles.btn} title="重命名选中节点">
                    ✏️ 重命名
                  </button>
                  <button onClick={handleDelete} style={styles.btn} title="删除选中节点">
                    🗑 删除
                  </button>
                </>
              )}
            </>
          )}
        </div>
      </div>

      <ReactFlow
        nodes={nodes}
        edges={edges}
        onNodesChange={onNodesChange}
        onEdgesChange={onEdgesChange}
        onSelectionChange={(params) => setSelectedId(params.nodes?.[0]?.id ?? null)}
        nodeTypes={nodeTypes}
        edgeTypes={edgeTypes as any}
        defaultViewport={layout?.viewport || { x: 0, y: 0, zoom: 1 }}
        fitView
        fitViewOptions={{ padding: 0.2 }}
        minZoom={0.1}
        maxZoom={5}
        proOptions={{ hideAttribution: true }}
      >
        <Background variant={BackgroundVariant.Dots} gap={16} size={1} color="#e2e8f0" />
        <Controls />
        <MiniMap
          nodeColor={(node) => {
            if (node.id.startsWith('l-')) return getLayerColor(node.id)
            return '#ffffff'
          }}
          maskColor="rgba(0,0,0,0.08)"
        />
      </ReactFlow>

      <div style={styles.footer}>
        <span>
          {apiAvailable
            ? '红=新增违规(拦截) · 琥珀=存量技术债 · Ctrl+S: Save · Ctrl+R: Regenerate · Drag: move · Scroll: zoom'
            : 'API 不可用——请启动 spec-server（cargo run -p spec-server）'}
        </span>
      </div>
    </div>
  )
}

const styles: Record<string, React.CSSProperties> = {
  container: { width: '100%', height: '100%', display: 'flex', flexDirection: 'column', background: '#0d1117' },
  toolbar: {
    height: 40, display: 'flex', alignItems: 'center', justifyContent: 'space-between',
    padding: '0 12px', backgroundColor: '#11161d', color: '#e6edf3', flexShrink: 0, zIndex: 10,
    borderBottom: '1px solid #30363d',
  },
  title: { fontWeight: 600, fontSize: 13, color: '#e6edf3' },
  toolbarRight: { display: 'flex', gap: 6 },
  btn: {
    padding: '4px 10px', border: '1px solid #30363d', borderRadius: 4,
    backgroundColor: 'transparent', color: '#e6edf3', cursor: 'pointer', fontSize: 12,
    height: 28,
  },
  footer: {
    height: 24, display: 'flex', alignItems: 'center', justifyContent: 'center',
    backgroundColor: '#0d1117', color: '#6e7681', fontSize: 11, flexShrink: 0, zIndex: 10,
    borderTop: '1px solid #21262d',
  },
  centerScreen: {
    width: '100%', height: '100%', display: 'flex', flexDirection: 'column',
    alignItems: 'center', justifyContent: 'center',
  },
  spinner: {
    width: 40, height: 40, border: '3px solid #30363d', borderTopColor: '#3b82f6',
    borderRadius: '50%', animation: 'spin 0.8s linear infinite',
  },
}
