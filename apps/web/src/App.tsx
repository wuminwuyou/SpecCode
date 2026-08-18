// SpecCode 外壳（浏览器 MVP）
// M3 布局：VS Code 式——顶部工具栏（项目切换）+ 固定左栏（资源管理器）+ 主区 dock（可拖拽）
// 左栏（FileTree）固定不参与 dock 拖拽；画布/YAML/Agent/规则 在 dock 可拖拽停靠

import { useEffect, useState } from 'react'
import { Layout, Model, TabNode, IJsonModel } from 'flexlayout-react'
import 'flexlayout-react/style/dark.css'
import { Canvas } from './canvas/Canvas'
import { Editor } from './editor/Editor'
import { AgentPanel } from './panels/AgentPanel'
import { RulesPanel } from './panels/RulesPanel'
import { FileTree } from './panels/FileTree'
import { fetchProjects, setCurrentArchPath, currentArchPath, ProjectInfo } from './api'

// dock 主区（左栏固定不在 dock）：中画布+YAML ｜ 右 Agent+规则
const json: IJsonModel = {
  global: { tabEnableClose: true, tabEnableDrag: true },
  layout: {
    type: 'row',
    children: [
      {
        type: 'row',
        weight: 55,
        children: [
          { type: 'tabset', children: [{ type: 'tab', name: '画布', component: 'canvas' }] },
          { type: 'tabset', children: [{ type: 'tab', name: 'YAML', component: 'editor' }] },
        ],
      },
      {
        type: 'tabset',
        weight: 30,
        children: [
          { type: 'tab', name: 'Agent 对话', component: 'agent' },
          { type: 'tab', name: '规则', component: 'rules' },
        ],
      },
    ],
  },
}

const model = Model.fromJson(json)

const factory = (node: TabNode) => {
  switch (node.getComponent()) {
    case 'canvas':
      return <Canvas />
    case 'editor':
      return <Editor />
    case 'agent':
      return <AgentPanel />
    case 'rules':
      return <RulesPanel />
    default:
      return null
  }
}

export default function App() {
  const [projects, setProjects] = useState<ProjectInfo[]>([])
  const [active, setActive] = useState<string | undefined>(currentArchPath)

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
    <div style={{ display: 'flex', flexDirection: 'column', height: '100vh', fontFamily: 'system-ui' }}>
      {/* 顶部工具栏：项目选择 + 标题 */}
      <div
        style={{
          height: 36,
          borderBottom: '1px solid #333',
          display: 'flex',
          alignItems: 'center',
          padding: '0 12px',
          gap: 8,
          background: '#1e1e1e',
          flexShrink: 0,
        }}
      >
        <span style={{ fontWeight: 700, fontSize: 14 }}>SpecCode</span>
        <select
          value={active ?? ''}
          onChange={(e) => {
            const p = projects.find((x) => x.arch_path === e.target.value)
            if (p) switchProject(p)
          }}
          style={{ marginLeft: 12, fontSize: 13, padding: '2px 6px' }}
        >
          {!active && <option value="">选择项目…</option>}
          {projects.map((p) => (
            <option key={p.arch_path} value={p.arch_path}>
              {p.name}
            </option>
          ))}
        </select>
        <span style={{ color: '#888', fontSize: 12, marginLeft: 'auto' }}>规约驱动开发 (SDD)</span>
      </div>

      {/* 固定左栏（资源管理器）+ 主区 dock */}
      <div style={{ flex: 1, display: 'flex', minHeight: 0 }}>
        <FileTree />
        <div style={{ flex: 1, minWidth: 0 }}>
          <Layout model={model} factory={factory} />
        </div>
      </div>
    </div>
  )
}
