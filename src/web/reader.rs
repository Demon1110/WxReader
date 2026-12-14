//! 内容 WebView（微信读书页面）封装。
//!
//! 负责注入桥接垫片与原注入脚本，向上暴露滚动、翻章、导出笔记、
//! 切换主题等 JS 调用，以及页面地址与加载状态判断。

use crate::web::assets;
use wry::WebView;

/// 注入垫片：把原 Python 绑定方法转发到 Rust IPC。
fn bridge_shim() -> String {
    r#"(function () {
  function send(msg) {
    window.ipc.postMessage(JSON.stringify(msg));
  }
  window.updateState = function (state) {
    send({ cmd: "state", text: String(state == null ? "" : state) });
  };
  window.sendAction = function (act) {
    send({ cmd: "reader_action", action: Number(act) });
  };
  window.savedNotes = function (filename, content) {
    send({ cmd: "note", filename: String(filename), content: String(content) });
  };
  window.sendChapterText = function (text) {
    send({ cmd: "chapter_text", text: String(text == null ? "" : text) });
  };
  window.sendEpubBook = function (json) {
    send({ cmd: "epub_book", json: String(json == null ? "" : json) });
  };
  window.sendTtsFinished = function () {
    send({ cmd: "tts_finished" });
  };
  // 上报窗口级快捷键（F1-F12、=、-、Alt+Q 等），由 Rust 侧映射为动作。
  document.addEventListener("keydown", function (e) {
    var key = e.keyCode || e.which || 0;
    // 应用接管的功能键：阻止浏览器默认行为，避免与原生快捷键冲突。
    var handled = (key >= 112 && key <= 123) || key === 187 || key === 189 || (key === 81 && e.altKey);
    if (handled) { e.preventDefault(); }
    send({ cmd: "shortcut", key: key, shift: e.shiftKey });
  });
})();
"#
    .to_string()
}

/// 完整初始化脚本：垫片 + 原 `inject.js`。
pub fn initialization_script() -> String {
    // 段间强制分号终止，避免上一段缺分号时被下一段 IIFE 开头 `(function` 连成函数调用。
    format!("{};\n{}", bridge_shim(), assets::inject_script())
}

/// 内容 WebView 包装。
pub struct ReaderView {
    webview: WebView,
    /// 页面是否已加载完成（对齐原 `ClientHandler.is_ready`）。
    ready: bool,
    /// 阅读页地址前缀（来自全局配置 `reader.book_url_prefix`）。
    book_prefix: String,
}

impl ReaderView {
    pub fn new(webview: WebView, book_prefix: String) -> Self {
        Self {
            webview,
            ready: false,
            book_prefix,
        }
    }

    pub fn set_ready(&mut self, ready: bool) {
        self.ready = ready;
    }

    pub fn is_ready(&self) -> bool {
        self.ready
    }

    /// 当前页面地址。
    pub fn url(&self) -> String {
        self.webview.url().unwrap_or_default()
    }

    /// 判断是否为阅读页地址。
    pub fn is_book_url(&self, url: &str) -> bool {
        url.starts_with(&self.book_prefix)
    }

    /// 是否处于阅读页。
    pub fn is_reading(&self) -> bool {
        self.is_book_url(&self.url())
    }

    /// 执行 JS。
    pub fn eval(&self, js: &str) {
        let _ = self.webview.evaluate_script(js);
    }

    /// 打开 WebView DevTools 调试面板。
    pub fn open_devtools(&self) {
        self.webview.open_devtools();
    }

    /// 回到首页。
    pub fn load_home(&self, home_url: &str) {
        let _ = self.webview.load_url(home_url);
    }

    /// 刷新页面。
    pub fn reload(&self) {
        let _ = self.webview.reload();
    }

    /// 执行滚动（原 `doScroll`）；仅在阅读页生效，首页等其他页面不自动滚动。
    pub fn do_scroll(&self, speed: i32) {
        if !self.is_reading() {
            return;
        }
        self.eval(&format!("doScroll({speed});"));
    }

    /// 切换语音听读（播放/暂停）。
    pub fn listen(&self) {
        self.eval("ttsToggle();");
    }

    /// 停止朗读并清空段落缓存，翻章后续读前调用。
    pub fn reload_tts(&self) {
        self.eval("ttsReload();");
    }

    /// 导出笔记（原 `exportNotes`）。
    pub fn export_notes(&self) {
        self.eval("exportNotes();");
    }

    /// 设置听读语速（区间见全局配置 `reader.tts_rate_range`）。
    pub fn set_tts_rate(&self, rate: f64) {
        self.eval(&format!("ttsSetRate({rate});"));
    }

    /// 切换主题（原 `changeTheme`，原版本已标注暂不可用）。
    pub fn change_theme(&self) {
        self.eval("changeTheme();");
    }

    /// 暴露内部 WebView 引用（窗口布局调整等场景使用）。
    pub fn webview(&self) -> &WebView {
        &self.webview
    }
}
