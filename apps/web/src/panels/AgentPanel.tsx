// 右侧 Agent 面板（设计稿 §22-§29）——Architecture-aware Development Agent
// Header + 对话内容（内容块/Markdown 结构）+ 底部输入框（@引用 / /命令）

export function AgentPanel({
  width,
  onResize,
}: {
  width: number
  onResize: (w: number) => void
}) {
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

  return (
    <div
      className="bg-sc-panel border-l border-sc-border flex flex-col relative flex-shrink-0"
      style={{ width, minWidth: 280, maxWidth: 520 }}
    >
      {/* Header（§23，42px） */}
      <div className="h-[42px] flex items-center justify-between px-3 text-[13px] font-semibold flex-shrink-0 border-b border-sc-border">
        <span>Agent 对话</span>
        <span className="flex gap-2 text-sc-muted text-xs">
          <span>↻</span>
          <span>···</span>
          <span>×</span>
        </span>
      </div>

      {/* 对话内容（§24-§26） */}
      <div className="flex-1 overflow-auto p-3 space-y-3">
        <div className="flex items-center gap-1.5 text-xs text-sc-text">
          <span className="w-1.5 h-1.5 rounded-full bg-sc-primary" />
          SpecCode Agent
        </div>
        <div className="text-xs text-sc-muted leading-relaxed">
          Agent 将在这里分析架构、执行任务、报告违规与豁免请求…
        </div>
        <div className="text-[11px] text-sc-muted border border-sc-border rounded p-2">
          <div className="text-sc-secondary mb-1">命令</div>
          <div className="font-mono">/analyze · /check · /fix · /architecture · /rules</div>
        </div>
      </div>

      {/* Input（§27，80~110px） */}
      <div className="m-3 bg-sc-elevated border border-sc-border rounded-[6px] focus-within:border-sc-primary flex-shrink-0">
        <textarea
          className="w-full bg-transparent text-xs text-sc-text p-2 resize-none outline-none placeholder:text-sc-muted"
          rows={3}
          placeholder="输入消息，或输入 / 使用快捷命令"
        />
        <div className="flex items-center justify-between px-2 pb-2 text-[11px] text-sc-muted">
          <span>@ 引用 · / 命令</span>
          <span>➤</span>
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
