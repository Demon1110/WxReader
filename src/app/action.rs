//! 应用行为：动作分发、自动阅读、听读连读、翻章、弹窗与笔记导出。

use std::time::Duration;

use serde_json::json;
use tao::window::Fullscreen;
use wry::WebViewBuilder;

use crate::app::{ipc_proxy, App, AppEvent};
use crate::core::bridge::{ActionKind, EpubBookPayload, SettingsPayload};
use crate::core::config::Preferences;
use crate::core::i18n::text;
use crate::core::notify;
use crate::web::shell;
use crate::web::userscript::runtime;
use crate::web::userscript::ScriptRegistry;

/// 新建脚本弹框中预填的样例：注册一个页面 fetch 请求/响应拦截器。
const SCRIPT_SAMPLE: &str = "\
// 在请求到达服务器之前，调用此函数，您可以在此处修改请求数据
// e.g. Add/Update/Remove：Queries、Headers、Body
GM.registerInterceptor({
  onRequest: async function (context, request) {
    console.log(request.url);
    // request.queries[\"name\"] = \"value\";
    // request.headers[\"X-New-Headers\"] = \"My-Value\";
    // request.body = await fetch(\"https://www.baidu.com/\").then(r => r.text());
    return request;
  },
  // You can modify the Response Data here before it goes to the client
  onResponse: async function (context, request, response) {
    // response.headers[\"Name\"] = \"Value\";
    // response.statusCode = 200;
    // var body = JSON.parse(response.body);
    // body[\"key\"] = \"value\";
    // response.body = JSON.stringify(body);
    return response;
  }
});";

impl App {
    /// 工具栏/快捷键动作分发，对齐原 `WindowView` 各 `onToolbar*`。
    pub(crate) fn dispatch(&mut self, action: ActionKind) {
        match action {
            ActionKind::Help => self.open_dialog("help", None),
            ActionKind::About => self.open_dialog("about", None),
            ActionKind::Sponsor => self.open_dialog("sponsor", None),
            ActionKind::Home => self.reader.load_home(&self.settings.reader.home_url),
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
                let payload = self.build_settings_payload();
                self.open_dialog("settings", Some(payload));
            }
            ActionKind::SpeedDown => {
                self.prefs.speed = self
                    .settings
                    .reader
                    .clamp_speed(self.prefs.speed - self.prefs.step);
                let _ = self.prefs.save();
                self.reader.do_scroll(self.prefs.speed);
                self.refresh_shell();
            }
            ActionKind::SpeedUp => {
                self.prefs.speed = self
                    .settings
                    .reader
                    .clamp_speed(self.prefs.speed + self.prefs.step);
                let _ = self.prefs.save();
                self.reader.do_scroll(self.prefs.speed);
                self.refresh_shell();
            }
            ActionKind::Timing => {
                let payload = self.build_settings_payload();
                self.open_dialog("settings", Some(payload));
            }
            ActionKind::DevTools => self.reader.open_devtools(),
            ActionKind::Download => self.export_book_epub(),
            ActionKind::Quit => self.quit(),
        }
    }

    /// 切换自动阅读状态。
    pub(crate) fn toggle_auto(&mut self) {
        self.prefs.scrollable = !self.prefs.scrollable;
        let _ = self.prefs.save();
        if !self.prefs.scrollable {
            self.status_text.clear();
        }
        self.reader.do_scroll(self.prefs.speed);
        self.refresh_shell();
    }

    /// 切换语音听读（播放/暂停）。
    pub(crate) fn toggle_listen(&mut self) {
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
    pub(crate) fn on_scroll_to_end(&mut self) {
        if !self.reader.is_reading() || !self.reader.is_ready() {
            return;
        }
        if self.flipping || self.pending_next {
            return;
        }
        self.next_chapter();
    }

    /// 翻到下一章：调用页面已注入的 `nextChapter()`，由页面自身逻辑翻章；
    /// 末章判定在 JS 内完成，并经 `ReadingFinished` 上报收尾。
    pub(crate) fn next_chapter(&mut self) {
        self.listening = false;
        self.flipping = true;
        self.reader.eval("nextChapter();");
        let proxy = self.proxy.clone();
        let wait_secs = self.settings.timing.chapter_wait_secs;
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(wait_secs));
            let _ = proxy.send_event(AppEvent::FlipDone);
        });
        self.refresh_shell();
    }

    /// 本章朗读结束：若处于听读会话，则标记待续读并翻到下一章。
    pub(crate) fn on_tts_finished(&mut self) {
        if !self.listening {
            return;
        }
        self.pending_next = true;
        self.next_chapter();
    }

    /// 全书读完：停止自动阅读、提示音、请求通知接口。
    pub(crate) fn on_reading_finished(&mut self) {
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
        let ua = self.settings.userscript.user_agent.clone();
        if !url.is_empty() {
            std::thread::spawn(move || {
                notify::http_get(&url, &ua);
            });
        }
    }

    /// 自动阅读节拍：按当前速度滚动。
    pub(crate) fn on_reading_tick(&mut self) {
        if !self.prefs.scrollable {
            return;
        }
        self.reader.do_scroll(self.prefs.speed);
    }

    /// 定时检查：到达开始/结束时间时切换自动阅读。
    pub(crate) fn on_timing_tick(&mut self) {
        if !self.prefs.timing_every_day {
            return;
        }
        let now = super::today_msecs();
        let start = self.prefs.timing_start;
        let stop = self.prefs.timing_stop;
        let should_toggle =
            (now == start && !self.prefs.scrollable) || (now == stop && self.prefs.scrollable);
        if should_toggle {
            self.toggle_auto();
        }
    }

    /// 切换全屏。
    pub(crate) fn toggle_fullscreen(&mut self) {
        if self.window.fullscreen().is_some() {
            self.window.set_fullscreen(None);
        } else {
            self.window
                .set_fullscreen(Some(Fullscreen::Borderless(None)));
        }
    }

    /// 托盘点击：从最小化/隐藏状态恢复并聚焦主窗口。
    pub(crate) fn activate_window(&mut self) {
        if self.window.is_minimized() {
            self.window.set_minimized(false);
        }
        self.window.set_visible(true);
        self.window.set_focus();
    }

    /// 打开模态弹窗：新建独立 WebView 铺满；关闭时销毁。
    pub(crate) fn open_dialog(&mut self, kind: &str, payload: Option<serde_json::Value>) {
        let payload = payload.unwrap_or(json!({}));
        let html = shell::build_dialog_html(kind, &payload);
        let proxy = self.proxy.clone();
        let wv = WebViewBuilder::new_with_web_context(&mut self.web_context)
            .with_html(html)
            .with_ipc_handler(ipc_proxy(proxy))
            .build_as_child(&self.window)
            .expect("创建弹窗 WebView 失败");
        self.dialog = Some(wv);
        self.relayout();
    }

    /// 关闭并销毁当前弹窗。
    pub(crate) fn close_dialog(&mut self) {
        self.dialog = None;
    }

    /// 导出笔记到本地 Markdown 文件。
    pub(crate) fn export_note(&self, filename: &str, content: &str) {
        let dialog = rfd::FileDialog::new()
            .set_title(text().tips_export_note)
            .set_file_name(filename)
            .add_filter("Markdown", &["md"]);
        if let Some(path) = dialog.save_file() {
            let _ = std::fs::write(path, content);
        }
    }

    /// 触发全书 EPUB 导出：阅读页通知注入脚本抓取目录与逐章正文，回传后组包落盘。
    pub(crate) fn export_book_epub(&mut self) {
        if !self.reader.is_reading() {
            self.status_text = text().tips_download_home.to_string();
            self.refresh_shell();
            return;
        }
        if !self.reader.is_ready() {
            self.status_text = text().tips_download_empty.to_string();
            self.refresh_shell();
            return;
        }
        self.reader.eval("exportBookEpub();");
    }

    /// 接收页面回传的全书载荷，组装 EPUB 并经保存对话框落盘。
    pub(crate) fn receive_epub_book(&mut self, json: &str) {
        let payload: EpubBookPayload = match serde_json::from_str(json) {
            Ok(p) => p,
            Err(e) => {
                crate::core::log::error(&format!("EPUB 载荷解析失败: {e}"));
                self.status_text = "导出数据解析失败".to_string();
                self.refresh_shell();
                return;
            }
        };
        if payload.chapters.is_empty() {
            self.status_text = text().tips_download_empty.to_string();
            self.refresh_shell();
            return;
        }

        let cover = fetch_cover_image(&payload.cover);
        if cover.is_some() {
            crate::core::log::info("EPUB 封面已获取并将内嵌");
        } else if !payload.cover.is_empty() {
            crate::core::log::warn("EPUB 封面下载失败，将不含封面");
        }
        let epub = crate::core::epub::build_epub(&payload, cover.as_ref());
        let default_name = format!("{}.epub", sanitize_filename(&payload.title));
        let dialog = rfd::FileDialog::new()
            .set_title(text().tips_epub_done)
            .set_file_name(&default_name)
            .add_filter("EPUB", &["epub"]);
        if let Some(path) = dialog.save_file() {
            let _ = std::fs::write(&path, &epub);
            let count = payload.chapters.len();
            self.status_text = format!("{}（{} 章）", text().tips_epub_done, count);
            crate::core::log::info(&format!("EPUB 已导出: {}（{count} 章，{} 字节）", path.display(), epub.len()));
        } else {
            self.status_text = "已取消保存".to_string();
        }
        self.refresh_shell();
    }

    /// 保存抓取到的当前章正文到调试文件，并在状态栏提示字数（原型）。
    pub(crate) fn save_captured_text(&mut self, text: &str) {        let dir = Preferences::config_dir();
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

    /// 组装设置面板回填数据（运行时偏好 + 高级配置）。
    fn build_settings_payload(&self) -> serde_json::Value {
        let r = &self.settings.reader;
        json!({
            "speed": self.prefs.speed,
            "step": self.prefs.step,
            "tts_rate": self.prefs.tts_rate,
            "notice_url": self.prefs.notice_url,
            "timing_every_day": self.prefs.timing_every_day,
            "timing_start": self.prefs.timing_start,
            "timing_stop": self.prefs.timing_stop,
            "default_speed": r.default_speed,
            "default_step": r.default_step,
            "default_tts_rate": r.default_tts_rate,
            "speed_range": r.speed_range,
            "step_range": r.step_range,
            "rate_range": r.tts_rate_range,
            "reading_tick_ms": self.settings.timing.reading_tick_ms,
            "check_tick_ms": self.settings.timing.check_tick_ms,
            "chapter_wait_secs": self.settings.timing.chapter_wait_secs,
            "home_url": r.home_url,
            "book_url_prefix": r.book_url_prefix,
            "api_enabled": self.settings.api.enabled,
            "api_host": self.settings.api.host,
            "api_port": self.settings.api.port,
            "cdp_host": self.settings.cdp.host,
            "cdp_port": self.settings.cdp.port,
            "scripts": self.scripts.summaries(),
            "scripts_enabled": self.settings.userscript.enabled,
            "script_sample": SCRIPT_SAMPLE,
            "menu_commands": self
                .menu_commands
                .iter()
                .map(|(id, c)| {
                    json!({ "id": id, "text": c.text, "script": c.script })
                })
                .collect::<Vec<_>>(),
        })
    }

    /// 应用设置面板提交：先更新高级配置并写回 `config.yaml`，再校正并落盘偏好。
    pub(crate) fn apply_settings(&mut self, p: SettingsPayload) {
        let speed_range = normalize_i32_range(p.speed_range);
        let step_range = normalize_i32_range(p.step_range);
        let rate_range = normalize_f64_range(p.rate_range);

        let reader = &mut self.settings.reader;
        reader.speed_range = speed_range;
        reader.step_range = step_range;
        reader.tts_rate_range = rate_range;
        reader.default_speed = reader.clamp_speed(p.default_speed);
        reader.default_step = reader.clamp_step(p.default_step);
        reader.default_tts_rate = reader.clamp_rate(p.default_tts_rate);
        reader.home_url = p.home_url.trim().to_string();
        reader.book_url_prefix = p.book_url_prefix.trim().to_string();

        self.settings.timing.reading_tick_ms = p.reading_tick_ms.max(1);
        self.settings.timing.check_tick_ms = p.check_tick_ms.max(1);
        self.settings.timing.chapter_wait_secs = p.chapter_wait_secs;

        self.settings.api.enabled = p.api_enabled;
        self.settings.api.host = p.api_host.trim().to_string();
        self.settings.api.port = p.api_port;
        self.settings.cdp.host = p.cdp_host.trim().to_string();
        self.settings.cdp.port = p.cdp_port;
        let _ = self.settings.save();

        self.prefs.speed = self.settings.reader.clamp_speed(p.speed);
        self.prefs.step = self.settings.reader.clamp_step(p.step);
        self.prefs.tts_rate = self.settings.reader.clamp_rate(p.tts_rate);
        self.prefs.notice_url = p.notice_url.trim().to_string();
        self.prefs.timing_every_day = p.timing_every_day;
        self.prefs.timing_start = p.timing_start;
        self.prefs.timing_stop = p.timing_stop;
        let _ = self.prefs.save();

        self.close_dialog();
        self.refresh_shell();
    }

    /// 触发脚本经 `GM_registerMenuCommand` 注册的菜单命令；回调在页面垫片中执行。
    pub(crate) fn trigger_menu_command(&mut self, id: &str) {
        if !self.menu_commands.contains_key(id) {
            return;
        }
        let key = serde_json::json!(id);
        let js = format!(
            "if (window.__wxMenu && window.__wxMenu[{key}]) {{ window.__wxMenu[{key}].fn(); }}"
        );
        self.reader.eval(&js);
    }

    /// SPA 路由切换后按当前页面重新装配匹配脚本；已执行脚本由垫片去重不重复跑。
    pub(crate) fn reassemble_scripts(&mut self) {
        let url = self.reader.url();
        let js = runtime::assemble(&self.scripts, &self.store, &self.settings, &url);
        if !js.is_empty() {
            self.reader.eval(&js);
        }
    }

    /// 重载脚本后，把最新脚本列表与菜单命令回填到脚本管理面板。
    pub(crate) fn refresh_script_panel(&mut self) {
        let payload = self.build_settings_payload();
        let scripts = payload.get("scripts").cloned().unwrap_or(json!([]));
        let menus = payload.get("menu_commands").cloned().unwrap_or(json!([]));
        let global = payload.get("scripts_enabled").cloned().unwrap_or(json!(true));
        if let Some(dialog) = &self.dialog {
            let js = format!(
                "if (window.App && window.App.refreshScripts) {{ window.App.refreshScripts({scripts}, {menus}, {global}); }}"
            );
            let _ = dialog.evaluate_script(&js);
        }
    }

    /// 打开脚本运行日志所在目录（资源管理器定位）。
    pub(crate) fn open_script_log(&mut self) {
        let dir = crate::core::log::log_path()
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(std::env::temp_dir);
        let _ = std::fs::create_dir_all(&dir);
        #[cfg(target_os = "windows")]
        {
            let _ = std::process::Command::new("explorer").arg(&dir).spawn();
        }
        #[cfg(target_os = "macos")]
        {
            let _ = std::process::Command::new("open").arg(&dir).spawn();
        }
        #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
        {
            let _ = std::process::Command::new("xdg-open").arg(&dir).spawn();
        }
        self.status_text = format!("日志目录: {}", dir.display());
        self.refresh_shell();
    }

    /// 在默认浏览器打开脚本开发文档（GitHub 仓库内的 dev.md）。
    pub(crate) fn open_script_doc(&mut self) {
        const DOC_URL: &str = "https://github.com/Demon1110/WxReader/blob/main/docs/userscript-dev.md";
        #[cfg(target_os = "windows")]
        {
            let _ = std::process::Command::new("cmd")
                .args(["/c", "start", "", DOC_URL])
                .spawn();
        }
        #[cfg(target_os = "macos")]
        {
            let _ = std::process::Command::new("open").arg(DOC_URL).spawn();
        }
        #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
        {
            let _ = std::process::Command::new("xdg-open").arg(DOC_URL).spawn();
        }
        self.status_text = "已打开脚本开发文档".to_string();
        self.refresh_shell();
    }

    /// 切换脚本总开关：写回配置并按配置重建注册表，随后重新装配页面脚本。
    pub(crate) fn toggle_script_global(&mut self, enabled: bool) {
        self.settings.userscript.enabled = enabled;
        let _ = self.settings.save();
        self.scripts = ScriptRegistry::load(&self.settings);
        crate::core::log::info(&format!(
            "脚本总开关 {}",
            if enabled { "启用" } else { "停用" }
        ));
        self.reassemble_scripts();
        self.refresh_script_panel();
    }

    /// 新建脚本并注册；失败原因回显到状态栏。
    pub(crate) fn add_script(&mut self, name: &str, url: &str, source: &str) {
        match self
            .scripts
            .add_script(&self.settings.userscript, name, url, source)
        {
            Ok(_) => {
                crate::core::log::info(&format!("已新建脚本: {name}"));
                self.status_text = format!("已添加脚本: {name}");
            }
            Err(e) => {
                crate::core::log::error(&format!("新建脚本失败: {e}"));
                self.status_text = format!("添加失败: {e}");
            }
        }
        self.refresh_script_panel();
    }

    /// 更新已有脚本；失败原因回显到状态栏。
    pub(crate) fn update_script(&mut self, id: &str, name: &str, url: &str, source: &str) {
        match self
            .scripts
            .update_script(&self.settings.userscript, id, name, url, source)
        {
            Ok(_) => {
                crate::core::log::info(&format!("已更新脚本: {name}"));
                self.status_text = format!("已更新脚本: {name}");
            }
            Err(e) => {
                crate::core::log::error(&format!("更新脚本失败: {e}"));
                self.status_text = format!("更新失败: {e}");
            }
        }
        self.refresh_script_panel();
    }

    /// 从本地文件导入脚本；失败原因回显到状态栏。
    pub(crate) fn import_script(&mut self) {
        let dialog = rfd::FileDialog::new().add_filter("用户脚本", &["user.js", "js"]);
        if let Some(path) = dialog.pick_file() {
            match self
                .scripts
                .import_script(&self.settings.userscript, &path)
            {
                Ok(_) => {
                    crate::core::log::info("脚本导入成功");
                    self.status_text = "脚本已导入".to_string();
                }
                Err(e) => {
                    crate::core::log::error(&format!("导入脚本失败: {e}"));
                    self.status_text = format!("导入失败: {e}");
                }
            }
        }
        self.refresh_script_panel();
    }
}

/// 保证整数区间 `min <= max`，颠倒时交换两端。
fn normalize_i32_range([a, b]: [i32; 2]) -> [i32; 2] {
    if a <= b { [a, b] } else { [b, a] }
}

/// 保证浮点区间 `min <= max`，颠倒时交换两端。
fn normalize_f64_range([a, b]: [f64; 2]) -> [f64; 2] {
    if a <= b { [a, b] } else { [b, a] }
}

/// 下载封面图字节；失败返回 `None`，不阻断整书导出。
fn fetch_cover_image(url: &str) -> Option<crate::core::epub::CoverImage> {
    if url.trim().is_empty() {
        return None;
    }
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .ok()?;
    let resp = client.get(url).send().ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let bytes = resp.bytes().ok()?.to_vec();
    if bytes.is_empty() {
        return None;
    }
    Some(crate::core::epub::CoverImage::from_bytes(bytes))
}

/// 清洗文件名中的非法字符与空白，避免落盘路径异常。
fn sanitize_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let trimmed = cleaned.trim_matches(|c: char| c == '.' || c == ' ');
    if trimmed.is_empty() { "未命名书籍".to_string() } else { trimmed.to_string() }
}
