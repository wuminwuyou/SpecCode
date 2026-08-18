// Monaco YAML 规约编辑器（M3 双编辑：加载/编辑/保存 + hash 冲突）
// 保存成功 → dispatch 'spec-saved'（画布/规则面板刷新）；项目切换 → 重新加载

import { useCallback, useEffect, useRef, useState } from 'react'
import MonacoEditor from '@monaco-editor/react'
import { fetchSpec, saveSpec } from '../api'

export function Editor() {
  const [yaml, setYaml] = useState('')
  const [hash, setHash] = useState('')
  const [dirty, setDirty] = useState(false)
  const [conflict, setConflict] = useState(false)
  const [status, setStatus] = useState('加载中…')
  const loading = useRef(false)

  const load = useCallback(async () => {
    loading.current = true
    try {
      const spec = await fetchSpec()
      setYaml(spec.yaml)
      setHash(spec.hash)
      setDirty(false)
      setConflict(false)
      setStatus('已加载')
    } catch {
      setStatus('离线')
    } finally {
      loading.current = false
    }
  }, [])

  useEffect(() => {
    load()
    const onProjectChanged = () => load()
    const onOpenFile = () => load() // 资源管理器点击文件 → 加载当前规约（MVP：编辑 architecture.yaml）
    window.addEventListener('project-changed', onProjectChanged)
    window.addEventListener('open-file', onOpenFile)
    return () => {
      window.removeEventListener('project-changed', onProjectChanged)
      window.removeEventListener('open-file', onOpenFile)
    }
  }, [load])

  const handleSave = async (force = false) => {
    try {
      const res = await saveSpec(yaml, force ? undefined : hash)
      setHash(res.hash)
      setDirty(false)
      setConflict(false)
      setStatus('已保存 ✓')
      window.dispatchEvent(new Event('spec-saved'))
    } catch (e: unknown) {
      const err = e as { conflict?: boolean; message?: string }
      if (err?.conflict) {
        setConflict(true)
        setStatus('冲突：规约已被其他修改')
      } else {
        setStatus(`保存失败: ${err?.message ?? ''}`)
      }
    }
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
        }}
      >
        <span style={{ color: '#888', fontSize: 12 }}>architecture.yaml</span>
        {dirty && (
          <button onClick={() => handleSave(false)} style={{ padding: '2px 8px' }}>
            保存 (Ctrl+S)
          </button>
        )}
        {conflict && (
          <span style={{ color: '#f59e0b', fontSize: 12 }}>
            冲突：规约已被其他修改
            <button onClick={() => handleSave(true)} style={{ marginLeft: 8 }}>
              覆盖
            </button>
            <button onClick={load} style={{ marginLeft: 4 }}>
              重新加载
            </button>
          </span>
        )}
        <span style={{ color: '#888', fontSize: 12, marginLeft: 'auto' }}>{status}</span>
      </div>
      <div style={{ flex: 1 }}>
        <MonacoEditor
          height="100%"
          language="yaml"
          theme="vs-dark"
          value={yaml}
          onChange={(v) => {
            setYaml(v ?? '')
            if (!loading.current) {
              setDirty(true)
              setConflict(false)
            }
          }}
          options={{ minimap: { enabled: false }, wordWrap: 'on' }}
        />
      </div>
    </div>
  )
}
