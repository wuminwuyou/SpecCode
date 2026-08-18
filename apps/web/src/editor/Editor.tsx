// 通用文件编辑器（Monaco）——文件树点击任意文件 → 中间栏打开编辑
// 语言按扩展名映射（IDE 式语法高亮，非"简单打开文本"）；保存（Ctrl+S / 按钮）→ /api/file PUT
// base_hash 冲突检测；is_arch（architecture.yaml）保存成功 → dispatch 'spec-saved'（画布/规则刷新）

import { useCallback, useEffect, useRef, useState } from 'react'
import MonacoEditor from '@monaco-editor/react'
import { fetchFile, saveFile } from '../api'

export interface OpenedFile {
  path: string
  name: string
}

// 扩展名 → Monaco language（覆盖文件树常见类型；未命中 → plaintext）
const LANG: Record<string, string> = {
  ts: 'typescript',
  tsx: 'typescript',
  js: 'javascript',
  jsx: 'javascript',
  rs: 'rust',
  java: 'java',
  py: 'python',
  go: 'go',
  cs: 'csharp',
  yaml: 'yaml',
  yml: 'yaml',
  json: 'json',
  toml: 'ini',
  md: 'markdown',
  css: 'css',
  html: 'html',
  sh: 'shell',
  ps1: 'powershell',
}

function langOf(name: string): string {
  const ext = name.split('.').pop()?.toLowerCase() ?? ''
  return LANG[ext] ?? 'plaintext'
}

export function Editor({ file }: { file: OpenedFile | null }) {
  const [content, setContent] = useState('')
  const [hash, setHash] = useState('')
  const [isArch, setIsArch] = useState(false)
  const [dirty, setDirty] = useState(false)
  const [conflict, setConflict] = useState(false)
  const [status, setStatus] = useState('加载中…')
  const loading = useRef(false)
  const loadedContent = useRef('')
  const saveRef = useRef<(force?: boolean) => void>(() => {})

  const load = useCallback(async (f: OpenedFile) => {
    loading.current = true
    try {
      const d = await fetchFile(f.path)
      loadedContent.current = d.content
      setContent(d.content)
      setHash(d.hash)
      setIsArch(d.is_arch)
      setDirty(false)
      setConflict(false)
      setStatus('已加载')
    } catch {
      setStatus('读取失败')
    } finally {
      loading.current = false
    }
  }, [])

  useEffect(() => {
    if (file) load(file)
  }, [file, load])

  // 外部修改 architecture.yaml（画布 rename/delete/move 等）→ 若当前打开的是规约且无未保存修改，重新加载
  useEffect(() => {
    const onSpecSaved = () => {
      if (file && isArch && !dirty) load(file)
    }
    window.addEventListener('spec-saved', onSpecSaved)
    return () => window.removeEventListener('spec-saved', onSpecSaved)
  }, [file, isArch, dirty, load])

  const handleSave = useCallback(
    async (force = false) => {
      if (!file) return
      try {
        const res = await saveFile(content, force ? undefined : hash, file.path)
        setHash(res.hash)
        loadedContent.current = content
        setDirty(false)
        setConflict(false)
        setStatus('已保存 ✓')
        if (res.is_arch) window.dispatchEvent(new Event('spec-saved'))
      } catch (e: unknown) {
        const err = e as { conflict?: boolean; message?: string }
        if (err?.conflict) {
          setConflict(true)
          setStatus('冲突：文件已被其他修改')
        } else {
          setStatus(`保存失败: ${err?.message ?? ''}`)
        }
      }
    },
    [file, content, hash],
  )
  saveRef.current = handleSave

  if (!file) {
    return (
      <div className="h-full flex items-center justify-center text-sc-muted text-xs">
        从左侧文件树选择文件打开
      </div>
    )
  }

  return (
    <div style={{ height: '100%', display: 'flex', flexDirection: 'column' }}>
      <div
        style={{
          padding: '4px 8px',
          borderBottom: '1px solid #333',
          display: 'flex',
          gap: 8,
          alignItems: 'center',
          flexShrink: 0,
        }}
      >
        <span style={{ color: '#888', fontSize: 12 }}>{file.name}</span>
        {dirty && (
          <button
            onClick={() => handleSave(false)}
            style={{ padding: '2px 8px', cursor: 'pointer' }}
          >
            保存 (Ctrl+S)
          </button>
        )}
        {conflict && (
          <span style={{ color: '#f59e0b', fontSize: 12 }}>
            冲突：文件已被其他修改
            <button onClick={() => handleSave(true)} style={{ marginLeft: 8, cursor: 'pointer' }}>
              覆盖
            </button>
            <button onClick={() => file && load(file)} style={{ marginLeft: 4, cursor: 'pointer' }}>
              重新加载
            </button>
          </span>
        )}
        <span style={{ color: '#888', fontSize: 12, marginLeft: 'auto' }}>{status}</span>
      </div>
      <div style={{ flex: 1, minHeight: 0 }}>
        <MonacoEditor
          height="100%"
          language={langOf(file.name)}
          theme="vs-dark"
          value={content}
          onChange={(v) => {
            setContent(v ?? '')
            if (!loading.current && (v ?? '') !== loadedContent.current) {
              setDirty(true)
              setConflict(false)
            }
          }}
          onMount={(editor, monaco) => {
            editor.addCommand(monaco.KeyMod.CtrlCmd | monaco.KeyCode.KeyS, () =>
              saveRef.current(false),
            )
          }}
          options={{ minimap: { enabled: false }, wordWrap: 'on' }}
        />
      </div>
    </div>
  )
}
