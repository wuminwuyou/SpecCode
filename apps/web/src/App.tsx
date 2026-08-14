// SpecCode 外壳（浏览器 MVP）
// 布局骨架：左侧 Monaco 规约编辑器 + 右侧 React Flow 架构图画布。
// 渲染实现随 M1 里程碑落地。

import { Canvas } from './canvas/Canvas'
import { Editor } from './editor/Editor'

export default function App() {
  return (
    <div style={{ display: 'flex', height: '100vh', fontFamily: 'system-ui' }}>
      <div style={{ width: '40%', borderRight: '1px solid #ccc' }}>
        <Editor />
      </div>
      <div style={{ flex: 1 }}>
        <Canvas />
      </div>
    </div>
  )
}
