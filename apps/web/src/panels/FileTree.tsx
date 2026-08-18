// 资源管理器文件树（设计稿 §9）——VS Code 式项目全文件目录树（递归渲染）
// /api/tree 返回项目根树，目录可展开/折叠，点击文件打开（编辑器加载）

import { useCallback, useEffect, useState } from 'react'
import { fetchTree, TreeNode } from '../api'

function TreeItem({
  node,
  depth,
  onOpen,
}: {
  node: TreeNode
  depth: number
  onOpen: (n: TreeNode) => void
}) {
  const [open, setOpen] = useState(depth < 2)
  const active = node.name === 'architecture.yaml'

  return (
    <div>
      <div
        onClick={() => (node.dir ? setOpen(!open) : onOpen(node))}
        className={`flex items-center gap-1 h-[22px] pr-2 rounded cursor-pointer ${
          active ? 'sc-selected text-sc-text' : 'text-sc-secondary hover:bg-sc-hover'
        }`}
        style={{ paddingLeft: 8 + depth * 16 }}
        title={node.path}
      >
        <span className="w-3 text-[10px] text-sc-muted flex-shrink-0">
          {node.dir ? (open ? '⌄' : '›') : ''}
        </span>
        <span className={`text-[11px] flex-shrink-0 ${active ? 'text-sc-info' : 'text-sc-muted'}`}>
          {node.dir ? '▸' : '·'}
        </span>
        <span className="text-[12px] truncate">{node.name}</span>
      </div>
      {node.dir && open && node.children?.map((c) => (
        <TreeItem key={c.path} node={c} depth={depth + 1} onOpen={onOpen} />
      ))}
    </div>
  )
}

export function FileTree() {
  const [project, setProject] = useState('')
  const [dir, setDir] = useState('')
  const [root, setRoot] = useState<TreeNode[]>([])

  const loadTree = useCallback(async () => {
    try {
      const t = await fetchTree()
      setProject(t.project)
      setDir(t.dir)
      setRoot(t.root)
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

  const openFile = (n: TreeNode) => {
    if (n.dir) return
    window.dispatchEvent(new CustomEvent('open-file', { detail: { name: n.name, path: n.path } }))
  }

  return (
    <div className="flex-1 overflow-auto py-1">
      {/* 项目 Header（§8） */}
      <div className="px-2 pt-1 pb-1.5">
        <div className="text-[12px] font-semibold text-sc-text">{project || '…'}</div>
        <div className="text-[11px] text-sc-muted truncate">{dir}</div>
      </div>
      {root.map((n) => (
        <TreeItem key={n.path} node={n} depth={0} onOpen={openFile} />
      ))}
    </div>
  )
}
