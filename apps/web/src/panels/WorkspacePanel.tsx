// 中央工作区（设计稿 §11-§21）——EditorTabs + 画布/编辑器 + BottomPanel（违规表/规约校验）
// 顶部 Tab（§12）：画布 / architecture.yaml；底部 Bottom Panel（§19）：问题 / 规约校验

import { useCallback, useEffect, useState } from 'react'
import { Canvas } from '../canvas/Canvas'
import { Editor, OpenedFile } from '../editor/Editor'
import { RulesPanel } from './RulesPanel'
import { fetchCheck, CheckResult, fetchTree } from '../api'

function EditorTab({
  active,
  onClick,
  children,
}: {
  active: boolean
  onClick: () => void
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
    </button>
  )
}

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

function BottomPanel() {
  const [tab, setTab] = useState<'problems' | 'editor' | 'rules'>('problems')
  const [check, setCheck] = useState<CheckResult | null>(null)
  // 当前打开的编辑器文件（默认 = 当前项目 architecture.yaml；文件树点击 → 切换）
  const [opened, setOpened] = useState<OpenedFile | null>(null)

  const openDefault = useCallback(async () => {
    try {
      const t = await fetchTree()
      setOpened({
        path: t.arch_path,
        name: t.arch_path.split(/[\\/]/).pop() || 'architecture.yaml',
      })
    } catch {
      // offline
    }
  }, [])

  useEffect(() => {
    const load = async () => {
      try {
        setCheck(await fetchCheck())
      } catch {
        // offline
      }
    }
    load()
    const onChanged = () => load()
    const onOpenFile = (e: Event) => {
      const detail = (e as CustomEvent).detail as { name: string; path: string }
      setOpened({ path: detail.path, name: detail.name })
      setTab('editor') // 点击文件 → 切到编辑器 tab
    }
    window.addEventListener('project-changed', onChanged)
    window.addEventListener('spec-saved', onChanged)
    window.addEventListener('open-file', onOpenFile)
    return () => {
      window.removeEventListener('project-changed', onChanged)
      window.removeEventListener('spec-saved', onChanged)
      window.removeEventListener('open-file', onOpenFile)
    }
  }, [])

  // 项目切换 → 重新打开默认规约（当前项目 architecture.yaml）
  useEffect(() => {
    openDefault()
    const onProjectChanged = () => openDefault()
    window.addEventListener('project-changed', onProjectChanged)
    return () => window.removeEventListener('project-changed', onProjectChanged)
  }, [openDefault])

  return (
    <div className="h-[280px] border-t border-sc-border flex flex-col flex-shrink-0">
      <div className="h-9 flex items-center border-b border-sc-border flex-shrink-0 bg-sc-elevated">
        <button
          onClick={() => setTab('problems')}
          className={`h-full px-3 text-xs flex items-center gap-2 ${
            tab === 'problems' ? 'text-sc-text' : 'text-sc-secondary hover:text-sc-text'
          }`}
        >
          问题
          <span className="text-[10px] px-1 rounded bg-sc-error/20 text-sc-error">
            {check?.total ?? 0}
          </span>
        </button>
        <button
          onClick={() => setTab('editor')}
          className={`h-full px-3 text-xs flex items-center gap-1.5 ${
            tab === 'editor' ? 'text-sc-text' : 'text-sc-secondary hover:text-sc-text'
          }`}
        >
          {opened?.name ?? '编辑器'}
          {opened && (
            <span
              className="text-sc-muted hover:text-sc-text"
              onClick={(e) => {
                e.stopPropagation()
                setTab('problems')
              }}
            >
              ×
            </span>
          )}
        </button>
        <button
          onClick={() => setTab('rules')}
          className={`h-full px-3 text-xs ${
            tab === 'rules' ? 'text-sc-text' : 'text-sc-secondary hover:text-sc-text'
          }`}
        >
          规约校验
        </button>
      </div>
      <div className="flex-1 overflow-auto">
        {tab === 'problems' && <ProblemTable check={check} />}
        {tab === 'editor' && <Editor file={opened} />}
        {tab === 'rules' && <RulesPanel />}
      </div>
    </div>
  )
}

export function WorkspacePanel() {
  return (
    <div className="flex-1 flex flex-col min-w-0">
      {/* 顶部：画布（架构可视化，§13 Visual 模式）——代码编辑移底部 BottomPanel */}
      <div className="h-[42px] flex items-stretch bg-sc-elevated border-b border-sc-border flex-shrink-0">
        <EditorTab active onClick={() => {}}>
          画布
        </EditorTab>
      </div>
      {/* 内容区：架构画布 */}
      <div className="flex-1 min-h-0">
        <Canvas />
      </div>
      {/* BottomPanel（§19，280px：问题 / architecture.yaml / 规约校验） */}
      <BottomPanel />
    </div>
  )
}
