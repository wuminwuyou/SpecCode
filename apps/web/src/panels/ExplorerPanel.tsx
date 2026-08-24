// 左侧资源管理器（设计稿 §7-§10）——Header + 项目 + FileTree + 规约统计（底部固定）
// 可拖拽调宽（220~420px），固定不参与 dock

import { useEffect, useState } from 'react'
import { FileTree } from './FileTree'
import { fetchLayout, fetchCheck, fetchExemptions, hasActiveProject } from '../api'

function ArchitectureStats() {
  const [stats, setStats] = useState({
    components: 0,
    relations: 0,
    violations: 0,
    exemptions: 0,
    baseline: false,
  })

  useEffect(() => {
    const load = async () => {
      if (!hasActiveProject()) {
        // 默认无项目：不加载 SpecCode 的统计（保持 0 占位）
        setStats({ components: 0, relations: 0, violations: 0, exemptions: 0, baseline: false })
        return
      }
      try {
        const [layout, check, ex] = await Promise.all([
          fetchLayout(),
          fetchCheck(),
          fetchExemptions(),
        ])
        setStats({
          components: Object.values(layout.nodes ?? {}).filter((n) => n.parent_id).length,
          relations: Object.keys(layout.edges ?? {}).length,
          violations: (check.new_count ?? 0) + (check.known_count ?? 0),
          exemptions: ex.exemptions.length,
          baseline: !!check.has_baseline,
        })
      } catch {
        // offline
      }
    }
    load()
    const onChanged = () => load()
    window.addEventListener('project-changed', onChanged)
    window.addEventListener('spec-saved', onChanged)
    return () => {
      window.removeEventListener('project-changed', onChanged)
      window.removeEventListener('spec-saved', onChanged)
    }
  }, [])

  return (
    <div className="border-t border-sc-border px-3 py-2 text-xs flex-shrink-0">
      <div className="text-[11px] text-sc-secondary mb-1.5">规约统计</div>
      <StatRow label="组件" value={stats.components} />
      <StatRow label="关系" value={stats.relations} />
      <StatRow label="违反规则" value={stats.violations} error={stats.violations > 0} />
      <StatRow label="豁免" value={stats.exemptions} />
      <div className="flex justify-between py-0.5 text-[11px]">
        <span className="text-sc-secondary">基线</span>
        <span className={stats.baseline ? 'text-sc-success' : 'text-sc-muted'}>
          {stats.baseline ? '✓ 最新' : '未建'}
        </span>
      </div>
    </div>
  )
}

function StatRow({ label, value, error }: { label: string; value: number; error?: boolean }) {
  return (
    <div className="flex justify-between py-0.5 text-[11px]">
      <span className="text-sc-secondary">{label}</span>
      <span className={error ? 'text-sc-error' : 'text-sc-text'}>{value}</span>
    </div>
  )
}

export function ExplorerPanel({
  width,
  onResize,
}: {
  width: number
  onResize: (w: number) => void
}) {
  const startDrag = (e: React.MouseEvent) => {
    e.preventDefault()
    const startX = e.clientX
    const startW = width
    const onMove = (ev: MouseEvent) => {
      onResize(Math.min(420, Math.max(220, startW + ev.clientX - startX)))
    }
    const onUp = () => {
      window.removeEventListener('mousemove', onMove)
      window.removeEventListener('mouseup', onUp)
    }
    window.addEventListener('mousemove', onMove)
    window.addEventListener('mouseup', onUp)
  }

  return (
    <div
      className="bg-sc-panel border-r border-sc-border flex flex-col relative flex-shrink-0"
      style={{ width, minWidth: 220, maxWidth: 420 }}
    >
      {/* Header（§7.1） */}
      <div className="h-10 flex items-center justify-between px-3 text-[13px] font-semibold flex-shrink-0">
        <span>资源管理器</span>
        <span className="text-sc-muted text-xs">···</span>
      </div>
      <FileTree />
      <ArchitectureStats />
      {/* 拖拽条 */}
      <div
        className="absolute -right-[2px] top-0 bottom-0 w-1 cursor-col-resize hover:bg-sc-primary/40"
        onMouseDown={startDrag}
      />
    </div>
  )
}
