//! 核心领域层：配置持久化、IPC 协议、界面文案与读完通知。
//!
//! 该层不依赖具体窗口与 WebView 实现，可独立测试与复用。

pub mod bridge;
pub mod config;
pub mod epub;
pub mod i18n;
pub mod log;
pub mod notify;
pub mod settings;
