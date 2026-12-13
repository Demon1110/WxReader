//! WxReader 微信读书自动阅读器（Rust 复刻版）。

mod app;
mod assets;
mod bridge;
mod cdp;
mod config;
mod i18n;
mod notify;
mod reader;
mod shell;
mod tray;

fn main() {
    // 须在创建 WebView2 之前打开调试端口，供原生输入事件注入使用。
    cdp::enable_debug_port();
    app::run()
}
