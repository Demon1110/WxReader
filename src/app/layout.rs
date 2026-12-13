//! 窗口排布：子 WebView 矩形布局与状态推送。

use serde_json::json;

use crate::app::{rect, App};
use crate::core::i18n::text;

impl App {
    /// 按窗口尺寸重新排布各子 WebView。
    pub(crate) fn relayout(&mut self) {
        let size = self.window.inner_size();
        let scale = self.window.scale_factor();
        let width = size.width as f64 / scale;
        let height = size.height as f64 / scale;

        let toolbar_h = self.settings.layout.toolbar_height;
        let statusbar_h = self.settings.layout.statusbar_height;

        let toolbar_visible = self.prefs.pinned;
        let reader_top = if toolbar_visible { toolbar_h } else { 0.0 };
        let reader_height = (height - reader_top - statusbar_h).max(0.0);

        // 工具栏条：隐藏时收缩到零矩形，不占用空间、不拦截事件。
        if toolbar_visible {
            let _ = self.toolbar.set_bounds(rect(0.0, 0.0, width, toolbar_h));
        } else {
            let _ = self.toolbar.set_bounds(rect(0.0, 0.0, 0.0, 0.0));
        }

        // 内容页：铺满中间区域，直接接收点击与滚动。
        let _ = self
            .reader
            .webview()
            .set_bounds(rect(0.0, reader_top, width, reader_height));

        // 状态栏条：底部。
        let _ = self
            .statusbar
            .set_bounds(rect(0.0, height - statusbar_h, width, statusbar_h));

        // 弹窗：铺满全屏（模态遮挡）。
        if let Some(d) = &self.dialog {
            let _ = d.set_bounds(rect(0.0, 0.0, width, height));
        }
    }

    /// 推送最新状态到工具栏与状态栏。
    pub(crate) fn refresh_shell(&self) {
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
}
