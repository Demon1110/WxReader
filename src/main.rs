//! WxReader 微信读书自动阅读器（Rust 复刻版）。

mod app;
mod assets;
mod bridge;
mod config;
mod i18n;
mod notify;
mod reader;
mod shell;
mod tray;

fn main() {
    app::run()
}
