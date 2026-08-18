// 资源管理器文件树（react-arborist，VS Code 式——虚拟化/缩进/展开/点击打开）
// /api/tree 返回项目根树，react-arborist Tree 渲染（虚拟滚动，大项目不卡）

import { useCallback, useEffect, useState } from 'react'
import { Tree, NodeRendererProps } from 'react-arborist'
import { fetchTree, TreeNode } from '../api'

function FileNode({ node, style }: NodeRendererProps<TreeNode>) {
  const active = node.data.name === 'architecture.yaml'
  return (
    <div
      style={{ ...style }}
      className={`flex items-center gap-1 rounded cursor-pointer ${
        active ? 'sc-selected text-sc-text' : 'text-sc-secondary hover:bg-sc-hover'
      }`}
      onClick={(e) => {
        e.stopPropagation()
        if (node.isLeaf) node.activate()
        else node.toggle()
      }}
    >
      <span className="w-4 text-[10px] text-sc-muted flex-shrink-0">
        {node.isLeaf ? '' : node.isOpen ? '⌄' : '›'}
      </span>
      <span className={`text-[11px] flex-shrink-0 ${active ? 'text-sc-info' : 'text-sc-muted'}`}>
        {node.isLeaf ? '·' : '▸'}
      </span>
      <span className="text-[12px] truncate">{node.data.name}</span>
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

  const onActivate = (node: { data: TreeNode }) => {
    if (!node.data.dir) {
      window.dispatchEvent(
        new CustomEvent('open-file', { detail: { name: node.data.name, path: node.data.path } }),
      )
    }
  }

  return (
    <div className="flex-1 overflow-auto py-1">
      {/* 项目 Header（§8） */}
      <div className="px-2 pt-1 pb-1.5">
        <div className="text-[12px] font-semibold text-sc-text">{project || '…'}</div>
        <div className="text-[11px] text-sc-muted truncate">{dir}</div>
      </div>
      {root.length > 0 && (
        <Tree
          data={root}
          openByDefault={true}
          rowHeight={22}
          indent={16}
          onActivate={onActivate}
          childrenAccessor={(n) => n.children ?? null}
          idAccessor={(n) => n.path}
          disableDrag
          disableEdit
          className="text-[12px]"
        >
          {FileNode}
        </Tree>
      )}
    </div>
  )
}
