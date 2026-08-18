// 资源管理器文件树（设计稿 §9）——嵌套树 + active 态 + 语义图标
// 显示 .speccode/.architecture/ 规约目录（/api/tree），点击文件打开（编辑器加载）

import { useCallback, useEffect, useState } from 'react'
import { fetchTree, TreeFile } from '../api'

function TreeDir({
  label,
  open,
  onToggle,
}: {
  label: string
  open: boolean
  onToggle: () => void
}) {
  return (
    <div
      className="flex items-center gap-1 h-[22px] px-2 rounded hover:bg-sc-hover cursor-pointer text-sc-text"
      onClick={onToggle}
    >
      <span className="text-[10px] text-sc-muted w-3">{open ? '⌄' : '›'}</span>
      <span className="text-[12px] text-sc-secondary">▸ {label}</span>
    </div>
  )
}

function TreeFileItem({
  name,
  active,
  dir,
  onOpen,
}: {
  name: string
  active?: boolean
  dir?: boolean
  onOpen: () => void
}) {
  return (
    <div
      className={`flex items-center gap-1 h-[22px] px-2 rounded cursor-pointer ${
        active ? 'sc-selected text-sc-text' : 'text-sc-secondary hover:bg-sc-hover'
      }`}
      onClick={onOpen}
      title={name}
    >
      <span className="w-3" />
      <span className={active ? 'text-sc-info' : 'text-sc-muted'}>{dir ? '▸' : '·'}</span>
      <span className="text-[12px] truncate">{name}</span>
    </div>
  )
}

export function FileTree() {
  const [project, setProject] = useState('')
  const [files, setFiles] = useState<TreeFile[]>([])
  const [open, setOpen] = useState(true)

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
    window.dispatchEvent(new CustomEvent('open-file', { detail: { name: f.name, path: f.path } }))
  }

  const regular = files.filter((f) => !f.dir)
  const dirs = files.filter((f) => f.dir)

  return (
    <div className="flex-1 overflow-auto py-1">
      <div className="text-[11px] text-sc-muted px-2 pb-1">{project || '…'}</div>
      <TreeDir label=".speccode" open={open} onToggle={() => setOpen(!open)} />
      {open && (
        <div className="pl-3">
          <TreeDir label=".architecture" open={open} onToggle={() => setOpen(!open)} />
          <div className="pl-3">
            {regular.map((f) => (
              <TreeFileItem
                key={f.path}
                name={f.name}
                active={f.name === 'architecture.yaml'}
                onOpen={() => openFile(f)}
              />
            ))}
            {dirs.map((d) => (
              <TreeFileItem key={d.path} name={d.name} dir onOpen={() => openFile(d)} />
            ))}
          </div>
        </div>
      )}
    </div>
  )
}
