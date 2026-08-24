//! 调色板（4 色，ANSI 24-bit 前景色前缀）。
//! charmed 渲染为纯文本字符串：每行文本包上 `{prefix}...\x1b[0m`。

/// SpecCode TUI 调色板：accent / muted / error / warning（各存 ANSI 前景色前缀）。
#[derive(Debug, Clone, Copy)]
pub struct FtuiPalette {
    pub accent: &'static str,
    pub muted: &'static str,
    pub error: &'static str,
    pub warning: &'static str,
}

impl Default for FtuiPalette {
    fn default() -> Self {
        Self {
            accent: "\x1b[38;2;97;175;239m",   // 蓝
            muted: "\x1b[38;2;130;137;151m",   // 灰
            error: "\x1b[38;2;220;80;80m",     // 红
            warning: "\x1b[38;2;229;192;123m", // 黄
        }
    }
}

/// 用颜色前缀包一行文本（含 reset）。
pub fn paint(color: &'static str, text: &str) -> String {
    format!("{color}{text}\x1b[0m")
}
