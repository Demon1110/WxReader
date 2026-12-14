//! WxReader 微信读书自动阅读器（Rust 复刻版）。

// Windows 下以 GUI 子系统运行，避免启动时附带黑色命令行控制台窗口；非 Windows 忽略。
#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() {
    wxreader::main_entry();
}
