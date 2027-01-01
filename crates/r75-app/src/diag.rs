//! 本地诊断日志：启动步骤、窗口创建、设备通信、界面异常都写进本机日志文件。
//!
//! 路径：`%APPDATA%\Rainy75V2Driver\logs\rainy75.log`（没有 APPDATA 时退到用户目录，再退到 exe 目录）。
//! 只写本机，不联网；超过 1 MB 轮转成 `rainy75.old.log`，只留两份。

#![allow(dead_code)]

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_LOG_BYTES: u64 = 1024 * 1024;
static LOG_LOCK: Mutex<()> = Mutex::new(());
static MIRROR: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// 诊断版（`--features diag`）打开：每条日志同时打印到命令行窗口
pub fn set_console_mirror(on: bool) {
    MIRROR.store(on, std::sync::atomic::Ordering::Relaxed);
}

pub fn mirror_on() -> bool {
    MIRROR.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn data_dir() -> PathBuf {
    if let Ok(appdata) = std::env::var("APPDATA") {
        if !appdata.trim().is_empty() {
            return PathBuf::from(appdata).join("Rainy75V2Driver");
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        if !home.trim().is_empty() {
            return PathBuf::from(home).join(".rainy75v2");
        }
    }
    PathBuf::from("rainy75-data")
}

pub fn log_path() -> PathBuf {
    data_dir().join("logs").join("rainy75.log")
}

/// 写一条日志；任何失败都静默（日志本身不能影响主功能）
pub fn log(msg: &str) {
    if mirror_on() {
        println!("[{}] {}", stamp(), msg);
    }
    let _guard = LOG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let path = log_path();
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    if let Ok(meta) = fs::metadata(&path) {
        if meta.len() > MAX_LOG_BYTES {
            let old = path.with_file_name("rainy75.old.log");
            let _ = fs::remove_file(&old);
            let _ = fs::rename(&path, &old);
        }
    }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(f, "[{}] {}", stamp(), msg);
    }
}

fn stamp() -> String {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    // 简单换算成 UTC 日期时间（不做时区换算，够定位先后顺序）
    let days = secs / 86_400;
    let rem = secs % 86_400;
    let (h, m, s) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    let (y, mo, d) = civil_from_days(days as i64);
    format!("{y:04}-{mo:02}-{d:02} {h:02}:{m:02}:{s:02}")
}

/// 公历换算（Howard Hinnant 的 days→civil 算法）
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}
