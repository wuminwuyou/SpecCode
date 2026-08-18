// 规则编辑侧边栏（M3 C 决策，右侧可折叠）
// DENY 违规 + LOCAL ALLOW 豁免候选 + 已豁免列表；候选 → 填 reason 豁免（写 exemptions.yaml）

import { useCallback, useEffect, useState } from 'react'
import {
  fetchCheck,
  fetchExemptions,
  saveExemptions,
  CheckResult,
  Exemption,
  AllowCandidate,
} from '../api'

export function RulesPanel() {
  const [check, setCheck] = useState<CheckResult | null>(null)
  const [exemptions, setExemptions] = useState<Exemption[]>([])
  const [exempting, setExempting] = useState<string | null>(null) // 正在豁免的候选 rule_id
  const [reason, setReason] = useState('')

  const load = useCallback(async () => {
    try {
      const [c, e] = await Promise.all([fetchCheck(), fetchExemptions()])
      setCheck(c)
      setExemptions(e.exemptions)
    } catch {
      // offline
    }
  }, [])

  useEffect(() => {
    load()
    const onReload = () => load()
    window.addEventListener('project-changed', onReload)
    window.addEventListener('spec-saved', onReload)
    return () => {
      window.removeEventListener('project-changed', onReload)
      window.removeEventListener('spec-saved', onReload)
    }
  }, [load])

  const exempt = async (c: AllowCandidate) => {
    if (!reason.trim()) return
    const next: Exemption[] = [
      ...exemptions,
      { id: `e-${exemptions.length + 1}`, from: c.from, to: c.to, reason: reason.trim() },
    ]
    try {
      await saveExemptions(next)
      setExemptions(next)
      setExempting(null)
      setReason('')
      await load() // 刷新 check（违规可能减少）
      window.dispatchEvent(new Event('spec-saved'))
    } catch {
      // 保存失败
    }
  }

  const candidates = check?.allow_candidates ?? []

  return (
    <div style={{ padding: 8, overflow: 'auto', height: '100%' }}>
      <h4 style={{ margin: '0 0 8px' }}>规则 (Rules)</h4>
      <div style={{ color: '#888', fontSize: 12, marginBottom: 8 }}>
        违规 {check?.new_count ?? 0} · 候选 {candidates.length} · 已豁免 {exemptions.length}
      </div>

      <div style={{ color: '#ccc', fontSize: 12, marginBottom: 4 }}>ALLOW 豁免候选 → 裁决</div>
      {candidates.map((c) => (
        <div
          key={c.rule_id}
          style={{ padding: '4px 0', borderBottom: '1px solid #2a2a2a', display: 'flex', alignItems: 'center', gap: 6 }}
        >
          <span style={{ fontSize: 12 }}>
            {c.rule_id} {c.from}→{c.to}
          </span>
          {exempting === c.rule_id ? (
            <span style={{ display: 'flex', gap: 4, alignItems: 'center', marginLeft: 'auto' }}>
              <input
                value={reason}
                onChange={(e) => setReason(e.target.value)}
                placeholder="豁免理由"
                style={{ width: 100, fontSize: 12 }}
              />
              <button onClick={() => exempt(c)} style={{ fontSize: 12 }}>
                确认豁免
              </button>
              <button onClick={() => setExempting(null)} style={{ fontSize: 12 }}>
                取消
              </button>
            </span>
          ) : (
            <button onClick={() => setExempting(c.rule_id)} style={{ fontSize: 12, marginLeft: 'auto' }}>
              豁免
            </button>
          )}
        </div>
      ))}

      {exemptions.length > 0 && (
        <div style={{ marginTop: 12 }}>
          <div style={{ color: '#ccc', fontSize: 12, marginBottom: 4 }}>已豁免</div>
          {exemptions.map((e) => (
            <div key={e.id} style={{ fontSize: 12, color: '#888', padding: '2px 0' }}>
              {e.from}→{e.to} · {e.reason}
            </div>
          ))}
        </div>
      )}
    </div>
  )
}
