//! 应用主流程：主窗口、外壳/内容双 WebView、事件循环、动作分发。

use std::time::Duration;

use serde_json::json;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{EventLoopBuilder, EventLoopProxy};
use tao::window::{Fullscreen, Window, WindowBuilder};
use wry::{PageLoadEvent, Rect, WebView, WebViewBuilder};

use crate::assets;
use crate::bridge::{self, reader_action, ActionKind, IpcMessage};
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
    shell: WebView,
    reader: ReaderView,
    status_text: String,
    /// 托盘图标句柄；持有以避免被 drop 后图标移除。
    _tray: Option<tray_icon::TrayIcon>,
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

    // 内容 WebView：微信读书页面（先创建，位于下层）。
    let start_url = if prefs.latest_url.starts_with("chrome-error://") {
        crate::reader::HOME_PAGE.to_string()
    } else {
        prefs.latest_url.clone()
    };
    let reader_proxy = proxy.clone();
    let load_proxy = proxy.clone();
    let reader_webview = WebViewBuilder::new()
        .with_url(start_url)
        .with_initialization_script(reader::initialization_script())
        .with_ipc_handler(move |req: wry::http::Request<String>| {
            let _ = reader_proxy.send_event(AppEvent::Ipc(req.body().clone()));
        })
        .with_on_page_load_handler(move |event, url| {
            let _ = load_proxy.send_event(AppEvent::PageLoad(event, url));
        })
        .build_as_child(&window)
        .expect("创建内容 WebView 失败");

    // 外壳 WebView：工具栏 + 状态栏，透明覆盖在内容页之上（后创建，位于上层）。
    let shell_html = shell::build_html(&prefs);
    let shell_proxy = proxy.clone();
    let shell = WebViewBuilder::new()
        .with_transparent(true)
        .with_html(shell_html)
        .with_ipc_handler(move |req: wry::http::Request<String>| {
            let _ = shell_proxy.send_event(AppEvent::Ipc(req.body().clone()));
        })
        .build_as_child(&window)
        .expect("创建外壳 WebView 失败");

    let tray = crate::tray::build(proxy.clone());

    let mut app = App {
        proxy: proxy.clone(),
        prefs,
        window,
        shell,
        reader: ReaderView::new(reader_webview),
        status_text: String::new(),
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
                let _ = self
                    .shell
                    .evaluate_script(&format!("App.setTestResult({ok});"));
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
                reader_action::SCROLL_TO_END => self.on_scroll_to_end(),
                reader_action::READING_FINISHED => self.on_reading_finished(),
                _ => {}
            },
            IpcMessage::Options {
                speed,
                step,
                notice_url,
            } => {
                self.prefs.speed = Preferences::clamp_speed(speed);
                self.prefs.step = Preferences::clamp_step(step);
                self.prefs.notice_url = notice_url;
                let _ = self.prefs.save();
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
            }
            IpcMessage::TestApi { url } => {
                let proxy_clone = self.proxy.clone();
                std::thread::spawn(move || {
                    let ok = notify::http_get(&url);
                    let _ = proxy_clone.send_event(AppEvent::TestApiResult(ok));
                });
            }
        }
    }

    /// 工具栏/快捷键动作分发，对齐原 `WindowView` 各 `onToolbar*`。
    fn dispatch(&mut self, action: ActionKind) {
        match action {
            ActionKind::Help => self.open_dialog("help", None),
            ActionKind::About => self.open_dialog("about", None),
            ActionKind::Sponsor => self.open_dialog("sponsor", None),
            ActionKind::Home => self.reader.load_home(),
            ActionKind::Refresh => self.reader.reload(),
            ActionKind::Pinned => {
                self.prefs.pinned = !self.prefs.pinned;
                let _ = self.prefs.save();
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
            ActionKind::Fullscreen => self.toggle_fullscreen(),
            ActionKind::Options => {
                let payload = json!({
                    "speed": self.prefs.speed,
                    "step": self.prefs.step,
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

    /// 滚动到底部：若处于阅读页且已加载，则翻下一章。
    fn on_scroll_to_end(&mut self) {
        if self.reader.is_reading() && self.reader.is_ready() {
            self.reader.next_chapter();
        }
    }

    /// 全书读完：停止自动阅读、提示音、请求通知接口。
    fn on_reading_finished(&mut self) {
        self.prefs.scrollable = false;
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

    /// 打开外壳模态对话框。
    fn open_dialog(&self, kind: &str, payload: Option<serde_json::Value>) {
        let payload = payload.unwrap_or(json!({}));
        let js = format!("App.openDialog({kind:?}, {payload});");
        let _ = self.shell.evaluate_script(&js);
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

    /// 按窗口尺寸重新排布两个 WebView。
    fn relayout(&mut self) {
        let size = self.window.inner_size();
        let scale = self.window.scale_factor();
        let width = size.width as f64 / scale;
        let height = size.height as f64 / scale;

        let _ = self.shell.set_bounds(Rect {
            position: tao::dpi::Position::Logical(tao::dpi::LogicalPosition::new(0.0, 0.0)),
            size: tao::dpi::Size::Logical(tao::dpi::LogicalSize::new(width, height)),
        });
        let _ = self.reader.webview().set_bounds(Rect {
            position: tao::dpi::Position::Logical(tao::dpi::LogicalPosition::new(
                0.0,
                TOOLBAR_HEIGHT,
            )),
            size: tao::dpi::Size::Logical(tao::dpi::LogicalSize::new(
                width,
                (height - TOOLBAR_HEIGHT - STATUSBAR_HEIGHT).max(0.0),
            )),
        });
    }

    /// 推送最新状态到外壳页面。
    fn refresh_shell(&self) {
        let speed_text = text()
            .tips_speed
            .replace("{}", &self.prefs.speed.to_string());
        let state = json!({
            "status": self.status_text,
            "url": self.reader.url(),
            "speed_text": speed_text,
            "auto": self.prefs.scrollable,
            "pinned": self.prefs.pinned,
        });
        let _ = self.shell.evaluate_script(&format!("App.update({state});"));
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
