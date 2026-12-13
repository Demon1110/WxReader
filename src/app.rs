//! 应用主流程：主窗口、工具栏/状态栏/内容页多 WebView、事件循环与动作分发。

use std::time::Duration;

use serde_json::json;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{EventLoopBuilder, EventLoopProxy};
use tao::window::{Fullscreen, Window, WindowBuilder};
use wry::{PageLoadEvent, Rect, WebView, WebViewBuilder};

use crate::assets;
use crate::bridge::{self, ActionKind, IpcMessage};
use crate::config::Preferences;
use crate::i18n::text;
use crate::notify;
use crate::reader::{self, ReaderView};
use crate::shell;

/// 工具栏高度（逻辑像素）。
const TOOLBAR_HEIGHT: f64 = 54.0;
/// 状态栏高度（逻辑像素）。
const STATUSBAR_HEIGHT: f64 = 28.0;
/// 自动阅读节拍（毫秒），对齐原 `MS_AUTO`。
const READING_TICK_MS: u64 = 85;
/// 定时检查节拍（毫秒）。
const TIMING_TICK_MS: u64 = 100;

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
}

/// 应用状态与句柄集合。
struct App {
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
    status_text: String,
    /// 是否处于语音听读会话中。
    listening: bool,
    /// 本章读完、等待下一章正文就绪后续读。
    pending_next: bool,
    /// 正在翻章过程中，忽略重复的到底事件，避免并发连跳。
    flipping: bool,
    /// 托盘图标句柄；持有以避免被 drop 后图标移除。
    _tray: Option<tray_icon::TrayIcon>,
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
pub fn run() {
    let mut builder = EventLoopBuilder::<AppEvent>::with_user_event();
    let event_loop = builder.build();
    let proxy = event_loop.create_proxy();

    let prefs = Preferences::load();
    let (x, y, w, h) = (
        prefs.win_rect[0],
        prefs.win_rect[1],
        prefs.win_rect[2].max(640),
        prefs.win_rect[3].max(480),
    );

    let window_icon = assets::app_icon_rgba()
        .and_then(|(rgba, w, h)| tao::window::Icon::from_rgba(rgba, w, h).ok());

    let window = WindowBuilder::new()
        .with_title(text().app_name)
        .with_inner_size(tao::dpi::LogicalSize::new(w as f64, h as f64))
        .with_min_inner_size(tao::dpi::LogicalSize::new(640.0, 480.0))
        .with_position(tao::dpi::LogicalPosition::new(x as f64, y as f64))
        .with_window_icon(window_icon)
        .build(&event_loop)
        .expect("创建主窗口失败");

    // 内容 WebView：微信读书页面（先创建，位于最下层）。
    let start_url = if prefs.latest_url.starts_with("chrome-error://") {
        reader::HOME_PAGE.to_string()
    } else {
        prefs.latest_url.clone()
    };
    let reader_proxy = proxy.clone();
    let load_proxy = proxy.clone();
    let reader_webview = WebViewBuilder::new()
        .with_url(start_url)
        .with_initialization_script(reader::initialization_script())
        .with_ipc_handler(ipc_proxy(reader_proxy))
        .with_on_page_load_handler(move |event, url| {
            let _ = load_proxy.send_event(AppEvent::PageLoad(event, url));
        })
        .build_as_child(&window)
        .expect("创建内容页 WebView 失败");

    // 工具栏条（后创建，位于上层，仅占顶部矩形）。
    let toolbar_html = shell::build_toolbar_html();
    let toolbar = WebViewBuilder::new()
        .with_html(toolbar_html)
        .with_ipc_handler(ipc_proxy(proxy.clone()))
        .build_as_child(&window)
        .expect("创建工具栏 WebView 失败");

    // 状态栏条（位于上层，仅占底部矩形）。
    let statusbar_html = shell::build_statusbar_html(&prefs);
    let statusbar = WebViewBuilder::new()
        .with_html(statusbar_html)
        .with_ipc_handler(ipc_proxy(proxy.clone()))
        .build_as_child(&window)
        .expect("创建状态栏 WebView 失败");

    let tray = crate::tray::build(proxy.clone());

    let mut app = App {
        proxy: proxy.clone(),
        prefs,
        window,
        toolbar,
        statusbar,
        reader: ReaderView::new(reader_webview),
        dialog: None,
        status_text: String::new(),
        listening: false,
        pending_next: false,
        flipping: false,
        _tray: tray,
    };

    app.relayout();
    app.refresh_shell();

    // 自动阅读节拍线程。
    let reading_proxy = proxy.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_millis(READING_TICK_MS));
        let _ = reading_proxy.send_event(AppEvent::ReadingTick);
    });
    // 定时检查节拍线程。
    let timing_proxy = proxy.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_millis(TIMING_TICK_MS));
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
                crate::tray::MENU_HELP => self.dispatch(ActionKind::Help),
                crate::tray::MENU_QUIT => self.quit(),
                _ => {}
            },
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
            IpcMessage::Shortcut { key } => {
                if let Some(action) = bridge::shortcut_action(key) {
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
                self.prefs.speed = Preferences::clamp_speed(speed);
                self.prefs.step = Preferences::clamp_step(step);
                self.prefs.tts_rate = Preferences::clamp_rate(tts_rate);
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
                std::thread::spawn(move || {
                    let ok = notify::http_get(&url);
                    let _ = proxy_clone.send_event(AppEvent::TestApiResult(ok));
                });
            }
            IpcMessage::CloseDialog => self.close_dialog(),
            IpcMessage::ChapterText { text } => self.save_captured_text(&text),
            IpcMessage::TtsFinished => self.on_tts_finished(),
        }
    }

    /// 工具栏/快捷键动作分发，对齐原 `WindowView` 各 `onToolbar*`。
    fn dispatch(&mut self, action: ActionKind) {
        match action {
            ActionKind::Help => self.open_dialog("help", None),
            ActionKind::About => self.open_dialog("about", None),
            ActionKind::Sponsor => self.open_dialog("sponsor", None),
            ActionKind::Home => self.reader.load_home(),
            ActionKind::Refresh => {
                self.listening = false;
                self.pending_next = false;
                self.flipping = false;
                self.reader.reload();
            }
            ActionKind::Pinned => {
                self.prefs.pinned = !self.prefs.pinned;
                let _ = self.prefs.save();
                self.relayout();
                self.refresh_shell();
            }
            ActionKind::Export => {
                if self.reader.is_reading() && self.reader.is_ready() {
                    self.reader.export_notes();
                }
            }
            ActionKind::Theme => {
                if self.reader.is_reading() && self.reader.is_ready() {
                    self.reader.change_theme();
                }
            }
            ActionKind::Auto => self.toggle_auto(),
            ActionKind::Listen => self.toggle_listen(),
            ActionKind::Fullscreen => self.toggle_fullscreen(),
            ActionKind::Options => {
                let payload = json!({
                    "speed": self.prefs.speed,
                    "step": self.prefs.step,
                    "tts_rate": self.prefs.tts_rate,
                    "notice_url": self.prefs.notice_url,
                });
                self.open_dialog("options", Some(payload));
            }
            ActionKind::SpeedDown => {
                self.prefs.speed = Preferences::clamp_speed(self.prefs.speed - self.prefs.step);
                let _ = self.prefs.save();
                self.reader.do_scroll(self.prefs.speed);
                self.refresh_shell();
            }
            ActionKind::SpeedUp => {
                self.prefs.speed = Preferences::clamp_speed(self.prefs.speed + self.prefs.step);
                let _ = self.prefs.save();
                self.reader.do_scroll(self.prefs.speed);
                self.refresh_shell();
            }
            ActionKind::Timing => {
                let payload = json!({
                    "every_day": self.prefs.timing_every_day,
                    "start": self.prefs.timing_start,
                    "stop": self.prefs.timing_stop,
                });
                self.open_dialog("timing", Some(payload));
            }
            ActionKind::Quit => self.quit(),
        }
    }

    /// 切换自动阅读状态。
    fn toggle_auto(&mut self) {
        self.prefs.scrollable = !self.prefs.scrollable;
        let _ = self.prefs.save();
        if !self.prefs.scrollable {
            self.status_text.clear();
        }
        self.reader.do_scroll(self.prefs.speed);
        self.refresh_shell();
    }

    /// 切换语音听读（播放/暂停）。
    fn toggle_listen(&mut self) {
        if !(self.reader.is_reading() && self.reader.is_ready()) {
            return;
        }
        self.reader.set_tts_rate(self.prefs.tts_rate);
        self.reader.listen();
        self.listening = !self.listening;
        // 进入听读会话时停止自动滚动，避免两套滚动互相干扰。
        if self.listening {
            self.prefs.scrollable = false;
            let _ = self.prefs.save();
        }
        self.refresh_shell();
    }

    /// 滚动到底部：若处于阅读页且已加载，则翻下一章。
    fn on_scroll_to_end(&mut self) {
        if !self.reader.is_reading() || !self.reader.is_ready() {
            return;
        }
        if self.flipping || self.pending_next {
            return;
        }
        self.next_chapter();
    }

    /// 通过 CDP 目录点击翻到下一章；JS 合成事件不被页面接受。
    fn next_chapter(&mut self) {
        self.listening = false;
        self.flipping = true;
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            crate::cdp::send_next_chapter_key();
            std::thread::sleep(Duration::from_secs(6));
            let _ = proxy.send_event(AppEvent::FlipDone);
        });
        self.refresh_shell();
    }

    /// 本章朗读结束：若处于听读会话，则标记待续读并翻到下一章。
    fn on_tts_finished(&mut self) {
        if !self.listening {
            return;
        }
        self.pending_next = true;
        self.next_chapter();
    }

    /// 全书读完：停止自动阅读、提示音、请求通知接口。
    fn on_reading_finished(&mut self) {
        self.prefs.scrollable = false;
        self.listening = false;
        self.pending_next = false;
        self.flipping = false;
        let _ = self.prefs.save();
        self.status_text = text().tips_reading_finished.to_string();
        self.refresh_shell();

        self.window.set_focus();
        notify::beep();

        let url = self.prefs.notice_url.clone();
        if !url.is_empty() {
            std::thread::spawn(move || {
                notify::http_get(&url);
            });
        }
    }

    /// 自动阅读节拍：按当前速度滚动。
    fn on_reading_tick(&mut self) {
        if !self.prefs.scrollable {
            return;
        }
        self.reader.do_scroll(self.prefs.speed);
    }

    /// 定时检查：到达开始/结束时间时切换自动阅读。
    fn on_timing_tick(&mut self) {
        if !self.prefs.timing_every_day {
            return;
        }
        let now = today_msecs();
        let start = self.prefs.timing_start;
        let stop = self.prefs.timing_stop;
        let should_toggle =
            (now == start && !self.prefs.scrollable) || (now == stop && self.prefs.scrollable);
        if should_toggle {
            self.toggle_auto();
        }
    }

    /// 切换全屏。
    fn toggle_fullscreen(&mut self) {
        if self.window.fullscreen().is_some() {
            self.window.set_fullscreen(None);
        } else {
            self.window
                .set_fullscreen(Some(Fullscreen::Borderless(None)));
        }
    }

    /// 托盘点击：从最小化/隐藏状态恢复并聚焦主窗口。
    fn activate_window(&mut self) {
        if self.window.is_minimized() {
            self.window.set_minimized(false);
        }
        self.window.set_visible(true);
        self.window.set_focus();
    }

    /// 打开模态弹窗：新建独立 WebView 铺满；关闭时销毁。
    fn open_dialog(&mut self, kind: &str, payload: Option<serde_json::Value>) {
        let payload = payload.unwrap_or(json!({}));
        let html = shell::build_dialog_html(kind, &payload);
        let proxy = self.proxy.clone();
        let wv = WebViewBuilder::new()
            .with_html(html)
            .with_ipc_handler(ipc_proxy(proxy))
            .build_as_child(&self.window)
            .expect("创建弹窗 WebView 失败");
        self.dialog = Some(wv);
        self.relayout();
    }

    /// 关闭并销毁当前弹窗。
    fn close_dialog(&mut self) {
        self.dialog = None;
    }

    /// 导出笔记到本地 Markdown 文件。
    fn export_note(&self, filename: &str, content: &str) {
        let dialog = rfd::FileDialog::new()
            .set_title(text().tips_export_note)
            .set_file_name(filename)
            .add_filter("Markdown", &["md"]);
        if let Some(path) = dialog.save_file() {
            let _ = std::fs::write(path, content);
        }
    }

    /// 保存抓取到的当前章正文到调试文件，并在状态栏提示字数（原型）。
    fn save_captured_text(&mut self, text: &str) {
        let dir = Preferences::config_dir();
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("captured_chapter.txt");
        let _ = std::fs::write(&path, text);
        let count = text.chars().filter(|c| !c.is_whitespace()).count();
        self.status_text = format!("已抓取正文 {} 字", count);
        self.flipping = false;

        // 逐章连读：下一章正文就绪后自动续读。
        if self.pending_next && !text.is_empty() {
            self.pending_next = false;
            self.reader.reload_tts();
            self.reader.set_tts_rate(self.prefs.tts_rate);
            self.reader.listen();
            self.listening = true;
        }
        self.refresh_shell();
    }

    /// 按窗口尺寸重新排布各子 WebView。
    fn relayout(&mut self) {
        let size = self.window.inner_size();
        let scale = self.window.scale_factor();
        let width = size.width as f64 / scale;
        let height = size.height as f64 / scale;

        let toolbar_visible = self.prefs.pinned;
        let reader_top = if toolbar_visible { TOOLBAR_HEIGHT } else { 0.0 };
        let reader_height = (height - reader_top - STATUSBAR_HEIGHT).max(0.0);

        // 工具栏条：隐藏时收缩到零矩形，不占用空间、不拦截事件。
        if toolbar_visible {
            let _ = self
                .toolbar
                .set_bounds(rect(0.0, 0.0, width, TOOLBAR_HEIGHT));
        } else {
            let _ = self.toolbar.set_bounds(rect(0.0, 0.0, 0.0, 0.0));
        }

        // 内容页：铺满中间区域，直接接收点击与滚动。
        let _ = self
            .reader
            .webview()
            .set_bounds(rect(0.0, reader_top, width, reader_height));

        // 状态栏条：底部。
        let _ = self.statusbar.set_bounds(rect(
            0.0,
            height - STATUSBAR_HEIGHT,
            width,
            STATUSBAR_HEIGHT,
        ));

        // 弹窗：铺满全屏（模态遮挡）。
        if let Some(d) = &self.dialog {
            let _ = d.set_bounds(rect(0.0, 0.0, width, height));
        }
    }

    /// 推送最新状态到工具栏与状态栏。
    fn refresh_shell(&self) {
        let speed_text = text()
            .tips_speed
            .replace("{}", &self.prefs.speed.to_string());

        let toolbar_state = json!({
            "auto": self.prefs.scrollable,
            "listen": self.listening,
            "pinned": self.prefs.pinned,
        });
        let _ = self
            .toolbar
            .evaluate_script(&format!("App.update({toolbar_state});"));

        let status_state = json!({
            "status": self.status_text,
            "url": self.reader.url(),
            "speed_text": speed_text,
        });
        let _ = self
            .statusbar
            .evaluate_script(&format!("App.update({status_state});"));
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
