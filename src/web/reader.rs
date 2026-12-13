//! 内容 WebView（微信读书页面）封装。
//!
//! 负责注入桥接垫片与原注入脚本，向上暴露滚动、翻章、导出笔记、
//! 切换主题等 JS 调用，以及页面地址与加载状态判断。

use crate::web::assets;
use wry::WebView;

/// 微信读书首页地址。
pub const HOME_PAGE: &str = "https://weread.qq.com";
/// 阅读页地址前缀。
pub const BOOK_PAGE: &str = "https://weread.qq.com/web/reader/";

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
  window.sendTtsFinished = function () {
    send({ cmd: "tts_finished" });
  };
  // 上报窗口级快捷键（F1-F12、=、-、Alt+Q 等），由 Rust 侧映射为动作。
  document.addEventListener("keydown", function (e) {
    var key = e.keyCode || e.which || 0;
    send({ cmd: "shortcut", key: key });
  });
})();
"#
    .to_string()
}

/// 完整初始化脚本：垫片 + 原 `inject.js`。
pub fn initialization_script() -> String {
    format!("{}\n{}", bridge_shim(), assets::inject_script())
}

/// 判断是否为阅读页地址。
pub fn is_book_url(url: &str) -> bool {
    url.starts_with(BOOK_PAGE)
}

/// 内容 WebView 包装。
pub struct ReaderView {
    webview: WebView,
    /// 页面是否已加载完成（对齐原 `ClientHandler.is_ready`）。
    ready: bool,
}

impl ReaderView {
    pub fn new(webview: WebView) -> Self {
        Self {
            webview,
            ready: false,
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

    /// 是否处于阅读页。
    pub fn is_reading(&self) -> bool {
        is_book_url(&self.url())
    }

    /// 执行 JS。
    pub fn eval(&self, js: &str) {
        let _ = self.webview.evaluate_script(js);
    }

    /// 回到首页。
    pub fn load_home(&self) {
        let _ = self.webview.load_url(HOME_PAGE);
    }

    /// 刷新页面。
    pub fn reload(&self) {
        let _ = self.webview.reload();
    }

    /// 执行滚动（原 `doScroll`）。
    pub fn do_scroll(&self, speed: i32) {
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

    /// 设置听读语速（0.5–2.0）。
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
