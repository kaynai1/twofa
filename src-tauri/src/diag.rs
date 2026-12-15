//! 本地诊断日志（不记录任何密钥 / 动态码）。

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

static LOG_PATH: OnceLock<PathBuf> = OnceLock::new();
static LOG_LOCK: Mutex<()> = Mutex::new(());

pub fn init(data_dir: &Path) {
    let dir = data_dir.join("logs");
    let _ = fs::create_dir_all(&dir);
    let path = dir.join("twofa.log");
    let _ = LOG_PATH.set(path.clone());
    // 日志超过 1 MB 时滚动为 .old
    if let Ok(meta) = fs::metadata(&path) {
        if meta.len() > 1024 * 1024 {
            let _ = fs::rename(&path, dir.join("twofa.log.old"));
        }
    }
    let crash_path = data_dir.join("crash.log");
    std::panic::set_hook(Box::new(move |info| {
        let loc = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown".to_string());
        let msg = format!("PANIC v{}: {info} @ {loc}", env!("CARGO_PKG_VERSION"));
        log("ERROR", &msg);
        let brief: String = msg.chars().take(800).collect();
        let _ = fs::write(&crash_path, brief);
    }));
    log("INFO", &format!("TwoFA {} 启动", env!("CARGO_PKG_VERSION")));
}

pub fn log(level: &str, message: &str) {
    let Some(path) = LOG_PATH.get() else { return };
    let _guard = LOG_LOCK.lock().ok();
    let ts = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
    let line = format!("[{ts}] [{level}] {message}\n");
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = f.write_all(line.as_bytes());
    }
}

pub fn read_logs(limit: usize) -> Vec<String> {
    let Some(path) = LOG_PATH.get() else { return Vec::new() };
    let Ok(text) = fs::read_to_string(path) else { return Vec::new() };
    let mut lines: Vec<String> = text.lines().map(|s| s.to_string()).collect();
    if lines.len() > limit {
        lines.drain(0..lines.len() - limit);
    }
    lines
}

pub fn log_dir() -> String {
    LOG_PATH
        .get()
        .and_then(|p| p.parent())
        .map(|p| p.display().to_string())
        .unwrap_or_default()
}
