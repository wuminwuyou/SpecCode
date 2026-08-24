// SpecCode 外壳 — 固定三栏 Developer Workspace（视觉设计稿 §2/§6/§30）
// TopBar + Explorer(19%) + Workspace(61%) + Agent(20%) + StatusBar
// 三栏布局：Explorer / Agent 可拖拽调宽，Workspace 自动填充

import { useRef, useState } from 'react'
import {
  setCurrentArchPath,
  currentArchPath,
  openProject,
  setCurrentProjectPath,
} from './api'
import { ExplorerPanel } from './panels/ExplorerPanel'
import { WorkspacePanel } from './panels/WorkspacePanel'
import { AgentPanel } from './panels/AgentPanel'

export default function App() {
  const [, setActive] = useState<string | undefined>(currentArchPath)
  const [openName, setOpenName] = useState<string | null>(null)
  const [openErr, setOpenErr] = useState<string | null>(null)
  const [explorerW, setExplorerW] = useState(270)
  const [agentW, setAgentW] = useState(295)
  const dirInput = useRef<HTMLInputElement>(null)

  const openFolder = async (files: FileList | null) => {
    if (!files || files.length === 0) return
    setOpenErr(null)
    // webkitdirectory：第一个文件的 webkitRelativePath 顶层段 = 所选文件夹名
    const first = files[0]
    const rel = first.webkitRelativePath || ''
    const folderName = rel.split('/')[0]
    if (!folderName) return
    try {
      const r = await openProject({ name: folderName })
      setOpenName(r.name)
      setCurrentProjectPath(r.path)
      if (r.arch_path) {
        setCurrentArchPath(r.arch_path)
        setActive(r.arch_path)
      }
      window.dispatchEvent(
        new CustomEvent('project-changed', {
          detail: { projectPath: r.path, archPath: r.arch_path, libraryFound: r.library_found },
        }),
      )
    } catch (e) {
      setOpenErr(String(e))
    }
    if (dirInput.current) dirInput.current.value = ''
  }

  return (
    <div className="flex flex-col h-full bg-sc-bg text-sc-text">
      {/* TopBar（§6，44px） */}
      <header className="h-11 flex items-center gap-2 px-4 bg-sc-panel border-b border-sc-border flex-shrink-0">
        <span className="font-semibold text-sm">SpecCode</span>
        <div className="flex-1 flex justify-center items-center gap-2">
          {/* IDE 式打开文件夹（弹出文件夹对话框） */}
          <input
            ref={dirInput}
            type="file"
            className="hidden"
            // @ts-ignore webkitdirectory 非标准
            webkitdirectory=""
            multiple
            onChange={(e) => openFolder(e.target.files)}
          />
          <button
            className="h-7 px-3 rounded text-xs text-sc-secondary border border-sc-border hover:bg-sc-hover"
            onClick={() => dirInput.current?.click()}
          >
            📂 打开文件夹
          </button>
          {openName && (
            <span className="text-xs text-sc-muted">项目：{openName}</span>
          )}
          {openErr && <span className="text-[11px] text-red-400">{openErr}</span>}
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
