// Monaco YAML 规约编辑器（技术设计 4.2 规约编辑器）
// 读取/保存 .SpecCode/.architecture/architecture.yaml。实现随 M1 落地。

import MonacoEditor from '@monaco-editor/react'

export function Editor() {
  return (
    <div style={{ height: '100%' }}>
      <MonacoEditor
        height="100%"
        defaultLanguage="yaml"
        defaultValue="# .SpecCode/.architecture/architecture.yaml"
        theme="vs-dark"
        options={{ minimap: { enabled: false } }}
      />
    </div>
  )
}
