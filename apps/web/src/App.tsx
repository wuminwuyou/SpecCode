// SpecCode 外壳 — 固定三栏 Developer Workspace（视觉设计稿 §2/§6/§30）
// TopBar + Explorer(19%) + Workspace(61%) + Agent(20%) + StatusBar
// 三栏布局：Explorer / Agent 可拖拽调宽，Workspace 自动填充

import { useEffect, useState } from 'react'
import { fetchProjects, setCurrentArchPath, currentArchPath, ProjectInfo } from './api'
import { ExplorerPanel } from './panels/ExplorerPanel'
import { WorkspacePanel } from './panels/WorkspacePanel'
import { AgentPanel } from './panels/AgentPanel'

export default function App() {
  const [projects, setProjects] = useState<ProjectInfo[]>([])
  const [active, setActive] = useState<string | undefined>(currentArchPath)
  const [explorerW, setExplorerW] = useState(270)
  const [agentW, setAgentW] = useState(295)

  useEffect(() => {
    fetchProjects()
      .then(setProjects)
      .catch(() => {})
  }, [])

  const switchProject = (p: ProjectInfo) => {
    setCurrentArchPath(p.arch_path)
    setActive(p.arch_path)
    window.dispatchEvent(new CustomEvent('project-changed', { detail: { archPath: p.arch_path } }))
  }

  return (
    <div className="flex flex-col h-full bg-sc-bg text-sc-text">
      {/* TopBar（§6，44px） */}
      <header className="h-11 flex items-center gap-2 px-4 bg-sc-panel border-b border-sc-border flex-shrink-0">
        <span className="font-semibold text-sm">SpecCode</span>
        <div className="flex-1 flex justify-center">
          <select
            value={active ?? ''}
            onChange={(e) => {
              const p = projects.find((x) => x.arch_path === e.target.value)
              if (p) switchProject(p)
            }}
            className="bg-sc-elevated border border-sc-border text-sc-text text-xs rounded-[4px] px-2 py-1 focus:border-sc-primary outline-none"
          >
            {!active && <option value="">选择项目…</option>}
            {projects.map((p) => (
              <option key={p.arch_path} value={p.arch_path}>
                {p.name}
              </option>
            ))}
          </select>
        </div>
        <button className="w-7 h-7 flex items-center justify-center rounded text-sc-secondary hover:bg-sc-hover">
          +
        </button>
        <button className="h-7 px-2 rounded text-xs text-sc-secondary border border-sc-border hover:bg-sc-hover">
          Layout
        </button>
        <button className="w-7 h-7 flex items-center justify-center rounded text-sc-secondary hover:bg-sc-hover">
          ···
        </button>
      </header>

      {/* 三栏（§2：19% / 61% / 20%） */}
      <div className="flex flex-1 min-h-0">
        <ExplorerPanel width={explorerW} onResize={setExplorerW} />
        <div className="w-px bg-sc-border flex-shrink-0" />
        <WorkspacePanel />
        <div className="w-px bg-sc-border flex-shrink-0" />
        <AgentPanel width={agentW} onResize={setAgentW} />
      </div>

      {/* StatusBar（§30，24px） */}
      <footer className="h-6 bg-sc-bg border-t border-sc-border-subtle flex items-center px-3 text-[11px] text-sc-secondary flex-shrink-0">
        <span className="mr-3">main</span>
        <span className="mr-3">↻</span>
        <span className="mr-3 text-sc-success">✓ 0</span>
        <span>△ 0</span>
        <span className="ml-auto">UTF-8 · YAML · SpecCode</span>
      </footer>
    </div>
  )
}
