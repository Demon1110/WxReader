//! Rust <-> WebView 桥接消息定义。
//!
//! 前端（外壳页面与内容注入脚本）通过
//! `window.ipc.postMessage(JSON.stringify(...))` 向 Rust 发送消息，
//! Rust 侧解析为 [`IpcMessage`] 后分发到对应动作。

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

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
    DevTools,
    Download,
    Quit,
}

impl ActionKind {
    /// 全部可触发动作（与 `dispatch` 分支一一对应）。
    pub const ALL: [ActionKind; 18] = [
        ActionKind::Help,
        ActionKind::About,
        ActionKind::Sponsor,
        ActionKind::Home,
        ActionKind::Refresh,
        ActionKind::Pinned,
        ActionKind::Export,
        ActionKind::Theme,
        ActionKind::Auto,
        ActionKind::Listen,
        ActionKind::Fullscreen,
        ActionKind::Options,
        ActionKind::SpeedDown,
        ActionKind::SpeedUp,
        ActionKind::Timing,
        ActionKind::DevTools,
        ActionKind::Download,
        ActionKind::Quit,
    ];

    /// 动作稳定标识（snake_case），供 HTTP 路径、JSON 与文档统一引用。
    pub const fn name(&self) -> &'static str {
        match self {
            ActionKind::Help => "help",
            ActionKind::About => "about",
            ActionKind::Sponsor => "sponsor",
            ActionKind::Home => "home",
            ActionKind::Refresh => "refresh",
            ActionKind::Pinned => "pinned",
            ActionKind::Export => "export",
            ActionKind::Theme => "theme",
            ActionKind::Auto => "auto",
            ActionKind::Listen => "listen",
            ActionKind::Fullscreen => "fullscreen",
            ActionKind::Options => "options",
            ActionKind::SpeedDown => "speed_down",
            ActionKind::SpeedUp => "speed_up",
            ActionKind::Timing => "timing",
            ActionKind::DevTools => "devtools",
            ActionKind::Download => "download",
            ActionKind::Quit => "quit",
        }
    }

    /// 动作中文说明。
    pub const fn description(&self) -> &'static str {
        match self {
            ActionKind::Help => "打开帮助弹窗",
            ActionKind::About => "打开关于弹窗",
            ActionKind::Sponsor => "打开赞助弹窗",
            ActionKind::Home => "回到首页",
            ActionKind::Refresh => "刷新当前页面",
            ActionKind::Pinned => "收起/展开顶部工具栏",
            ActionKind::Export => "导出当前笔记",
            ActionKind::Theme => "切换阅读主题",
            ActionKind::Auto => "自动阅读开关",
            ActionKind::Listen => "语音听读播放/暂停",
            ActionKind::Fullscreen => "切换全屏",
            ActionKind::Options => "打开选项设置弹窗",
            ActionKind::SpeedDown => "降低滚动速度",
            ActionKind::SpeedUp => "提高滚动速度",
            ActionKind::Timing => "打开定时设置弹窗",
            ActionKind::DevTools => "打开 DevTools 调试面板",
            ActionKind::Download => "导出全书为 EPUB 文档",
            ActionKind::Quit => "退出应用",
        }
    }

    /// 按动作标识解析；未命中返回 `None`。
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.name() == name)
    }
}

/// JS -> Rust 的动作编号（对齐原 `CefModel.Action`）。
pub mod reader_action {
    /// 已滚动到底部，需要翻下一章。
    pub const SCROLL_TO_END: i32 = 1;
    /// 全书已读完。
    pub const READING_FINISHED: i32 = 2;
}

/// 设置面板提交的表单数据：运行时偏好 + 高级配置（写回 config.yaml）。
#[derive(Debug, Clone, Deserialize)]
pub struct SettingsPayload {
    // ---- 运行时偏好（WxReader.json） ----
    /// 滚动速度。
    pub speed: i32,
    /// 速度调节步幅。
    pub step: i32,
    /// 听读语速。
    pub tts_rate: f64,
    /// 读完通知 GET 接口。
    pub notice_url: String,
    /// 定时阅读：是否每天生效。
    pub timing_every_day: bool,
    /// 定时开始时间（当天毫秒数）。
    pub timing_start: i64,
    /// 定时结束时间（当天毫秒数）。
    pub timing_stop: i64,

    // ---- 高级配置（config.yaml） ----
    /// 默认滚动速度。
    pub default_speed: i32,
    /// 默认速度步幅。
    pub default_step: i32,
    /// 默认听读语速。
    pub default_tts_rate: f64,
    /// 速度允许区间 [min, max]。
    pub speed_range: [i32; 2],
    /// 步幅允许区间 [min, max]。
    pub step_range: [i32; 2],
    /// 语速允许区间 [min, max]。
    pub rate_range: [f64; 2],
    /// 自动阅读滚动节拍（毫秒）。
    pub reading_tick_ms: u64,
    /// 定时检查节拍（毫秒）。
    pub check_tick_ms: u64,
    /// 翻章后等待新章正文就绪的秒数。
    pub chapter_wait_secs: u64,
    /// 首页地址。
    pub home_url: String,
    /// 阅读页地址前缀。
    pub book_url_prefix: String,
    /// 本地 API 开关。
    pub api_enabled: bool,
    /// 本地 API 监听地址。
    pub api_host: String,
    /// 本地 API 端口。
    pub api_port: u16,
    /// CDP 调试地址。
    pub cdp_host: String,
    /// CDP 调试端口。
    pub cdp_port: u16,
}

/// IPC 消息体。
#[derive(Debug, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum IpcMessage {
    /// 工具栏按钮点击。
    Action { action: ActionKind },
    /// 内容页捕获到的快捷键（Windows 虚拟键码 + Shift 修饰键）。
    Shortcut {
        key: u32,
        #[serde(default)]
        shift: bool,
    },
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
    /// 全书导出：书籍元信息 + 章节正文（JSON 字符串，二次解析为 [`EpubBookPayload`]）。
    EpubBook { json: String },
    /// 当前章朗读结束（用于逐章连读自动翻章）。
    TtsFinished,
    /// 设置面板提交（偏好 + 高级配置）。
    Settings(SettingsPayload),
    /// 第三方脚本存储读写：`set` / `delete`。
    GmStore {
        script: String,
        op: String,
        key: String,
        value: Option<Value>,
    },
    /// 第三方脚本请求写入剪贴板。
    GmClipboard { script: String, text: String },
    /// 第三方脚本菜单命令注册 / 注销。
    GmMenu {
        script: String,
        op: String,
        id: String,
        text: String,
    },
    /// 第三方脚本执行异常上报。
    GmError { script: String, message: String },
    /// 脚本管理面板：启停指定脚本。
    GmScriptToggle { id: String, enabled: bool },
    /// 脚本管理面板：重新扫描脚本目录并刷新列表。
    GmScriptReload,
    /// 脚本管理面板：总开关切换（启用/停用全部脚本）。
    GmScriptGlobal { enabled: bool },
    /// 脚本管理面板：新建脚本文件（名称、匹配 URL、正文）。
    GmScriptAdd {
        name: String,
        url: String,
        source: String,
    },
    /// 脚本管理面板：更新已有脚本（标识、名称、匹配 URL、正文）。
    GmScriptUpdate {
        id: String,
        name: String,
        url: String,
        source: String,
    },
    /// 脚本管理面板：从本地文件导入脚本。
    GmScriptImport,
    /// 脚本管理面板：打开脚本运行日志所在目录。
    GmScriptLog,
    /// 脚本管理面板：在默认浏览器打开脚本开发文档。
    GmScriptDoc,
    /// 触发脚本经 `GM_registerMenuCommand` 注册的菜单命令。
    GmMenuTrigger { id: String },
    /// 第三方脚本发起跨域请求（`GM_xmlhttpRequest`）。
    GmXhr {
        /// 请求 ID，用于关联回调。
        id: String,
        method: String,
        url: String,
        headers: HashMap<String, String>,
        data: Option<String>,
        timeout: u64,
        response_type: String,
        anonymous: bool,
    },
    /// 第三方脚本发起资源下载（`GM_download`）。
    GmDownload {
        /// 请求 ID，用于关联回调。
        id: String,
        url: String,
        name: String,
        headers: HashMap<String, String>,
        save_as: bool,
    },
    /// 第三方脚本弹出通知（`GM_notification`）。
    GmNotification {
        /// 通知 ID，关联垫片回调表。
        id: String,
        title: String,
        text: String,
        image: String,
    },
    /// SPA 路由切换：通知宿主按新地址重新装配匹配脚本。
    GmNavChanged { url: String },
}

/// 解析 IPC 文本消息。
pub fn parse(raw: &str) -> Option<IpcMessage> {
    serde_json::from_str::<IpcMessage>(raw.trim()).ok()
}

/// 全书导出回传的单章。
#[derive(Debug, Clone, Deserialize, Default)]
pub struct EpubChapter {
    /// 章节标题。
    pub title: String,
    /// 章节正文纯文本。
    pub text: String,
}

/// 全书导出回传的书籍载荷（页面组装后经 IPC 传递）。
#[derive(Debug, Clone, Deserialize, Default)]
pub struct EpubBookPayload {
    /// 书名。
    pub title: String,
    /// 作者。
    #[serde(default)]
    pub author: String,
    /// 封面图地址（宿主侧下载后内嵌为独立封面页）。
    #[serde(default)]
    pub cover: String,
    /// 章节列表（按阅读顺序）。
    pub chapters: Vec<EpubChapter>,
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
/// | 123 + Shift (Shift+F12) | DevTools |
/// | 187 (=) | 加速 |
/// | 189 (-) | 减速 |
pub fn shortcut_action(key: u32, shift: bool) -> Option<ActionKind> {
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
        123 if shift => Some(ActionKind::DevTools),
        123 => Some(ActionKind::Options),
        187 => Some(ActionKind::SpeedUp),
        189 => Some(ActionKind::SpeedDown),
        _ => None,
    }
}

/// `GM_xmlhttpRequest` 响应结果（回传页面垫片）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GmXhrResponse {
    /// XHR readyState，完成时为 4。
    pub ready_state: u8,
    /// HTTP 状态码。
    pub status: u16,
    /// 状态描述文本。
    pub status_text: String,
    /// 最终响应地址（跟随重定向后）。
    pub final_url: String,
    /// 响应头（原始字符串）。
    pub response_headers: String,
    /// 按 responseType 解析后的响应体。
    pub response: Value,
    /// 响应体纯文本。
    pub response_text: String,
}

/// 请求结果：成功响应或失败原因。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum GmXhrOutcome {
    Ok(GmXhrResponse),
    Err { error: String },
}

/// `GM_download` 成功响应（回传页面垫片）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GmDownloadResponse {
    /// HTTP 状态码。
    pub status: u16,
    /// 最终响应地址（跟随重定向后）。
    pub final_url: String,
    /// 落盘文件完整路径。
    pub filename: String,
    /// 文件字节数。
    pub size: usize,
    /// 失败原因（成功为 `None`）。
    pub error: Option<String>,
}

/// 下载结果：成功响应或失败原因。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum GmDownloadOutcome {
    Ok(GmDownloadResponse),
    Err { error: String },
}
