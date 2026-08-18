// SpecCode 外壳（浏览器 MVP）
// M3 布局：VS Code 式可拖拽 dock 工作台（flexlayout-react）
// 默认布局：左项目树 | 中画布+YAML编辑器 | 右 Agent 对话+规则编辑
// 所有视图可拖动停靠 / 拆分 / 关闭（tab / tabset 拖拽）

import { Layout, Model, TabNode, IJsonModel } from 'flexlayout-react'
import 'flexlayout-react/style/dark.css'
import { Canvas } from './canvas/Canvas'
import { Editor } from './editor/Editor'
import { AgentPanel } from './panels/AgentPanel'
import { RulesPanel } from './panels/RulesPanel'
import { ProjectTree } from './panels/ProjectTree'

// 默认布局：左（项目树）｜中（画布 + YAML 编辑器分列）｜右（Agent 对话 + 规则 tab）
const json: IJsonModel = {
  global: { tabEnableClose: true, tabEnableDrag: true },
  layout: {
    type: 'row',
    children: [
      {
        type: 'tabset',
        weight: 18,
        children: [{ type: 'tab', name: '项目', component: 'project' }],
      },
      {
        type: 'row',
        weight: 52,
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
    case 'project':
      return <ProjectTree />
    default:
      return null
  }
}

export default function App() {
  return <Layout model={model} factory={factory} />
}
