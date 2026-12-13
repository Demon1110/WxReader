//! Rust <-> WebView 桥接消息定义。
//!
//! 前端（外壳页面与内容注入脚本）通过
//! `window.ipc.postMessage(JSON.stringify(...))` 向 Rust 发送消息，
//! Rust 侧解析为 [`IpcMessage`] 后分发到对应动作。

use serde::Deserialize;

/// 工具栏/快捷键动作，对齐原项目 `Menus.py` 的触发项。
#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum ActionKind {
    Help,
    About,
    Sponsor,
    Home,
    Refresh,
    Pinned,
    Export,
    Theme,
    Auto,
    Listen,
    Fullscreen,
    Options,
    SpeedDown,
    SpeedUp,
    Timing,
    Quit,
}

/// JS -> Rust 的动作编号（对齐原 `CefModel.Action`）。
pub mod reader_action {
    /// 已滚动到底部，需要翻下一章。
    pub const SCROLL_TO_END: i32 = 1;
    /// 全书已读完。
    pub const READING_FINISHED: i32 = 2;
}

/// IPC 消息体。
#[derive(Debug, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum IpcMessage {
    /// 工具栏按钮点击。
    Action { action: ActionKind },
    /// 内容页捕获到的快捷键（Windows 虚拟键码）。
    Shortcut { key: u32 },
    /// 阅读状态提示（原 `updateState`）。
    State { text: String },
    /// 导出笔记内容（原 `savedNotes`）。
    Note { filename: String, content: String },
    /// 阅读器内部动作（原 `sendAction`）。
    ReaderAction { action: i32 },
    /// 选项表单提交。
    Options {
        speed: i32,
        step: i32,
        tts_rate: f64,
        notice_url: String,
    },
    /// 定时表单提交。
    Timing {
        every_day: bool,
        start: i64,
        stop: i64,
    },
    /// 测试读完通知接口。
    TestApi { url: String },
    /// 关闭模态弹窗。
    CloseDialog,
    /// 抓取到的当前章正文（Canvas 拦截原型）。
    ChapterText { text: String },
    /// 当前章朗读结束（用于逐章连读自动翻章）。
    TtsFinished,
}

/// 解析 IPC 文本消息。
pub fn parse(raw: &str) -> Option<IpcMessage> {
    serde_json::from_str::<IpcMessage>(raw.trim()).ok()
}

/// 将 Windows 虚拟键码映射为动作，对齐原 `CefModel.ShortCut`。
///
/// | 键码 | 说明 |
/// |---|---|
/// | 81 (Q, Alt+Q) | 退出 |
/// | 112 (F1) | 帮助 |
/// | 113 (F2) | 关于 |
/// | 114 (F3) | 赞助 |
/// | 115 (F4) | 首页 |
/// | 116 (F5) | 刷新 |
/// | 117 (F6) | 收起工具栏 |
/// | 119 (F8) | 导出笔记 |
/// | 120 (F9) | 切换主题 |
/// | 121 (F10) | 自动阅读 |
/// | 122 (F11) | 全屏 |
/// | 123 (F12) | 选项 |
/// | 187 (=) | 加速 |
/// | 189 (-) | 减速 |
pub fn shortcut_action(key: u32) -> Option<ActionKind> {
    match key {
        81 => Some(ActionKind::Quit),
        112 => Some(ActionKind::Help),
        113 => Some(ActionKind::About),
        114 => Some(ActionKind::Sponsor),
        115 => Some(ActionKind::Home),
        116 => Some(ActionKind::Refresh),
        117 => Some(ActionKind::Pinned),
        119 => Some(ActionKind::Export),
        120 => Some(ActionKind::Theme),
        121 => Some(ActionKind::Auto),
        122 => Some(ActionKind::Fullscreen),
        123 => Some(ActionKind::Options),
        187 => Some(ActionKind::SpeedUp),
        189 => Some(ActionKind::SpeedDown),
        _ => None,
    }
}
