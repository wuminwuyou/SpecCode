//! 终端设置辅助（Windows console mode）。
//!
//! 根因（对照 pi_agent_rust 调研结论，见 §3.5/§4）：crossterm `enable_raw_mode()`
//! 在 Windows 只清 `LINE_INPUT|ECHO_INPUT|PROCESSED_INPUT` 三个位，**保留
//! QuickEdit**——但若用户 conhost 原本未开 QuickEdit（或处于 raw-mode + alt screen
//! 下未启用扩展标志），鼠标点击拖选复制就不可用（无 `ENABLE_MOUSE_INPUT` 时选中
//! 完全由 QuickEdit 决定）。
//!
//! 修复：在 ftui 会话启动前强制 OR 进 `ENABLE_EXTENDED_FLAGS | ENABLE_QUICK_EDIT_MODE`，
//! 恢复经典 conhost 的点击拖选复制。Windows Terminal 走自身前端（无此 flag 也能选中），
//! 此调用对 WT 无害。键盘输入不受影响（两 flag 仅影响鼠标）。

#[cfg(windows)]
pub fn restore_quick_edit() {
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::System::Console::{
        GetConsoleMode, GetStdHandle, SetConsoleMode, ENABLE_EXTENDED_FLAGS,
        ENABLE_QUICK_EDIT_MODE, STD_INPUT_HANDLE,
    };
    unsafe {
        let handle = GetStdHandle(STD_INPUT_HANDLE);
        if handle.is_null() || handle == INVALID_HANDLE_VALUE {
            return;
        }
        let mut mode: u32 = 0;
        if GetConsoleMode(handle, &mut mode) != 0 {
            let _ = SetConsoleMode(handle, mode | ENABLE_EXTENDED_FLAGS | ENABLE_QUICK_EDIT_MODE);
        }
    }
}

#[cfg(not(windows))]
pub fn restore_quick_edit() {}
