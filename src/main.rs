//! WxReader 微信读书自动阅读器（Rust 复刻版）。

mod app;
mod core;
mod platform;
mod web;

fn main() {
    // 先读取全局 YAML 配置，作为窗口、节拍、CDP 与阅读参数的默认来源。
    let settings = core::settings::AppConfig::load();
    // 须在创建 WebView2 之前打开调试端口，供原生输入事件注入使用。
    platform::cdp::init(settings.cdp.clone());
    platform::cdp::enable_debug_port();
    app::run(settings)
}
