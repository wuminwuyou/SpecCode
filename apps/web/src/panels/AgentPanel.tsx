// 右侧 Agent 面板（设计稿 §22-§29）——Agent 事件流可视化（Cursor/CC 桌面端式，V1 事件回放）
// 输入任务 → POST /api/harness/run → 渲染事件流（教/查询/计划/拦/豁免/写/完成）

import { useState } from 'react'
import { streamHarness, hasActiveProject, type HarnessEvent, type HarnessRunResult } from '../api'

export function AgentPanel({
  width,
  onResize,
}: {
  width: number
  onResize: (w: number) => void
}) {
  const [task, setTask] = useState('')
  const [running, setRunning] = useState(false)
  const [events, setEvents] = useState<HarnessEvent[]>([])
  const [result, setResult] = useState<HarnessRunResult | null>(null)
  const [error, setError] = useState<string | null>(null)

  const startDrag = (e: React.MouseEvent) => {
    e.preventDefault()
    const startX = e.clientX
    const startW = width
    const onMove = (ev: MouseEvent) => {
      onResize(Math.min(520, Math.max(280, startW - (ev.clientX - startX))))
    }
    const onUp = () => {
      window.removeEventListener('mousemove', onMove)
      window.removeEventListener('mouseup', onUp)
    }
    window.addEventListener('mousemove', onMove)
    window.addEventListener('mouseup', onUp)
  }

  const run = async () => {
    if (!task.trim() || running) return
    setRunning(true)
    setError(null)
    setResult(null)
    setEvents([])
    try {
      // A2 事件流：每个事件到达即追加（实时可视化）
      const res = await streamHarness(task.trim(), (ev) => {
        setEvents((prev) => [...prev, ev])
      })
      setResult(res)
    } catch (e) {
      setError(String(e))
    } finally {
      setRunning(false)
    }
  }

  return (
    <div
      className="bg-sc-panel border-l border-sc-border flex flex-col relative flex-shrink-0"
      style={{ width, minWidth: 280, maxWidth: 520 }}
    >
      {/* Header */}
      <div className="h-[42px] flex items-center justify-between px-3 text-[13px] font-semibold flex-shrink-0 border-b border-sc-border">
        <span>Agent 对话</span>
        <span className="flex gap-2 text-sc-muted text-xs">
          <span>↻</span>
          <span>···</span>
          <span>×</span>
        </span>
      </div>

      {/* 状态条 */}
      {(running || result || error) && (
        <div className="px-3 py-2 border-b border-sc-border text-[11px] flex items-center gap-2">
          {running && (
            <span className="flex items-center gap-1.5 text-sc-primary">
              <span className="w-1.5 h-1.5 rounded-full bg-sc-primary animate-pulse" />
              运行中…（真实 LLM ~30-60s）
            </span>
          )}
          {result && (
            <span className="text-sc-muted">
              完成 · {result.summary.turns}轮 · 拦{result.summary.blocked} · 写
              {result.summary.written} · 豁免{result.summary.exempt_count} ·{' '}
              {(result.summary.elapsed_ms / 1000).toFixed(0)}s
              {result.summary.token_total !== undefined && (
                <>
                  {' · '}⧗ {result.summary.token_in}in/{result.summary.token_out}out
                  {' · '}
                  <span className="text-sc-secondary font-medium">
                    {result.summary.token_total} tok
                  </span>
                </>
              )}
            </span>
          )}
          {error && <span className="text-red-400">失败：{error}</span>}
        </div>
      )}

      {/* 事件流（A2 实时追加） */}
      <div className="flex-1 overflow-auto p-3 space-y-3">
        {events.map((ev, i) => (
          <EventCard key={i} ev={ev} />
        ))}
        {events.length === 0 && !running && !error && (
          <>
            <div className="flex items-center gap-1.5 text-xs text-sc-text">
              <span className="w-1.5 h-1.5 rounded-full bg-sc-primary" />
              SpecCode Agent
            </div>
            {hasActiveProject() ? (
              <div className="text-xs text-sc-muted leading-relaxed">
                输入任务，点击运行——Agent 使用当前打开项目的规约库（.speccode/library.db，与中间栏同一源），
                事件流（教/查询/计划/拦/豁免/写）将在这里实时渲染。
              </div>
            ) : (
              <div className="text-xs text-sc-muted leading-relaxed">
                尚未打开项目。先点击顶部「📂 打开文件夹」选择含 .speccode 规约库的项目，Agent 将按该项目的规约治理。
              </div>
            )}
          </>
        )}
      </div>

      {/* 输入 */}
      <div className="m-3 bg-sc-elevated border border-sc-border rounded-[6px] focus-within:border-sc-primary flex-shrink-0">
        <textarea
          className="w-full bg-transparent text-xs text-sc-text p-2 resize-none outline-none placeholder:text-sc-muted"
          rows={3}
          value={task}
          onChange={(e) => setTask(e.target.value)}
          placeholder="输入任务，如：新增充电与散热约束的校验逻辑…"
        />
        <div className="flex items-center justify-between px-2 pb-2 text-[11px] text-sc-muted">
          <span>@ 引用 · / 命令</span>
          <button
            className="px-2 py-0.5 rounded bg-sc-primary text-white disabled:opacity-40"
            onClick={run}
            disabled={running || !task.trim()}
          >
            ▶ 运行
          </button>
        </div>
      </div>

      {/* 拖拽条 */}
      <div
        className="absolute -left-[2px] top-0 bottom-0 w-1 cursor-col-resize hover:bg-sc-primary/40"
        onMouseDown={startDrag}
      />
    </div>
  )
}

function EventCard({ ev }: { ev: HarnessEvent }) {
  const t = ev.type
  switch (t) {
    case 'teach':
      return <TeachCard ev={ev} />
    case 'query':
      return <QueryCard ev={ev} />
    case 'read':
      return <ReadCard ev={ev} />
    case 'plan':
      return <Card kind="plan" title="计划" body={ev.content as string} />
    case 'plan_block':
      return <Card kind="block" title="计划门禁 · 拦" body={ev.feedback as string} />
    case 'block':
      return <BlockCard ev={ev} />
    case 'exempt':
      return (
        <Card
          kind={ev.approved ? 'ok' : 'block'}
          title={`豁免 · ${ev.approved ? '批准' : '拒绝'}`}
          body={`${ev.path}（${ev.reason}）`}
        />
      )
    case 'write':
      return (
        <Card
          kind="ok"
          title="写文件"
          body={`${ev.path}${(ev.violations as unknown[])?.length ? ` · 违规 ${(ev.violations as unknown[]).length}` : ''}`}
        />
      )
    case 'answer':
      return <AnswerCard ev={ev} />
    case 'done':
      return <LongCard kind="ok" title="完成" body={ev.summary as string} />
    default:
      return <Card kind="muted" title={t} body={JSON.stringify(ev).slice(0, 120)} />
  }
}

function TeachCard({ ev }: { ev: HarnessEvent }) {
  const specs = (ev.specs as string[]) || []
  return (
    <div className="border border-sc-border rounded p-2">
      <div className="text-[11px] text-sc-secondary mb-1 font-medium">教 · 规约注入</div>
      <div className="space-y-0.5">
        {specs.map((s, i) => (
          <div key={i} className="text-[11px] text-sc-muted truncate" title={s}>
            {s}
          </div>
        ))}
      </div>
    </div>
  )
}

function QueryCard({ ev }: { ev: HarnessEvent }) {
  const cards = (ev.cards as string[]) || []
  return (
    <div className="border border-sc-border rounded p-2">
      <div className="text-[11px] text-sc-muted mb-1">
        查询 <span className="text-sc-text">「{ev.query as string}」</span> · 命中 {ev.hits as number}
      </div>
      <div className="space-y-0.5">
        {cards.map((c, i) => (
          <div key={i} className="text-[11px] text-sc-muted truncate" title={c}>
            {c}
          </div>
        ))}
      </div>
    </div>
  )
}

function ReadCard({ ev }: { ev: HarnessEvent }) {
  const body = ev.body as string
  return (
    <div className="border border-sc-border rounded p-2">
      <div className="text-[11px] text-sc-secondary font-medium mb-1">
        核读 <span className="text-sc-text">{ev.id as string}</span> · {body.length} 字符
      </div>
      <div className="text-[11px] text-sc-muted whitespace-pre-wrap break-words line-clamp-3">
        {body}
      </div>
    </div>
  )
}

function AnswerCard({ ev }: { ev: HarnessEvent }) {
  const content = ev.content as string
  return (
    <div className="border border-sc-primary/30 bg-sc-primary/5 rounded p-2.5">
      <div className="text-[11px] text-sc-primary font-medium mb-1.5">✓ 回答</div>
      <div className="text-[12px] text-sc-text leading-relaxed whitespace-pre-wrap break-words">
        {content}
      </div>
    </div>
  )
}

function BlockCard({ ev }: { ev: HarnessEvent }) {
  const vs = (ev.violations as Array<{ rule_id: string; from: string; to: string; message: string }>) || []
  return (
    <div className="border border-red-500/40 bg-red-500/5 rounded p-2">
      <div className="text-[11px] text-red-400 font-medium mb-1">🚫 拦截 · {ev.path as string}</div>
      {vs.map((v, i) => (
        <div key={i} className="text-[11px] text-sc-text">
          <span className="text-red-400">{v.rule_id}</span> {v.from}→{v.to} · {v.message}
        </div>
      ))}
      <div className="text-[11px] text-sc-muted mt-1">
        允许：调整写入，或 <span className="text-sc-secondary">请求豁免（tool:exempt）</span>
      </div>
    </div>
  )
}

function LongCard({
  kind,
  title,
  body,
}: {
  kind: 'ok' | 'block' | 'plan' | 'muted'
  title: string
  body: string
}) {
  const icon =
    kind === 'ok' ? '✓' : kind === 'block' ? '✕' : kind === 'plan' ? '▸' : '·'
  const color =
    kind === 'ok' ? 'text-green-400' : kind === 'block' ? 'text-red-400' : 'text-sc-secondary'
  return (
    <div className="border border-sc-border rounded p-2">
      <div className={`text-[11px] font-medium mb-0.5 ${color}`}>
        {icon} {title}
      </div>
      {/* 长回答：不截断，可滚动 */}
      <div className="text-[11px] text-sc-text break-words whitespace-pre-wrap max-h-64 overflow-y-auto">
        {body}
      </div>
    </div>
  )
}

function Card({
  kind,
  title,
  body,
}: {
  kind: 'ok' | 'block' | 'plan' | 'muted'
  title: string
  body: string
}) {
  const icon =
    kind === 'ok' ? '✓' : kind === 'block' ? '✕' : kind === 'plan' ? '▸' : '·'
  const color =
    kind === 'ok' ? 'text-green-400' : kind === 'block' ? 'text-red-400' : 'text-sc-secondary'
  return (
    <div className="border border-sc-border rounded p-2">
      <div className={`text-[11px] font-medium mb-0.5 ${color}`}>
        {icon} {title}
      </div>
      <div className="text-[11px] text-sc-text break-words whitespace-pre-wrap line-clamp-4">
        {body}
      </div>
    </div>
  )
}
