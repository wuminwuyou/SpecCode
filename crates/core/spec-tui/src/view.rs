//! 渲染：模型状态 → 带 ANSI 颜色的文本字符串（charmed `view()` 返回 String，无 alt-screen）。
//! 终端自身处理 scrollback / 鼠标选中复制 / 滚轮；这里只做布局 + 滚动窗口 + 换行。

use crate::model::{Entry, SpecTuiModel, UiState};
use crate::palette::paint;

/// 无颜色行（正文默认色）。
const PLAIN: &str = "";

/// 一行渲染单元：文本 + ANSI 颜色前缀。
type Row = (String, &'static str);

/// 单字符显示宽度（CJK/全角 = 2，其余 = 1）。
fn char_width(c: char) -> usize {
    let cp = c as u32;
    let wide = (0x1100..=0x115f).contains(&cp)
        || (0x2e80..=0x303e).contains(&cp)
        || (0x3041..=0x33ff).contains(&cp)
        || (0x3400..=0x4dbf).contains(&cp)
        || (0x4e00..=0x9fff).contains(&cp)
        || (0xa000..=0xa4cf).contains(&cp)
        || (0xac00..=0xd7a3).contains(&cp)
        || (0xf900..=0xfaff).contains(&cp)
        || (0xfe30..=0xfe4f).contains(&cp)
        || (0xff00..=0xff60).contains(&cp)
        || (0xffe0..=0xffe6).contains(&cp)
        || (0x1f000..=0x1faff).contains(&cp); // emoji
    if wide {
        2
    } else if c == '\t' {
        4
    } else {
        1
    }
}

/// 字符串显示宽度（CJK 双宽计入）。
fn display_width(s: &str) -> usize {
    s.chars().map(char_width).sum()
}

/// 按显示宽度换行（CJK 双宽；断点不吞空格，与旧 WordChar 行为近似）。
fn wrap_text(text: &str, width: usize) -> Vec<String> {
    if width == 0 {
        return vec![text.to_string()];
    }
    let mut out = Vec::new();
    let mut line = String::new();
    let mut line_w = 0usize;
    for c in text.chars() {
        if c == '\n' {
            out.push(std::mem::take(&mut line));
            line_w = 0;
            continue;
        }
        let w = char_width(c);
        if line_w + w > width && !line.is_empty() {
            out.push(std::mem::take(&mut line));
            line_w = 0;
        }
        line.push(c);
        line_w += w;
    }
    if !line.is_empty() || out.is_empty() {
        out.push(line);
    }
    out
}

/// 按显示宽度截断（CJK 双宽；不产生半字符）。
fn truncate(s: &str, width: usize) -> String {
    if display_width(s) <= width {
        return s.to_string();
    }
    let mut out = String::new();
    let mut w = 0usize;
    for c in s.chars() {
        if w + char_width(c) > width {
            break;
        }
        out.push(c);
        w += char_width(c);
    }
    out
}

/// 右侧补空格到指定显示宽度（保证滚动条列对齐）。
fn pad(s: &str, width: usize) -> String {
    let w = display_width(s);
    if w >= width {
        return s.to_string();
    }
    let mut out = s.to_string();
    out.extend(std::iter::repeat(' ').take(width - w));
    out
}

/// 转录条目 → 未换行的 (文本, 颜色) 行；streaming 尾预览尾部 ~3000 字符
/// （防超大 streaming 每帧全量重 wrap 拖垮渲染）。
fn entry_rows(model: &SpecTuiModel) -> Vec<Row> {
    let p = model.palette;
    let mut out: Vec<Row> = Vec::new();
    for e in &model.entries {
        match e {
            Entry::User(t) => out.push((format!("User: {t}"), p.accent)),
            Entry::Assistant(t) => {
                out.push(("Agent:".to_string(), p.accent));
                for line in t.lines() {
                    out.push((line.to_string(), p.accent));
                }
            }
            Entry::System(t) => {
                for line in t.lines() {
                    out.push((line.to_string(), p.muted));
                }
            }
            Entry::Read { id, body } => {
                out.push((format!("📄 核读 {id}"), p.accent));
                let preview: String = body.chars().take(200).collect();
                for line in preview.lines() {
                    out.push((line.to_string(), p.muted));
                }
            }
            Entry::Block { path, feedback } => {
                out.push((format!("🚫 拦截 {path}"), p.error));
                for line in feedback.lines() {
                    out.push((line.to_string(), p.error));
                }
            }
            Entry::Plan { content } => {
                out.push(("▸ 计划".to_string(), p.accent));
                for line in content.lines() {
                    out.push((line.to_string(), PLAIN));
                }
            }
            Entry::Write { path, violations } => {
                let color = if *violations == 0 { p.accent } else { p.warning };
                let tag = if *violations == 0 {
                    format!("✓ 写 {path}")
                } else {
                    format!("✎ 写 {path} ({} 违规)", violations)
                };
                out.push((tag, color));
            }
            Entry::Exempt { path, approved, reason } => {
                let (mark, color) = if *approved {
                    ("✓ 豁免批准", p.accent)
                } else {
                    ("✕ 豁免拒绝", p.error)
                };
                out.push((format!("{mark} {path} · {reason}"), color));
            }
            Entry::Bash { command, output, exit_code } => {
                out.push((format!("❯ {command}"), p.accent));
                let preview: String = output.chars().take(500).collect();
                for line in preview.lines() {
                    out.push((line.to_string(), p.muted));
                }
                let exit_color = if *exit_code == 0 { p.accent } else { p.error };
                out.push((format!("exit {exit_code}"), exit_color));
            }
            Entry::Done(t) => {
                for line in t.lines() {
                    out.push((line.to_string(), p.accent));
                }
            }
            Entry::Error(t) => out.push((format!("✗ {t}"), p.error)),
        }
    }
    if !model.streaming.is_empty() {
        let shown: &str = if model.streaming.len() > 3000 {
            let start = model
                .streaming
                .char_indices()
                .rev()
                .nth(3000)
                .map(|(i, _)| i)
                .unwrap_or(0);
            &model.streaming[start..]
        } else {
            &model.streaming
        };
        for line in shown.lines() {
            out.push((line.to_string(), p.accent));
        }
    }
    out
}

/// 审批横幅行（置顶，醒目）。
fn approval_rows(model: &SpecTuiModel) -> Vec<Row> {
    let p = model.palette;
    let mut out = Vec::new();
    if let UiState::AskApproval { path, reason } = &model.state {
        out.push(("=== Architect approval required ===".to_string(), p.accent));
        out.push((format!("path:   {path}"), p.error));
        out.push((format!("reason: {reason}"), p.error));
        out.push(("y = approve · n / Esc = reject".to_string(), p.muted));
        out.push((String::new(), PLAIN));
    }
    out
}

/// 主渲染：整屏文本（charmed 每帧 Clear(All) 后写到 (0,0)，故 view 就是完整屏幕内容）。
pub fn render(model: &SpecTuiModel) -> String {
    let p = model.palette;
    let term_w = if model.term.0 > 0 {
        model.term.0 as usize
    } else {
        80
    };
    let term_h = if model.term.1 > 0 {
        model.term.1 as usize
    } else {
        24
    };
    let input_rows = if model.input_active { 2 } else { 0 };
    let body_h = term_h.saturating_sub(1 + 1 + input_rows + 1).max(1);
    let content_w = term_w.saturating_sub(1).max(1); // 留 1 列给滚动条

    // 审批态横幅置顶，其余为转录
    let mut rows: Vec<Row> = Vec::new();
    if matches!(model.state, UiState::AskApproval { .. }) {
        rows.extend(approval_rows(model));
    }
    rows.extend(entry_rows(model));

    // 换行到正文宽度（换行后行数才是滚动/滚动条的总行数）
    let mut wrapped: Vec<Row> = Vec::new();
    for (text, color) in rows {
        for line in wrap_text(&text, content_w) {
            wrapped.push((line, color));
        }
    }

    let total = wrapped.len();
    let max_scroll = total.saturating_sub(body_h);
    let scroll_from_tail = model.scroll_from_tail.min(max_scroll);
    let offset = max_scroll.saturating_sub(scroll_from_tail);
    let end = (offset + body_h).min(total);
    let visible = &wrapped[offset..end];

    // 滚动条拇指位置（顶=0，底=body_h-1）
    let thumb = if max_scroll > 0 && body_h > 0 {
        Some((offset as f64 * (body_h as f64 - 1.0) / max_scroll as f64) as usize)
    } else {
        None
    };

    let mut out: Vec<String> = Vec::with_capacity(visible.len() + 5);

    // header
    let header = format!(
        "spec-tui · t{} 拦{} 写{}",
        model.turns, model.blocked, model.written
    );
    out.push(paint(p.accent, &truncate(&header, term_w)));

    // body + 滚动条
    for (i, (text, color)) in visible.iter().enumerate() {
        let sb = match thumb {
            Some(t) if i == t => "█",
            Some(_) => "│",
            None => "",
        };
        let line = format!(
            "{}{}",
            pad(&truncate(text, content_w), content_w),
            sb
        );
        out.push(paint(color, &line));
    }

    // status（Working 显示旋转等待动画）
    let status = match &model.state {
        UiState::Idle => "ready · Enter 提交 · Ctrl+C 退出".to_string(),
        UiState::Working => {
            let spin = "⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏"
                .chars()
                .nth(model.spinner_frame % 10)
                .unwrap_or('⠋');
            format!("{spin} 正在生成… (Ctrl+C to quit)")
        }
        UiState::AskApproval { .. } => "architect approval required".to_string(),
    };
    out.push(paint(p.muted, &truncate(&status, term_w)));

    // input
    if model.input_active {
        out.push(paint(
            p.accent,
            &truncate(&format!("> {}{}", model.input_buf, "▌"), term_w),
        ));
        out.push(paint(p.muted, &truncate("Enter 提交 · Ctrl+C 退出", term_w)));
    }

    // footer（token）
    let footer = format!(
        "tok in {} · out {} · total {} · {}步",
        model.token_usage.prompt_tokens,
        model.token_usage.completion_tokens,
        model.token_usage.total_tokens,
        model.token_steps,
    );
    out.push(paint(p.muted, &truncate(&footer, term_w)));

    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_line_wraps_to_fit_width() {
        // 长单行（Agent 回答 / done summary）不应超出终端宽度
        let long = "已说明 SmartPose 项目技术路线：React Native + TypeScript 客户端，端侧 TFLite 推理（延迟<100ms、视频不出设备）；云端 Java 17 + Spring Boot 3.2 微服务。";
        let lines = wrap_text(long, 20);
        assert!(lines.len() > 1, "长行应被换行成多行");
        for l in &lines {
            assert!(
                display_width(l) <= 20,
                "每行宽度应 ≤ 20，实际 {}: {:?}",
                display_width(l),
                l
            );
        }
        // 拼接回原文（不丢内容；对比时去空格，因断点可能落在空格处）
        let joined: String = lines.concat().replace(' ', "");
        let expect: String = long.replace(' ', "");
        assert_eq!(joined, expect);
    }

    #[test]
    fn short_line_unchanged() {
        let lines = wrap_text("短行", 20);
        assert_eq!(lines, vec!["短行".to_string()]);
    }

    #[test]
    fn cjk_double_width_counts() {
        // 50 个 CJK 字 = 100 列，20 宽应换行；每行 ≤ 20 列
        let line = "一二三四五六七八九十一二三四五六七八九十一二三四五六七八九十一二三四五六七八九十一二三四五六七八九十";
        let lines = wrap_text(line, 20);
        assert!(lines.len() > 1);
        for l in &lines {
            assert!(display_width(l) <= 20, "CJK 行应 ≤ 20 列，实际 {}", display_width(l));
        }
        let joined: String = lines.concat();
        assert_eq!(joined, line);
    }

    #[test]
    fn truncate_respects_display_width() {
        let t = truncate("一二三四五", 6);
        assert_eq!(display_width(&t), 6);
        assert_eq!(t, "一二三");
    }
}
