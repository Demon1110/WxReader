//! WxReader 应用核心库：窗口、配置、IPC、CDP 与用户脚本运行时。
//!
//! 二进制入口仅做薄封装，调用 [`main_entry`]；核心模块在此统一声明，
//! 供 `tests/` 下的集成测试通过公共 API 访问。

pub mod app;
pub mod core;
pub mod platform;
pub mod web;

/// 应用入口：初始化日志、加载配置、打开 CDP 调试端口并启动主窗口。
pub fn main_entry() {
    // 初始化文件日志，写入数据目录 `logs/wxreader.log`。
    let log_path = core::log::init();
    core::log::info(&format!("WxReader 启动，日志文件 {}", log_path.display()));
    // 先读取全局 YAML 配置，作为窗口、节拍、CDP 与阅读参数的默认来源。
    let settings = core::settings::AppConfig::load();
    // 在创建 WebView2 前，把旧版扁平布局的本地存储 / 缓存等非加密站点数据一次性迁入固定目录。
    core::settings::AppConfig::migrate_webview_data();
    // 须在创建 WebView2 之前打开调试端口，供原生输入事件注入使用。
    platform::cdp::init(settings.cdp.clone());
    platform::cdp::enable_debug_port();
    app::run(settings);
}
