//! 应用主流程：主窗口、多 WebView 装配、事件循环与 IPC 分发。
//!
//! 行为方法见 [`action`]，窗口排布见 [`layout`]。

mod action;
mod layout;

use std::collections::HashMap;
use std::time::Duration;

use tao::event::{Event, WindowEvent};
use tao::event_loop::{EventLoopBuilder, EventLoopProxy};
use tao::window::{Window, WindowBuilder};
use wry::{PageLoadEvent, Rect, WebView, WebViewBuilder, WebContext};
use wry::WebViewBuilderExtWindows;

use crate::core::bridge::{self, ActionKind, IpcMessage};
use serde_json::Value;
use crate::core::config::Preferences;
use crate::core::i18n::text;
use crate::core::settings::AppConfig;
use crate::platform::tray;
use crate::web::assets;
use crate::web::reader::{self, ReaderView};
use crate::web::shell;
use crate::web::userscript::{runtime, xhr, ScriptRegistry, ScriptStore};
use crate::web::userscript::xhr::GmXhrRequest;
use crate::web::userscript::download::{self, GmDownloadRequest};
use crate::core::bridge::{GmXhrOutcome, GmDownloadOutcome};

/// 应用自定义事件。
pub enum AppEvent {
    /// WebView 发来的原始 IPC 消息。
    Ipc(String),
    /// 页面加载事件。
    PageLoad(PageLoadEvent, String),
    /// 自动阅读节拍。
    ReadingTick,
    /// 定时检查节拍。
    TimingTick,
    /// 读完通知接口测试结果。
    TestApiResult(bool),
    /// 翻章线程结束（超时兜底，解除翻章锁定）。
    FlipDone,
    /// 托盘点击：激活并聚焦主窗口。
    TrayActivate,
    /// 托盘右键菜单动作（菜单项标识）。
    TrayMenuAction(String),
    /// 本地 API 触发的动作（等价工具栏/快捷键点击）。
    TriggerAction(ActionKind),
    /// 跨域请求结果回调解。
    GmXhrDone { id: String, outcome: GmXhrOutcome },
    /// 下载结果回调解。
    GmDownloadDone { id: String, outcome: GmDownloadOutcome },
}

/// 应用状态与句柄集合。
struct App {
    /// 全局静态配置（窗口/布局/节拍/CDP/阅读参数）。
    settings: AppConfig,
    proxy: EventLoopProxy<AppEvent>,
    prefs: Preferences,
    window: Window,
    /// 顶部工具栏条子 WebView。
    toolbar: WebView,
    /// 底部状态栏条子 WebView。
    statusbar: WebView,
    /// 内容页 WebView。
    reader: ReaderView,
    /// 模态弹窗 WebView：按需创建，关闭即销毁。
    dialog: Option<WebView>,
    /// 共享 WebView 上下文：固定用户数据目录，多个 WebView 复用同一 Cookie / 缓存。
    web_context: WebContext,
    status_text: String,
    /// 是否处于语音听读会话中。
    listening: bool,
    /// 本章读完、等待下一章正文就绪后续读。
    pending_next: bool,
    /// 正在翻章过程中，忽略重复的到底事件，避免并发连跳。
    flipping: bool,
    /// 等待页面回传当前章节正文，供下载保存使用。
    pending_download: bool,
    /// 第三方用户脚本注册表（油猴兼容运行时）。
    scripts: ScriptRegistry,
    /// 第三方脚本键值存储。
    store: ScriptStore,
    /// 脚本注册的菜单命令：命令 ID -> 归属脚本与文案。
    menu_commands: HashMap<String, MenuCommand>,
    /// 托盘图标句柄；持有以避免被 drop 后图标移除。
    _tray: Option<tray_icon::TrayIcon>,
}

/// 脚本经 `GM_registerMenuCommand` 注册的菜单命令。
#[allow(dead_code)]
struct MenuCommand {
    /// 归属脚本标识。
    script: String,
    /// 菜单展示文案。
    text: String,
}

/// 子 WebView 通用 IPC 转发闭包构造。
fn ipc_proxy(
    proxy: EventLoopProxy<AppEvent>,
) -> impl Fn(wry::http::Request<String>) + Send + 'static {
    move |req: wry::http::Request<String>| {
        let _ = proxy.send_event(AppEvent::Ipc(req.body().clone()));
    }
}

/// 矩形（逻辑像素）。
fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect {
        position: tao::dpi::Position::Logical(tao::dpi::LogicalPosition::new(x, y)),
        size: tao::dpi::Size::Logical(tao::dpi::LogicalSize::new(w, h)),
    }
}

/// 程序入口。
pub fn run(settings: AppConfig) {
    let mut builder = EventLoopBuilder::<AppEvent>::with_user_event();
    let event_loop = builder.build();
    let proxy = event_loop.create_proxy();

    let prefs = Preferences::load(&settings);
    let min = settings.window.min_size;
    let (x, y, w, h) = (
        prefs.win_rect[0],
        prefs.win_rect[1],
        prefs.win_rect[2].max(min.width as i32),
        prefs.win_rect[3].max(min.height as i32),
    );

    let window_icon = assets::app_icon_rgba()
        .and_then(|(rgba, w, h)| tao::window::Icon::from_rgba(rgba, w, h).ok());

    let window = WindowBuilder::new()
        .with_title(text().app_name)
        .with_inner_size(tao::dpi::LogicalSize::new(w as f64, h as f64))
        .with_min_inner_size(tao::dpi::LogicalSize::new(min.width, min.height))
        .with_position(tao::dpi::LogicalPosition::new(x as f64, y as f64))
        .with_window_icon(window_icon)
        .build(&event_loop)
        .expect("创建主窗口失败");

    // 内容 WebView：微信读书页面（先创建，位于最下层）。
    let start_url = if prefs.latest_url.starts_with("chrome-error://") {
        settings.reader.home_url.clone()
    } else {
        prefs.latest_url.clone()
    };

    // 固定 WebView2 用户数据目录到数据目录，保证登录态 / Cookie 跨 exe 位置与
    // debug/release 切换持久化；多个 WebView 共享同一上下文与数据目录。
    let webview_dir = AppConfig::config_dir().join("webview");
    let mut web_context = WebContext::new(Some(webview_dir));

    // 第三方用户脚本注册表与键值存储；装配匹配当前页面的脚本。
    let scripts = ScriptRegistry::load(&settings);
    crate::core::log::info(&format!("加载用户脚本 {} 个", scripts.iter().count()));
    let store = ScriptStore::new(scripts.scripts_dir().to_path_buf());
    let userscript_js = format!(
        "{};\n{}",
        runtime::shim(),
        runtime::assemble(&scripts, &store, &settings, &start_url)
    );
    let init_script = format!("{};\n{}", reader::initialization_script(), userscript_js);

    let reader_proxy = proxy.clone();
    let load_proxy = proxy.clone();
    let reader_webview = WebViewBuilder::new_with_web_context(&mut web_context)
        .with_url(start_url)
        .with_initialization_script(init_script)
        .with_ipc_handler(ipc_proxy(reader_proxy))
        // 禁用浏览器专属加速键（F12 开发者工具、F5/Ctrl+R 刷新等），
        // 避免与应用自身快捷键冲突；刷新/选项等动作由 Rust 侧分发。
        .with_browser_accelerator_keys(false)
        .with_on_page_load_handler(move |event, url| {
            let _ = load_proxy.send_event(AppEvent::PageLoad(event, url));
        })
        .build_as_child(&window)
        .expect("创建内容页 WebView 失败");

    // 工具栏条（后创建，位于上层，仅占顶部矩形）。
    let toolbar_html = shell::build_toolbar_html();
    let toolbar = WebViewBuilder::new_with_web_context(&mut web_context)
        .with_html(toolbar_html)
        .with_ipc_handler(ipc_proxy(proxy.clone()))
        .build_as_child(&window)
        .expect("创建工具栏 WebView 失败");

    // 状态栏条（位于上层，仅占底部矩形）。
    let statusbar_html = shell::build_statusbar_html(&prefs);
    let statusbar = WebViewBuilder::new_with_web_context(&mut web_context)
        .with_html(statusbar_html)
        .with_ipc_handler(ipc_proxy(proxy.clone()))
        .build_as_child(&window)
        .expect("创建状态栏 WebView 失败");

    let tray = tray::build(proxy.clone());

    let reading_tick = settings.timing.reading_tick_ms;
    let check_tick = settings.timing.check_tick_ms;
    let book_prefix = settings.reader.book_url_prefix.clone();
    let api_cfg = settings.api.clone();

    let mut app = App {
        settings,
        proxy: proxy.clone(),
        prefs,
        window,
        toolbar,
        statusbar,
        reader: ReaderView::new(reader_webview, book_prefix),
        dialog: None,
        web_context,
        status_text: String::new(),
        listening: false,
        pending_next: false,
        flipping: false,
        pending_download: false,
        scripts,
        store,
        menu_commands: HashMap::new(),
        _tray: tray,
    };

    app.relayout();
    app.refresh_shell();

    // 本地 HTTP 触发 API：动作请求经事件循环投递到统一 dispatch。
    {
        let api_proxy = proxy.clone();
        crate::platform::http_api::start(api_cfg, move |action| {
            let _ = api_proxy.send_event(AppEvent::TriggerAction(action));
        });
    }

    // 自动阅读节拍线程。
    let reading_proxy = proxy.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_millis(reading_tick));
        let _ = reading_proxy.send_event(AppEvent::ReadingTick);
    });
    // 定时检查节拍线程。
    let timing_proxy = proxy.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_millis(check_tick));
        let _ = timing_proxy.send_event(AppEvent::TimingTick);
    });

    event_loop.run(move |event, _target, _control_flow| {
        app.handle(event);
    });
}

impl App {
    /// 统一事件分发。
    fn handle(&mut self, event: Event<AppEvent>) {
        match event {
            Event::UserEvent(AppEvent::Ipc(raw)) => {
                if let Some(msg) = bridge::parse(&raw) {
                    self.handle_ipc(msg);
                }
            }
            Event::UserEvent(AppEvent::PageLoad(PageLoadEvent::Started, _url)) => {
                self.reader.set_ready(false);
            }
            Event::UserEvent(AppEvent::PageLoad(PageLoadEvent::Finished, _url)) => {
                self.reader.set_ready(true);
                self.refresh_shell();
            }
            Event::UserEvent(AppEvent::ReadingTick) => self.on_reading_tick(),
            Event::UserEvent(AppEvent::TimingTick) => self.on_timing_tick(),
            Event::UserEvent(AppEvent::TestApiResult(ok)) => {
                if let Some(d) = &self.dialog {
                    let _ = d.evaluate_script(&format!("App.setTestResult({ok});"));
                }
            }
            Event::UserEvent(AppEvent::FlipDone) => {
                if !self.pending_next {
                    self.flipping = false;
                }
            }
            Event::UserEvent(AppEvent::TrayActivate) => self.activate_window(),
            Event::UserEvent(AppEvent::TrayMenuAction(id)) => match id.as_str() {
                tray::MENU_HELP => self.dispatch(ActionKind::Help),
                tray::MENU_QUIT => self.quit(),
                _ => {}
            },
            Event::UserEvent(AppEvent::TriggerAction(action)) => self.dispatch(action),
            Event::UserEvent(AppEvent::GmXhrDone { id, outcome }) => {
                let key = serde_json::json!(id);
                let payload =
                    serde_json::to_string(&outcome).unwrap_or_else(|_| "null".to_string());
                let js = format!("if (window.__wxXhr) {{ window.__wxXhr.resolve({key}, {payload}); }}");
                self.reader.eval(&js);
            }
            Event::UserEvent(AppEvent::GmDownloadDone { id, outcome }) => {
                let key = serde_json::json!(id);
                let payload =
                    serde_json::to_string(&outcome).unwrap_or_else(|_| "null".to_string());
                let js = format!("if (window.__wxDownload) {{ window.__wxDownload.resolve({key}, {payload}); }}");
                self.reader.eval(&js);
            }
            Event::WindowEvent {
                event: WindowEvent::Resized(_),
                ..
            } => self.relayout(),
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => self.quit(),
            _ => {}
        }
    }

    /// 处理来自前端的 IPC 消息。
    fn handle_ipc(&mut self, msg: IpcMessage) {
        match msg {
            IpcMessage::Action { action } => self.dispatch(action),
            IpcMessage::Shortcut { key, shift } => {
                if let Some(action) = bridge::shortcut_action(key, shift) {
                    self.dispatch(action);
                }
            }
            IpcMessage::State { text } => {
                self.status_text = text;
                self.refresh_shell();
            }
            IpcMessage::Note { filename, content } => self.export_note(&filename, &content),
            IpcMessage::ReaderAction { action } => match action {
                bridge::reader_action::SCROLL_TO_END => self.on_scroll_to_end(),
                bridge::reader_action::READING_FINISHED => self.on_reading_finished(),
                _ => {}
            },
            IpcMessage::Options {
                speed,
                step,
                tts_rate,
                notice_url,
            } => {
                self.prefs.speed = self.settings.reader.clamp_speed(speed);
                self.prefs.step = self.settings.reader.clamp_step(step);
                self.prefs.tts_rate = self.settings.reader.clamp_rate(tts_rate);
                self.prefs.notice_url = notice_url;
                let _ = self.prefs.save();
                self.close_dialog();
                self.refresh_shell();
            }
            IpcMessage::Timing {
                every_day,
                start,
                stop,
            } => {
                self.prefs.timing_every_day = every_day;
                self.prefs.timing_start = start;
                self.prefs.timing_stop = stop;
                let _ = self.prefs.save();
                self.close_dialog();
            }
            IpcMessage::TestApi { url } => {
                let proxy_clone = self.proxy.clone();
                let ua = self.settings.userscript.user_agent.clone();
                std::thread::spawn(move || {
                    let ok = crate::core::notify::http_get(&url, &ua);
                    let _ = proxy_clone.send_event(AppEvent::TestApiResult(ok));
                });
            }
            IpcMessage::CloseDialog => self.close_dialog(),
            IpcMessage::ChapterText { text } => {
                if self.pending_download {
                    self.pending_download = false;
                    self.download_chapter_text(&text);
                } else {
                    self.save_captured_text(&text);
                }
            }
            IpcMessage::TtsFinished => self.on_tts_finished(),
            IpcMessage::Settings(p) => self.apply_settings(p),
            IpcMessage::GmStore { script, op, key, value } => match op.as_str() {
                "set" => self.store.set_value(&script, &key, value.unwrap_or(Value::Null)),
                "delete" => self.store.delete_value(&script, &key),
                _ => {}
            },
            IpcMessage::GmClipboard { script, text } => {
                let ok = crate::platform::clipboard::set_text(&text);
                if ok {
                    crate::core::log::info(&format!("[脚本 {script}] 已写入剪贴板"));
                    self.status_text = format!("[脚本 {script}] 已复制到剪贴板");
                } else {
                    crate::core::log::warn(&format!("[脚本 {script}] 写入剪贴板失败"));
                    self.status_text = format!("[脚本 {script}] 剪贴板写入失败");
                }
                self.refresh_shell();
            }
            IpcMessage::GmMenu { script, op, id, text } => match op.as_str() {
                "register" => {
                    self.menu_commands.insert(id, MenuCommand { script, text });
                }
                "unregister" => {
                    self.menu_commands.remove(&id);
                }
                _ => {}
            },
            IpcMessage::GmNotification { id, title, text, image: _ } => {
                let summary = if text.is_empty() { title.clone() } else { format!("{title}: {text}") };
                crate::core::log::info(&format!("[脚本通知 {id}] {summary}"));
                self.status_text = summary;
                self.refresh_shell();
            }
            IpcMessage::GmNavChanged { url } => {
                crate::core::log::info(&format!("SPA 路由切换，重新装配脚本: {url}"));
                self.reassemble_scripts();
            }
            IpcMessage::GmError { script, message } => {
                crate::core::log::error(&format!("[脚本 {script}] {message}"));
                self.status_text = format!("[脚本 {script}] {}", message);
                self.refresh_shell();
            }
            IpcMessage::GmScriptToggle { id, enabled } => {
                self.scripts.set_enabled(&id, enabled);
                crate::core::log::info(&format!(
                    "脚本 {id} {}",
                    if enabled { "启用" } else { "禁用" }
                ));
            }
            IpcMessage::GmScriptReload => {
                self.scripts.reload(&self.settings);
                crate::core::log::info(&format!(
                    "重新扫描脚本目录，共 {} 个",
                    self.scripts.summaries().len()
                ));
                self.refresh_script_panel();
            }
            IpcMessage::GmScriptGlobal { enabled } => self.toggle_script_global(enabled),
            IpcMessage::GmScriptAdd { name, url, source } => {
                self.add_script(&name, &url, &source)
            }
            IpcMessage::GmScriptUpdate { id, name, url, source } => {
                self.update_script(&id, &name, &url, &source)
            }
            IpcMessage::GmScriptImport => self.import_script(),
            IpcMessage::GmScriptLog => self.open_script_log(),
            IpcMessage::GmScriptDoc => self.open_script_doc(),
            IpcMessage::GmMenuTrigger { id } => {
                self.trigger_menu_command(&id);
            }
            IpcMessage::GmXhr { id, method, url, headers, data, timeout, response_type, anonymous } => {
                let req = Box::new(GmXhrRequest {
                    id,
                    method,
                    url,
                    headers,
                    data,
                    timeout,
                    response_type,
                    anonymous,
                    user_agent: self.settings.userscript.user_agent.clone(),
                });
                let proxy = self.proxy.clone();
                std::thread::spawn(move || {
                    let outcome = xhr::perform(&req);
                    match &outcome {
                        GmXhrOutcome::Err { error } => {
                            crate::core::log::error(&format!("[XHR {}] {}", req.id, error))
                        }
                        GmXhrOutcome::Ok(resp) => {
                            crate::core::log::info(&format!("[XHR {}] HTTP {}", req.id, resp.status))
                        }
                    }
                    let _ = proxy.send_event(AppEvent::GmXhrDone {
                        id: req.id.clone(),
                        outcome,
                    });
                });
            }
            IpcMessage::GmDownload { id, url, name, headers, save_as } => {
                let req = Box::new(GmDownloadRequest {
                    id,
                    url,
                    name,
                    headers,
                    save_as,
                    user_agent: self.settings.userscript.user_agent.clone(),
                });
                let proxy = self.proxy.clone();
                std::thread::spawn(move || {
                    let outcome = download::download(&req);
                    match &outcome {
                        GmDownloadOutcome::Err { error } => {
                            crate::core::log::error(&format!("[下载 {}] {}", req.id, error))
                        }
                        GmDownloadOutcome::Ok(resp) => {
                            crate::core::log::info(&format!(
                                "[下载 {}] {} ({} 字节)",
                                req.id, resp.filename, resp.size
                            ))
                        }
                    }
                    let _ = proxy.send_event(AppEvent::GmDownloadDone {
                        id: req.id.clone(),
                        outcome,
                    });
                });
            }
        }
    }

    /// 保存窗口尺寸并退出。
    fn quit(&mut self) {
        let rect = self.window.outer_position().ok();
        let size = self.window.inner_size();
        if let Some(pos) = rect {
            self.prefs.win_rect = [pos.x, pos.y, size.width as i32, size.height as i32];
        }
        self.prefs.latest_url = self.reader.url();
        let _ = self.prefs.save();
        self.window.set_visible(false);
        std::process::exit(0);
    }
}

/// 返回当前时间在当天的毫秒数（本地时区）。
fn today_msecs() -> i64 {
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::Foundation::SYSTEMTIME;
        use windows::Win32::System::SystemInformation::GetLocalTime;
        unsafe {
            let st: SYSTEMTIME = GetLocalTime();
            (st.wHour as i64 * 3600 + st.wMinute as i64 * 60 + st.wSecond as i64) * 1000
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        (now % 86400) as i64 * 1000
    }
}
