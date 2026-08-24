// 中央工作区（设计稿 §11-§21）——三栏中间：画布/文件编辑器 tabs + 底部面板
// 布局模型（VS Code 式）：
// - 顶部 tab 栏：画布（架构可视化）+ 文件树打开的文件（中间栏多 tab 编辑器）
// - 中部：active tab 内容（Canvas / Monaco 文件编辑器）
// - 底部面板：问题 / architecture.yaml（规约编辑专属 tab）/ 规约校验，默认折叠 + 可拖拽调高

import { useCallback, useEffect, useRef, useState } from 'react'
import { Editor, OpenedFile } from '../editor/Editor'
import { RulesPanel } from './RulesPanel'
import { Canvas } from '../canvas/Canvas'
import { SpecLibraryView } from '../spec-library/SpecLibraryView'
// 规约库 tab（2026-08-23 重启用）：后端 /api/spec-library/* 已按新 library.db 重实现（读活跃项目 .speccode/library.db）
import { fetchCheck, CheckResult, fetchTree, hasActiveProject, currentArchPath } from '../api'

const TAB_BAR_H = 36 // 底部面板 tab 栏高度（h-9）——折叠时仅剩此高度
const EXPAND_H = 280 // 点 tab 展开的默认高度

type ViewTab = { kind: 'canvas' } | { kind: 'spec-library' } | { kind: 'file'; path: string }
type BottomTab = 'problems' | 'arch' | 'rules'

// ─── 顶部 editor tab（画布 / 文件，VS Code 式：active 高亮 + × 关闭）───

function EditorTab({
  active,
  onClick,
  onClose,
  children,
}: {
  active: boolean
  onClick: () => void
  onClose?: () => void
  children: React.ReactNode
}) {
  return (
    <button
      onClick={onClick}
      className={`h-full px-4 text-[13px] border-t-2 flex items-center gap-1.5 ${
        active
          ? 'bg-sc-bg border-sc-primary text-sc-text'
          : 'bg-sc-elevated border-transparent text-sc-secondary hover:text-sc-text'
      }`}
    >
      {children}
      {onClose && (
        <span
          className="text-sc-muted hover:text-sc-text flex-shrink-0"
          onClick={(e) => {
            e.stopPropagation()
            onClose()
          }}
        >
          ×
        </span>
      )}
    </button>
  )
}

// ─── 底部 architecture.yaml 编辑器（专属底部 tab，编辑规约 → spec-saved 刷新画布）───

function ArchEditor() {
  const [arch, setArch] = useState<OpenedFile | null>(null)
  useEffect(() => {
    const load = async () => {
      if (!hasActiveProject()) {
        setArch(null)
        return
      }
      try {
        const t = await fetchTree()
        setArch({ path: t.arch_path, name: 'architecture.yaml' })
      } catch {
        // offline
      }
    }
    load()
    const onChanged = () => load()
    window.addEventListener('project-changed', onChanged)
    return () => window.removeEventListener('project-changed', onChanged)
  }, [])
  return <Editor file={arch} />
}

// ─── 问题表（新/已知违规）───

function ProblemTable({ check }: { check: CheckResult | null }) {
  const violations = [
    ...(check?.new_violations ?? []).map((v) => ({ ...v, kind: 'New' as const })),
    ...(check?.known_violations ?? []).map((v) => ({ ...v, kind: 'Known' as const })),
  ]

  return (
    <table className="w-full text-xs">
      <thead>
        <tr className="text-sc-muted text-left border-b border-sc-border-subtle">
          <th className="py-1.5 px-3 font-medium">规则ID</th>
          <th className="py-1.5 px-3 font-medium">级别</th>
          <th className="py-1.5 px-3 font-medium">方向</th>
          <th className="py-1.5 px-3 font-medium">消息</th>
        </tr>
      </thead>
      <tbody>
        {violations.map((v, i) => (
          <tr key={i} className="border-b border-sc-border-subtle hover:bg-sc-hover">
            <td className="py-1 px-3 text-sc-info">{v.rule_id}</td>
            <td className={`py-1 px-3 ${v.kind === 'New' ? 'text-sc-error' : 'text-sc-warning'}`}>
              {v.kind}
            </td>
            <td className="py-1 px-3 text-sc-secondary">
              {v.from} → {v.to}
            </td>
            <td className="py-1 px-3 text-sc-muted truncate max-w-[240px]">{v.message}</td>
          </tr>
        ))}
        {violations.length === 0 && (
          <tr>
            <td colSpan={4} className="py-3 px-3 text-sc-muted">
              无违规
            </td>
          </tr>
        )}
      </tbody>
    </table>
  )
}

// ─── 底部面板（问题 / architecture.yaml / 规约校验；折叠时仅 tab 栏）───

function BottomPanel({
  tab,
  onTabChange,
  panelH,
}: {
  tab: BottomTab
  onTabChange: (t: BottomTab) => void
  panelH: number
}) {
  const [check, setCheck] = useState<CheckResult | null>(null)

  useEffect(() => {
    const load = async () => {
      if (!hasActiveProject()) {
        // 默认无项目：不加载 SpecCode 的校验结果（问题 tab 显示空）
        setCheck(null)
        return
      }
      try {
        setCheck(await fetchCheck())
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

  const tabBtn = (t: BottomTab, label: React.ReactNode, extra?: string) => (
    <button
      onClick={() => onTabChange(t)}
      className={`h-full px-3 text-xs flex items-center gap-2 ${extra ?? ''} ${
        tab === t ? 'text-sc-text' : 'text-sc-secondary hover:text-sc-text'
      }`}
    >
      {label}
    </button>
  )

  return (
    <div
      className="border-t border-sc-border flex flex-col flex-shrink-0 overflow-hidden"
      style={{ height: panelH }}
    >
      <div className="h-9 flex items-center border-b border-sc-border flex-shrink-0 bg-sc-elevated">
        {tabBtn(
          'problems',
          <>
            问题
            <span className="text-[10px] px-1 rounded bg-sc-error/20 text-sc-error">
              {check?.total ?? 0}
            </span>
          </>,
        )}
        {tabBtn('arch', 'architecture.yaml')}
        {tabBtn('rules', '规约校验')}
      </div>
      <div className="flex-1 overflow-auto min-h-0">
        {panelH > TAB_BAR_H &&
          (tab === 'problems' ? (
            <ProblemTable check={check} />
          ) : tab === 'arch' ? (
            <ArchEditor />
          ) : (
            <RulesPanel />
          ))}
      </div>
    </div>
  )
}

// ─── WorkspacePanel（画布 + 文件 tabs + 底部面板）───

export function WorkspacePanel() {
  const [fileTabs, setFileTabs] = useState<OpenedFile[]>([])
  const [activeTab, setActiveTab] = useState<ViewTab>({ kind: 'canvas' })
  const [bottomTab, setBottomTab] = useState<BottomTab>('problems')
  const [panelH, setPanelH] = useState(TAB_BAR_H) // 默认折叠（仅 tab 栏）
  const containerRef = useRef<HTMLDivElement>(null)

  // 文件树点击 → 中间栏编辑器 tab（architecture.yaml 专属底部 tab，避免重复编辑入口）
  useEffect(() => {
    const onOpenFile = (e: Event) => {
      const d = (e as CustomEvent).detail as { name: string; path: string }
      if (d.name === 'architecture.yaml') {
        setBottomTab('arch')
        setPanelH(EXPAND_H)
        return
      }
      setFileTabs((prev) =>
        prev.some((t) => t.path === d.path) ? prev : [...prev, { path: d.path, name: d.name }],
      )
      setActiveTab({ kind: 'file', path: d.path })
    }
    const onProjectChanged = () => {
      setFileTabs([])
      // 无架构项目（智影随行）：默认显示规约库图；有架构 → 架构画布
      setActiveTab({ kind: currentArchPath ? 'canvas' : 'spec-library' })
      setBottomTab('problems')
      setPanelH(TAB_BAR_H)
    }
    window.addEventListener('open-file', onOpenFile)
    window.addEventListener('project-changed', onProjectChanged)
    return () => {
      window.removeEventListener('open-file', onOpenFile)
      window.removeEventListener('project-changed', onProjectChanged)
    }
  }, [])

  const closeFile = useCallback(
    (path: string) => {
      setFileTabs((prev) => prev.filter((t) => t.path !== path))
      if (activeTab.kind === 'file' && activeTab.path === path) setActiveTab({ kind: 'canvas' })
    },
    [activeTab],
  )

  // 底部面板高度拖拽（VS Code 式：拖动分隔条调高，最小 = 折叠高度）
  const startResize = useCallback(
    (e: React.MouseEvent) => {
      e.preventDefault()
      const startY = e.clientY
      const startH = panelH
      const onMove = (ev: MouseEvent) => {
        const maxH = containerRef.current ? containerRef.current.clientHeight * 0.7 : 400
        const next = Math.max(TAB_BAR_H, Math.min(maxH, startH + (startY - ev.clientY)))
        setPanelH(next)
      }
      const onUp = () => {
        window.removeEventListener('mousemove', onMove)
        window.removeEventListener('mouseup', onUp)
        document.body.style.cursor = ''
      }
      document.body.style.cursor = 'row-resize'
      window.addEventListener('mousemove', onMove)
      window.addEventListener('mouseup', onUp)
    },
    [panelH],
  )

  const selectBottomTab = useCallback(
    (t: BottomTab) => {
      setBottomTab(t)
      if (panelH <= TAB_BAR_H) setPanelH(EXPAND_H) // 折叠时点 tab → 展开
    },
    [panelH],
  )

  const openedFile =
    activeTab.kind === 'file' ? fileTabs.find((f) => f.path === activeTab.path) ?? null : null

  return (
    <div ref={containerRef} className="flex-1 flex flex-col min-w-0">
      {/* 顶部 tab 栏：规约库 + 文件树打开的文件（默认视图 = 架构画布 Canvas） */}
      <div className="h-[42px] flex items-stretch bg-sc-elevated border-b border-sc-border flex-shrink-0 overflow-x-auto">
        <EditorTab
          active={activeTab.kind === 'spec-library'}
          onClick={() => setActiveTab({ kind: 'spec-library' })}
        >
          规约库
        </EditorTab>
        {fileTabs.map((f) => (
          <EditorTab
            key={f.path}
            active={activeTab.kind === 'file' && activeTab.path === f.path}
            onClick={() => setActiveTab({ kind: 'file', path: f.path })}
            onClose={() => closeFile(f.path)}
          >
            {f.name}
          </EditorTab>
        ))}
      </div>

      {/* 中部：规约库图 / 架构画布 / 文件编辑器 */}
      <div className="flex-1 min-h-0">
        {activeTab.kind === 'spec-library' ? (
          <SpecLibraryView />
        ) : activeTab.kind === 'canvas' ? (
          <Canvas />
        ) : (
          <Editor key={activeTab.path} file={openedFile} />
        )}
      </div>

      {/* 分隔条（拖拽调高底部面板） */}
      <div
        onMouseDown={startResize}
        className="h-1 flex-shrink-0 cursor-row-resize hover:bg-sc-primary/40"
      />

      {/* 底部面板（默认折叠，仅 tab 栏） */}
      <BottomPanel tab={bottomTab} onTabChange={selectBottomTab} panelH={panelH} />
    </div>
  )
}
