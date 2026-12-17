//! Tiny file logger. Writes to `logs\censorup-local.log` next to the exe
//! (or %LOCALAPPDATA%\CensorUp-Local\logs if that folder isn't writable).

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

const MAX_LOG_BYTES: u64 = 2_000_000;

struct Logger {
    file: Option<File>,
    path: Option<PathBuf>,
}

static LOGGER: OnceLock<Mutex<Logger>> = OnceLock::new();

fn candidate_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![crate::config::app_dir().join("logs")];
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        dirs.push(PathBuf::from(local).join("CensorUp-Local").join("logs"));
    }
    dirs.push(std::env::temp_dir().join("CensorUp-Local").join("logs"));
    dirs
}

fn open_log() -> Option<(File, PathBuf)> {
    for dir in candidate_dirs() {
        if fs::create_dir_all(&dir).is_err() {
            continue;
        }
        let path = dir.join("censorup-local.log");
        // Keep one old log so the file can't grow forever.
        if fs::metadata(&path).map(|m| m.len() > MAX_LOG_BYTES).unwrap_or(false) {
            let _ = fs::rename(&path, dir.join("censorup-local.old.log"));
        }
        if let Ok(f) = OpenOptions::new().create(true).append(true).open(&path) {
            return Some((f, path));
        }
    }
    None
}

pub fn init() {
    let (file, path) = match open_log() {
        Some((f, p)) => (Some(f), Some(p)),
        None => (None, None),
    };
    let _ = LOGGER.set(Mutex::new(Logger { file, path }));
}

pub fn log_path() -> Option<PathBuf> {
    LOGGER.get().and_then(|l| l.lock().ok()).and_then(|l| l.path.clone())
}

pub fn write(level: &str, msg: &str) {
    let line = format!(
        "{} [{:<5}] {}",
        chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f"),
        level,
        msg
    );
    if cfg!(debug_assertions) {
        println!("{line}");
    }
    if let Some(lock) = LOGGER.get() {
        if let Ok(mut l) = lock.lock() {
            if let Some(f) = l.file.as_mut() {
                let _ = writeln!(f, "{line}");
                let _ = f.flush();
            }
        }
    }
}

#[macro_export]
macro_rules! log_info { ($($a:tt)*) => { $crate::logger::write("INFO", &format!($($a)*)) } }
#[macro_export]
macro_rules! log_warn { ($($a:tt)*) => { $crate::logger::write("WARN", &format!($($a)*)) } }
#[macro_export]
macro_rules! log_error { ($($a:tt)*) => { $crate::logger::write("ERROR", &format!($($a)*)) } }
