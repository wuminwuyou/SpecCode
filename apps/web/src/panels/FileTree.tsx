// 资源管理器文件树（react-arborist，VS Code 式——虚拟化/缩进/展开/点击打开）
// 节点图标：内联 SVG（Lucide path，设计稿 §32 线性 1.5）+ 文件扩展名着色（VS Code 默认行为）
// /api/tree 返回项目根树

import { useCallback, useEffect, useRef, useState } from 'react'
import { Tree, TreeApi, NodeApi, NodeRendererProps } from 'react-arborist'
import { fetchTree, TreeNode } from '../api'

// ─── 内联 SVG 图标（Lucide，线性 1.5，设计稿 §32）───

function ChevronIcon({ open, leaf }: { open: boolean; leaf: boolean }) {
  return (
    <svg
      width="12"
      height="12"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.5"
      strokeLinecap="round"
      strokeLinejoin="round"
      className={`text-sc-muted transition-transform duration-100 ${open ? 'rotate-90' : ''}`}
      style={{ visibility: leaf ? 'hidden' : 'visible' }}
    >
      <polyline points="9 18 15 12 9 6" />
    </svg>
  )
}

function FolderIcon({ open }: { open: boolean }) {
  return (
    <svg
      width="15"
      height="15"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.5"
      strokeLinecap="round"
      strokeLinejoin="round"
      className="text-sc-info flex-shrink-0"
    >
      {open ? (
        <path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z" />
      ) : (
        <path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z" />
      )}
    </svg>
  )
}

function FileIcon({ color }: { color: string }) {
  return (
    <svg
      width="14"
      height="14"
      viewBox="0 0 24 24"
      fill="none"
      stroke={color}
      strokeWidth="1.5"
      strokeLinecap="round"
      strokeLinejoin="round"
      className="flex-shrink-0"
    >
      <path d="M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z" />
      <path d="M14 2v4a2 2 0 0 0 2 2h4" />
    </svg>
  )
}

// ─── 文件扩展名着色（VS Code 默认：文件名按扩展名着色）───

function extColor(name: string): string {
  const ext = name.split('.').pop()?.toLowerCase() ?? ''
  const map: Record<string, string> = {
    ts: '#4ec9b0',
    tsx: '#4ec9b0',
    rs: '#ffa657',
    java: '#4ec9b0',
    yaml: '#d7ba7d',
    yml: '#d7ba7d',
    json: '#d7ba7d',
    toml: '#d7ba7d',
    md: '#4ec9b0',
    py: '#519aba',
    js: '#f1e05a',
    go: '#00add8',
  }
  return map[ext] ?? '#8b949e'
}

// ─── 节点渲染（VS Code 式：chevron + 文件夹/文件图标 + 扩展名着色）───

function FileNode({ node, style }: NodeRendererProps<TreeNode>) {
  const active = node.data.name === 'architecture.yaml'
  return (
    <div
      style={style}
      onClick={(e) => {
        e.stopPropagation()
        if (node.isLeaf) node.activate()
        else node.toggle()
      }}
      className={`flex items-center gap-1.5 rounded cursor-pointer ${
        active ? 'sc-selected' : 'hover:bg-sc-hover'
      }`}
    >
      <span className="w-3 flex justify-center flex-shrink-0">
        <ChevronIcon open={!!node.isOpen} leaf={node.isLeaf} />
      </span>
      {node.isLeaf ? (
        <FileIcon color={active ? '#58a6ff' : extColor(node.data.name)} />
      ) : (
        <FolderIcon open={!!node.isOpen} />
      )}
      <span
        className={`text-[12px] truncate ${active ? 'text-sc-text' : ''}`}
        style={{ color: !active && node.isLeaf ? extColor(node.data.name) : undefined }}
      >
        {node.data.name}
      </span>
    </div>
  )
}

export function FileTree() {
  const [project, setProject] = useState('')
  const [dir, setDir] = useState('')
  const [root, setRoot] = useState<TreeNode[]>([])
  // Tree 容器实测尺寸（react-arborist 需显式宽高才填满 flex 容器）
  const containerRef = useRef<HTMLDivElement>(null)
  const [dims, setDims] = useState({ width: 0, height: 0 })
  const treeRef = useRef<TreeApi<TreeNode>>(null)

  // Tree 挂载后展开前 2 层（VS Code 式初始，其余折叠避免树内容超高填满）
  useEffect(() => {
    const api = treeRef.current
    if (!api || !dims.height) return
    const openDepth = (nodes: NodeApi<TreeNode>[] | null, depth: number) => {
      if (!nodes || depth >= 2) return
      for (const n of nodes) {
        if (n.isInternal) {
          n.open()
          openDepth(n.children, depth + 1)
        }
      }
    }
    openDepth(api.root.children, 0)
  }, [dims.height, root])

  useEffect(() => {
    const el = containerRef.current
    if (!el) return
    const update = () => setDims({ width: el.offsetWidth, height: el.offsetHeight })
    update()
    const ro = new ResizeObserver(update)
    ro.observe(el)
    return () => ro.disconnect()
  }, [])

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
    <div className="flex-1 flex flex-col min-h-0">
      {/* 项目 Header（§8） */}
      <div className="px-2 pt-1 pb-1.5 flex-shrink-0">
        <div className="text-[12px] font-semibold text-sc-text">{project || '…'}</div>
        <div className="text-[11px] text-sc-muted truncate">{dir}</div>
      </div>
      {/* Tree 容器：flex-1 min-h-0 + 实测尺寸传给 Tree（react-arborist 填充剩余空间） */}
      <div ref={containerRef} className="flex-1 min-h-0" style={{ position: 'relative' }}>
        {dims.height > 0 && root.length > 0 && (
          <Tree
            ref={treeRef}
            data={root}
            openByDefault={false}
            rowHeight={22}
            indent={16}
            width={dims.width}
            height={dims.height}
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
    </div>
  )
}
