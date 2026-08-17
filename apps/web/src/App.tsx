// SpecCode 外壳（浏览器 MVP）
// M1 画布：全屏 React Flow 架构图（layout.yaml 渲染）；规约编辑器（Monaco）后续接入。

import { Canvas } from './canvas/Canvas'

export default function App() {
  return (
    <div style={{ width: '100vw', height: '100vh', fontFamily: 'system-ui' }}>
      <Canvas />
    </div>
  )
}
