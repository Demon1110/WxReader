//! 轻量文件日志：写入 AppData 数据目录 `logs/wxreader.log`，按行追加，带本地时间戳。
//!
//! 不引入额外日志框架；低频日志直接追加写文件，失败时静默忽略，不影响主流程。

use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;

use crate::core::settings::AppConfig;

/// 日志文件所在目录：数据目录下 `logs`（`%LOCALAPPDATA%\WxReader\logs`）。
fn log_dir() -> PathBuf {
    AppConfig::config_dir().join("logs")
}

/// 日志文件完整路径。
pub fn log_path() -> PathBuf {
    log_dir().join("wxreader.log")
}

/// 初始化日志目录，返回日志文件路径；目录创建失败不阻断启动。
pub fn init() -> PathBuf {
    let dir = log_dir();
    let _ = std::fs::create_dir_all(&dir);
    log_path()
}

/// 写入一条日志。
fn write(level: &str, message: &str) {
    let line = format!("{} [{}] {}\n", timestamp(), level, message);
    if let Ok(mut file) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path())
    {
        let _ = file.write_all(line.as_bytes());
    }
}

/// 信息级日志。
pub fn info(message: &str) {
    write("INFO", message);
}

/// 警告级日志。
pub fn warn(message: &str) {
    write("WARN", message);
}

/// 错误级日志。
pub fn error(message: &str) {
    write("ERROR", message);
}

/// 本地时间戳 `YYYY-MM-DD HH:MM:SS`。
fn timestamp() -> String {
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::Foundation::SYSTEMTIME;
        use windows::Win32::System::SystemInformation::GetLocalTime;
        let st: SYSTEMTIME = unsafe { GetLocalTime() };
        format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
            st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond
        )
    }
    #[cfg(not(target_os = "windows"))]
    {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        format!("{secs}")
    }
}
