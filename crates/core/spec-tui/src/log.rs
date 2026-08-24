//! TUI 会话日志：所有输出（用户输入/事件/流式/报告）同时写入磁盘文件。
//!
//! 作用：alt-screen（fullscreen）模式下终端无 scrollback，长输出无法在终端内
//! 选中复制；本日志作为「可复制副本」，TUI 里看到什么，log 里就有什么。

use std::fs::{File, OpenOptions};
use std::io::{BufWriter, Write};
use std::path::{PathBuf};
use std::sync::{Arc, Mutex};

/// 会话日志句柄（Clone 共享；写入在 ftui 主线程，锁仅为防误用）。
#[derive(Clone)]
pub struct TuiLog {
    inner: Arc<Mutex<BufWriter<File>>>,
    pub path: PathBuf,
}

impl TuiLog {
    /// 打开（追加）或创建日志文件；自动建父目录。
    pub fn new(path: impl Into<PathBuf>) -> std::io::Result<Self> {
        let path = path.into();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let file = OpenOptions::new().create(true).append(true).open(&path)?;
        Ok(Self {
            inner: Arc::new(Mutex::new(BufWriter::new(file))),
            path,
        })
    }

    /// 写一行带时间戳的日志并落盘（每条即 flush，会话结束进程退出不丢）。
    pub fn write_line(&self, line: &str) {
        let mut w = self.inner.lock().unwrap();
        let _ = writeln!(w, "[{}] {}", stamp(), line);
        let _ = w.flush();
    }

    /// 会话分隔头（每次 run_tui 一条，区分多轮对话的多个 run）。
    pub fn session_separator(&self) {
        self.write_line(&format!(
            "===== spec-tui session start (pid {}) =====",
            std::process::id()
        ));
    }
}

/// UTC 时间戳 `YYYY-MM-DD HH:MM:SS`（civil_from_days，Howard Hinnant 算法，零依赖）。
fn stamp() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = (secs / 86_400) as i64;
    let sod = secs % 86_400;
    let (hh, mm, ss) = (sod / 3_600, (sod % 3_600) / 60, sod % 60);
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u64;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u64;
    let y = if m <= 2 { y + 1 } else { y } as u64;
    format!("{y:04}-{m:02}-{d:02} {hh:02}:{mm:02}:{ss:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stamp_shape() {
        let s = stamp();
        assert_eq!(s.len(), 19, "YYYY-MM-DD HH:MM:SS");
        assert!(s.as_bytes()[4] == b'-' && s.as_bytes()[13] == b':');
    }

    #[test]
    fn write_and_reopen() {
        let dir = std::env::temp_dir().join("spec-tui-log-test");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("t.log");
        let _ = std::fs::remove_file(&path);
        let log = TuiLog::new(&path).unwrap();
        log.write_line("hello");
        log.write_line("world");
        drop(log);
        let content = std::fs::read_to_string(&path).unwrap();
        assert!(content.contains("hello"));
        assert!(content.contains("world"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
