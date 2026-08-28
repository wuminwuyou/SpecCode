//! SpecTuiModel：charmed-bubbletea（Elm 架构）模型。持有全部状态：会话转录 entries +
//! 流式缓冲 streaming + 统计 + 输入缓冲 + 通道。事件循环由 charmed 驱动（消息队列式，
//! 根治 ftui immediate-mode 高负载冻结）。

use bubbletea::key::{KeyMsg, KeyType};
use bubbletea::{Cmd, Message, Model};
use spec_harness::Event;
use spec_llm::TokenUsage;
use std::sync::mpsc::Sender;
use std::time::Duration;

use crate::log::TuiLog;
use crate::msg::{SpecAgentMsg, SpecTuiMsg, UiCommand};
use crate::palette::FtuiPalette;

/// 终端状态。
#[derive(Debug, Clone, PartialEq)]
pub enum UiState {
    Idle,
    Working,
    AskApproval { path: String, reason: String },
}

/// 会话转录条目（渲染角色 + 卡片类型）。
#[derive(Debug, Clone)]
pub enum Entry {
    User(String),
    Assistant(String),
    System(String),                             // 教/查询/tool 注记
    Read { id: String, body: String },          // 核读卡片（醒目标识）
    Block { path: String, feedback: String },   // 拦截红卡
    Plan { content: String },                   // markdown 卡片
    Write { path: String, violations: usize },
    Bash { command: String, output: String, exit_code: i32 }, // shell 执行卡片
    Exempt { path: String, approved: bool, reason: String },
    Done(String),
    Error(String),
}

/// 主 Model。
pub struct SpecTuiModel {
    pub state: UiState,
    pub entries: Vec<Entry>,
    pub streaming: String,
    /// 疑似动作 JSON 的隐藏缓冲：流式期间不把原始 `{"tool":...}` 动作显示出来，
    /// 完整 JSON 到达后丢弃（事件卡片另行呈现），非 JSON 文本才进 visible streaming。
    pub json_pending: String,
    pub in_action_json: bool,
    /// 当前 streaming 是否来自 answer 动作的 content 提取（区分"已流式显示的答案" vs 散文）。
    streaming_is_answer: bool,
    pub turns: usize,
    pub blocked: usize,
    pub written: usize,
    pub token_usage: TokenUsage,
    pub token_steps: usize,
    /// 输入缓冲（charmed 无内置 TextArea，用 String 自己拼）。
    pub input_buf: String,
    pub term: (u16, u16),
    pub scroll_from_tail: usize,
    pub spinner_frame: usize,
    pub palette: FtuiPalette,
    pub pending_quit: bool,
    pub input_active: bool,
    /// 会话日志：所有输出同时落一份到磁盘（inline 无 scrollback 时取日志复制）。
    pub log: Option<TuiLog>,
    pub submit_tx: Option<Sender<UiCommand>>,
    pub approval_answer_tx: Option<Sender<bool>>,
}

impl SpecTuiModel {
    pub fn new() -> Self {
        Self {
            state: UiState::Idle,
            entries: Vec::new(),
            streaming: String::new(),
            json_pending: String::new(),
            in_action_json: false,
            streaming_is_answer: false,
            turns: 0,
            blocked: 0,
            written: 0,
            token_usage: TokenUsage::default(),
            token_steps: 0,
            input_buf: String::new(),
            term: (0, 0),
            scroll_from_tail: 0,
            spinner_frame: 0,
            palette: FtuiPalette::default(),
            pending_quit: false,
            input_active: true,
            log: None,
            submit_tx: None,
            approval_answer_tx: None,
        }
    }

    pub fn with_log_maybe(mut self, log: Option<TuiLog>) -> Self {
        self.log = log;
        self
    }

    pub fn with_submit_channel(mut self, tx: Sender<UiCommand>) -> Self {
        self.submit_tx = Some(tx);
        self
    }

    pub fn with_approval_answer_tx(mut self, tx: Sender<bool>) -> Self {
        self.approval_answer_tx = Some(tx);
        self
    }

    pub fn with_palette(mut self, palette: FtuiPalette) -> Self {
        self.palette = palette;
        self
    }

    pub fn with_initial_task(mut self, task: Option<String>) -> Self {
        if let Some(t) = task {
            self.submit(t);
        }
        self
    }

    /// 提交任务：发 driver + 进 Working 态。
    fn submit(&mut self, task: String) {
        if task.trim().is_empty() {
            return;
        }
        if let Some(tx) = &self.submit_tx {
            let _ = tx.send(UiCommand::Prompt(task));
        }
        self.state = UiState::Working;
        self.input_active = false;
        self.streaming = String::new();
        self.input_buf.clear();
    }

    /// 追加转录条目并同步写入日志（TUI 看到什么，log 就有什么）。
    fn push_entry(&mut self, e: Entry) {
        if let Some(log) = &self.log {
            log.write_line(&entry_to_text(&e));
        }
        self.entries.push(e);
    }

    /// 处理 harness 消息。
    fn handle_agent(&mut self, m: SpecAgentMsg) {
        match m {
            SpecAgentMsg::Delta(d) => self.handle_delta(&d),
            SpecAgentMsg::Event(ev) => self.handle_event(ev),
            SpecAgentMsg::ApprovalRequest { path, reason } => {
                self.state = UiState::AskApproval { path, reason };
            }
            SpecAgentMsg::Report(r) => {
                self.turns = r.turns;
                self.blocked = r.blocked;
                self.written = r.written;
                self.token_usage = r.token_total;
                self.token_steps = r.token_usage.len();
                self.state = UiState::Idle;
                self.input_active = true;
                // 单轮上下文窗口诊断（字符数 + UTF-8 KB + API prompt token + 缓存命中）——看窗口如何随轮次增长
                if let Some(log) = &self.log {
                    for (i, ctx_chars) in r.turn_context_chars.iter().enumerate() {
                        let u = r.token_usage.get(i);
                        let tok = u.map(|u| u.prompt_tokens).unwrap_or(0);
                        let hit = u.map(|u| u.cache_hit_tokens).unwrap_or(0);
                        let miss = u.map(|u| u.cache_miss_tokens).unwrap_or(0);
                        let rate = u.map(|u| u.hit_rate()).unwrap_or(0.0);
                        let bytes = r.turn_context_bytes.get(i).copied().unwrap_or(0);
                        log.write_line(&format!(
                            "[ctx] turn {} · {} chars · {:.1} KB · {} prompt-tok · cache hit {} / miss {} ({:.1}%)",
                            i + 1,
                            ctx_chars,
                            bytes as f64 / 1024.0,
                            tok,
                            hit,
                            miss,
                            rate * 100.0
                        ));
                    }
                }
                // 摘要入转录（含缓存命中率，DeepSeek 前缀缓存测量）
                let summary = format!(
                    "完成 · {}轮 · 拦{} · 写{} · 豁免{} · 输入{}输出{} total {} tok · 缓存命中率 {:.1}%",
                    r.turns, r.blocked, r.written, r.exempt_count,
                    r.token_total.prompt_tokens, r.token_total.completion_tokens, r.token_total.total_tokens,
                    r.token_total.hit_rate() * 100.0,
                );
                self.push_entry(Entry::System(summary));
            }
        }
    }

    /// 流式 delta 处理：抑制动作 JSON（`{"tool":...}`）进入可见 streaming，但
    /// **answer 动作的 content 字段实时提取显示**（CC 式逐字，避免用户以为卡死）。
    fn handle_delta(&mut self, d: &str) {
        if !self.in_action_json {
            if d.trim_start().starts_with('{') {
                self.in_action_json = true;
                self.json_pending.push_str(d);
                self.after_json_update();
                return;
            }
            self.streaming.push_str(&sanitize_text(d));
            self.streaming_is_answer = false; // 散文流式
            return;
        }
        self.json_pending.push_str(d);
        self.after_json_update();
    }

    /// JSON 动作缓冲更新后：若是 answer 动作，实时提取 content 到 streaming；
    /// 再判定动作是否完成（完整 JSON 丢弃 / 误判转可见）。
    fn after_json_update(&mut self) {
        if let Some(content) = self.streamed_answer_content() {
            self.streaming = content; // 替换为当前已到达的 content（随流式生长）
            self.streaming_is_answer = true;
        }
        self.try_finish_action_json();
    }

    /// 提取 answer 动作 content 字段的当前值（JSON 转义还原），用于流式显示。
    fn streamed_answer_content(&self) -> Option<String> {
        let p = &self.json_pending;
        if !p.contains("\"tool\":\"answer\"") {
            return None;
        }
        let key = "\"content\":";
        let idx = p.find(key)?;
        let after = &p[idx + key.len()..];
        let after = after.strip_prefix('"').unwrap_or(after);
        let mut raw = after;
        if let Some(r) = raw.strip_suffix("\"}") {
            raw = r;
        }
        if raw.is_empty() {
            return None;
        }
        Some(unescape_json(raw))
    }

    /// 隐藏缓冲聚合后判定：完整 JSON 动作 → 丢弃；合法非动作 JSON → 转可见；
    /// 长缓冲：含 "tool" 的动作 JSON（如长 answer 未闭合）继续抑制，不显示半截 JSON；
    /// 不含 "tool" 的误判散文才转可见。性能关键：只有缓冲以 `}` 结尾才做 from_str。
    fn try_finish_action_json(&mut self) {
        let trimmed = self.json_pending.trim();
        if trimmed.starts_with('{') && trimmed.ends_with('}') {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(trimmed) {
                self.in_action_json = false;
                if v.get("tool").is_some() {
                    self.json_pending.clear(); // 动作 JSON：丢弃
                } else {
                    let t = std::mem::take(&mut self.json_pending); // 合法非动作 JSON 文本
                    self.streaming.push_str(&sanitize_text(&t));
                }
                return;
            }
        }
        // 长缓冲仍非完整 JSON：动作 JSON（含 "tool"）继续抑制；非动作误判才转可见
        if self.json_pending.len() > 8192 && !self.json_pending.contains("\"tool\"") {
            let t = std::mem::take(&mut self.json_pending);
            self.in_action_json = false;
            self.streaming.push_str(&sanitize_text(&t));
        }
    }

    /// 事件到达时清掉未完成的动作 JSON 缓冲（该轮流式已结束）。
    fn reset_action_json(&mut self) {
        self.json_pending.clear();
        self.in_action_json = false;
    }

    /// 结构化事件 → 转录条目（流式缓冲先 flush）。
    fn handle_event(&mut self, ev: Event) {
        // 本轮流式已结束：丢弃未完成的动作 JSON 隐藏缓冲
        self.reset_action_json();
        // 助手文本类事件：先把进行中的 streaming flush 成 Assistant 条目
        // （answer 已实时流式显示，flush 保存它；一次性到达的 answer 在 match 里补推）
        let flush = matches!(
            ev,
            Event::Plan { .. } | Event::Answer { .. } | Event::Done { .. } | Event::Block { .. }
        );
        let had_streaming = !self.streaming.is_empty();
        let was_answer_stream = self.streaming_is_answer; // 流式是否就是 answer content（JSON 实时提取）
        let flushed: Option<String> = if flush && had_streaming {
            let text = std::mem::take(&mut self.streaming);
            self.streaming_is_answer = false; // streaming 已清空
            self.push_entry(Entry::Assistant(text.clone()));
            Some(text)
        } else {
            None
        };
        match ev {
            Event::Teach { query, specs } => {
                let mut s = format!("📖 教 · {query}");
                for spec in specs.iter().take(5) {
                    s.push_str(&format!("\n  {spec}"));
                }
                self.push_entry(Entry::System(s));
            }
            Event::Query { query, hits, cards } => {
                let mut s = format!("🔍 查询「{query}」· 命中 {hits}");
                for c in cards.iter().take(5) {
                    s.push_str(&format!("\n  {c}"));
                }
                self.push_entry(Entry::System(s));
            }
            Event::Read { id, body } => {
                self.push_entry(Entry::Read { id, body });
            }
            Event::PlanBlock { feedback } => {
                self.push_entry(Entry::Block {
                    path: String::new(),
                    feedback,
                });
            }
            Event::Plan { content } => {
                self.push_entry(Entry::Plan { content });
            }
            Event::Block { path, violations, feedback } => {
                let n = violations.len();
                self.push_entry(Entry::Block {
                    path: path.clone(),
                    feedback: if n > 0 {
                        format!("{} ({} violations)\n{}", path, n, feedback)
                    } else {
                        feedback
                    },
                });
            }
            Event::Exempt { path, approved, reason } => {
                self.push_entry(Entry::Exempt { path, approved, reason });
            }
            Event::Write { path, violations } => {
                self.push_entry(Entry::Write {
                    path,
                    violations: violations.len(),
                });
            }
            Event::Bash { command, output, exit_code } => {
                self.push_entry(Entry::Bash {
                    command,
                    output,
                    exit_code,
                });
            }
            Event::Answer { content } => {
                // 答案已实时流式显示（JSON answer 实时提取，或散文直出且与答案内容一致）→ flush 已保存，不重复；
                // 一次性到达（流式空）或散文 preamble 后接独立 answer → 补推权威答案内容
                let already_shown = matches!(&flushed, Some(t) if was_answer_stream || t.trim() == content.trim());
                if !already_shown {
                    self.push_entry(Entry::Assistant(content));
                }
            }
            Event::Done { summary } => {
                self.push_entry(Entry::Done(summary));
            }
        }
    }

    /// 键盘事件处理（charmed KeyMsg）。
    fn handle_key(&mut self, key: &KeyMsg) {
        match key.key_type {
            KeyType::CtrlC => {
                // 退出前把未 flush 的流式尾巴也写进日志，避免中途退出丢输出
                if let Some(log) = &self.log {
                    if !self.streaming.is_empty() {
                        log.write_line(&format!("Agent:(中断) {}", self.streaming));
                    }
                }
                self.pending_quit = true;
            }
            // 审批模态：y/n/Esc 专属，其它键吞掉
            _ if matches!(self.state, UiState::AskApproval { .. }) => {
                match key.key_type {
                    KeyType::Runes if key.runes.iter().any(|c| *c == 'y' || *c == 'Y') => {
                        let _ = self.approval_answer_tx.as_ref().map(|t| t.send(true));
                        self.state = UiState::Working;
                    }
                    KeyType::Runes if key.runes.iter().any(|c| *c == 'n' || *c == 'N') => {
                        let _ = self.approval_answer_tx.as_ref().map(|t| t.send(false));
                        self.state = UiState::Working;
                    }
                    KeyType::Esc => {
                        let _ = self.approval_answer_tx.as_ref().map(|t| t.send(false));
                        self.state = UiState::Working;
                    }
                    _ => {}
                }
            }
            KeyType::Enter => {
                if self.input_active {
                    let text = self.input_buf.clone();
                    if !text.trim().is_empty() {
                        self.push_entry(Entry::User(text.clone()));
                        self.submit(text);
                    }
                }
            }
            KeyType::PgUp => {
                self.scroll_from_tail = self.scroll_from_tail.saturating_add(self.page_scroll());
            }
            KeyType::PgDown => {
                self.scroll_from_tail = self.scroll_from_tail.saturating_sub(self.page_scroll());
            }
            KeyType::Backspace => {
                if self.input_active {
                    self.input_buf.pop();
                }
            }
            KeyType::Runes => {
                if self.input_active {
                    self.input_buf.extend(key.runes.iter());
                }
            }
            _ => {}
        }
    }

    /// 单页滚动行数：约等于正文可视高度。
    fn page_scroll(&self) -> usize {
        (self.term.1 as usize).saturating_sub(5).max(8)
    }

    fn is_quit(&self) -> bool {
        self.pending_quit
    }

    /// 150ms 一次的重排 tick 命令（charmed `every` 只触发一次，由 Tick 处理器
    /// 重排下一次——标准 Elm 循环）。150ms≈6.7fps：spinner 够动但整屏重绘不频繁
    /// （charmed 渲染是 Clear(All)+全屏重写，tick 太快会高频闪烁）。
    pub(crate) fn tick_cmd() -> Option<Cmd> {
        Some(bubbletea::every(Duration::from_millis(150), |_| {
            Message::new(SpecTuiMsg::Tick)
        }))
    }
}

impl Model for SpecTuiModel {
    /// 启动命令：周期 tick 驱动 spinner 动画。
    fn init(&self) -> Option<Cmd> {
        Self::tick_cmd()
    }

    fn update(&mut self, msg: Message) -> Option<Cmd> {
        if let Some(key) = msg.downcast_ref::<KeyMsg>() {
            self.handle_key(key);
        } else if let Some(size) = msg.downcast_ref::<bubbletea::WindowSizeMsg>() {
            // 终端尺寸：view 换行宽度 / 滚动窗口高度 / 页滚动行数都依赖它
            self.term = (size.width, size.height);
        } else if let Some(tick) = msg.downcast::<SpecTuiMsg>() {
            // 消费式 downcast：SpecAgentMsg 不可 Clone（含 Report Box），直接持有
            match tick {
                SpecTuiMsg::Tick => {
                    self.spinner_frame = self.spinner_frame.wrapping_add(1); // 等待动画帧
                    return Self::tick_cmd(); // 重排下一 tick
                }
                SpecTuiMsg::Agent(m) => self.handle_agent(m),
                SpecTuiMsg::Key(_) => {}
            }
        }
        if self.is_quit() {
            return Some(bubbletea::quit());
        }
        None
    }

    /// 渲染为字符串（charmed 文本渲染；不进入 alt-screen → 终端处理 scrollback/选中/滚轮）。
    fn view(&self) -> String {
        crate::view::render(self)
    }
}

/// 简单文本清理（替代 ftui sanitize：去控制字符）。
fn sanitize_text(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() || *c == '\n' || *c == '\t')
        .collect()
}

/// JSON 字符串转义还原。
fn unescape_json(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('r') => out.push('\r'),
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// 条目 → 纯文本（写日志用）。
pub fn entry_to_text(e: &Entry) -> String {
    match e {
        Entry::User(t) => format!("User: {t}"),
        Entry::Assistant(t) => format!("Agent:\n{t}"),
        Entry::System(t) => t.clone(),
        Entry::Read { id, body } => format!("📄 核读 {id}\n{body}"),
        Entry::Block { path, feedback } => {
            if path.is_empty() {
                format!("🚫 拦截\n{feedback}")
            } else {
                format!("🚫 拦截 {path}\n{feedback}")
            }
        }
        Entry::Plan { content } => format!("▸ 计划\n{content}"),
        Entry::Write { path, violations } => {
            if *violations == 0 {
                format!("✓ 写 {path}")
            } else {
                format!("✎ 写 {path} ({} 违规)", violations)
            }
        }
        Entry::Bash { command, output, exit_code } => {
            format!("❯ {command}\n{output}\nexit {exit_code}")
        }
        Entry::Exempt { path, approved, reason } => {
            let mark = if *approved { "✓ 豁免批准" } else { "✕ 豁免拒绝" };
            format!("{mark} {path} · {reason}")
        }
        Entry::Done(t) => t.clone(),
        Entry::Error(t) => format!("✗ {t}"),
    }
}
