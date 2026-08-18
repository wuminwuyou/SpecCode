// 资源管理器（VS Code 式左栏，固定不可 dock 拖拽）
// 显示当前项目规约目录（.SpecCode/.architecture/）文件树，点击文件打开（编辑器加载）
// 项目切换在 App 顶部工具栏（select）

import { useCallback, useEffect, useState } from 'react'
import { fetchTree, TreeFile } from '../api'

export function FileTree() {
  const [project, setProject] = useState('')
  const [files, setFiles] = useState<TreeFile[]>([])

  const loadTree = useCallback(async () => {
    try {
      const t = await fetchTree()
      setProject(t.project)
      setFiles(t.files)
    } catch {
      // offline
    }
  }, [])

  useEffect(() => {
    loadTree()
    const onChanged = () => loadTree()
    window.addEventListener('project-changed', onChanged)
    window.addEventListener('spec-saved', onChanged)
    return () => {
      window.removeEventListener('project-changed', onChanged)
      window.removeEventListener('spec-saved', onChanged)
    }
  }, [loadTree])

  const openFile = (f: TreeFile) => {
    if (f.dir) return
    // 打开文件 → 编辑器加载（dispatch 'open-file'，Editor 监听）
    window.dispatchEvent(new CustomEvent('open-file', { detail: { name: f.name, path: f.path } }))
  }

  return (
    <div
      style={{
        width: 220,
        borderRight: '1px solid #333',
        display: 'flex',
        flexDirection: 'column',
        height: '100%',
        background: '#1e1e1e',
      }}
    >
      <div
        style={{
          padding: '6px 8px',
          borderBottom: '1px solid #333',
          color: '#ccc',
          fontSize: 12,
          fontWeight: 700,
        }}
      >
        {project || '…'}
      </div>
      <div style={{ flex: 1, overflow: 'auto', padding: '4px 0' }}>
        {files.map((f) => (
          <div
            key={f.path}
            onClick={() => openFile(f)}
            style={{
              padding: '3px 8px',
              cursor: f.dir ? 'default' : 'pointer',
              fontSize: 13,
              color: f.dir ? '#888' : '#ddd',
              whiteSpace: 'nowrap',
              overflow: 'hidden',
              textOverflow: 'ellipsis',
            }}
            title={f.path}
          >
            {f.dir ? '📁 ' : '📄 '}
            {f.name}
          </div>
        ))}
      </div>
    </div>
  )
}
