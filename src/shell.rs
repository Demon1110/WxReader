//! 外壳 WebView 页面：顶部工具栏、底部状态栏与模态对话框面板。
//!
//! 外壳 WebView 透明覆盖在内容 WebView 之上，仅顶部/底部区域接收交互，
//! 中间区域完全透出下方的微信读书页面。

use crate::assets;
use crate::config::Preferences;
use crate::i18n::text;

/// 工具栏按钮描述。
struct ToolButton {
    action: &'static str,
    icon: &'static str,
    label: &'static str,
    tooltip: &'static str,
    checkable: bool,
}

fn buttons() -> Vec<ToolButton> {
    let t = text();
    vec![
        ToolButton {
            action: "help",
            icon: "help",
            label: t.toolbar_help,
            tooltip: t.tooltip_help,
            checkable: false,
        },
        ToolButton {
            action: "about",
            icon: "brand-github",
            label: t.toolbar_about,
            tooltip: t.tooltip_about,
            checkable: false,
        },
        ToolButton {
            action: "sponsor",
            icon: "coffee",
            label: t.toolbar_sponsor,
            tooltip: t.tooltip_sponsor,
            checkable: false,
        },
        ToolButton {
            action: "home",
            icon: "home-heart",
            label: t.toolbar_back_home,
            tooltip: t.tooltip_back_home,
            checkable: false,
        },
        ToolButton {
            action: "refresh",
            icon: "refresh",
            label: t.toolbar_refresh,
            tooltip: t.tooltip_refresh,
            checkable: false,
        },
        ToolButton {
            action: "pinned",
            icon: "pinned-off",
            label: t.toolbar_pinned,
            tooltip: t.tooltip_pinned,
            checkable: false,
        },
        ToolButton {
            action: "export",
            icon: "markdown",
            label: t.toolbar_export,
            tooltip: t.tooltip_export,
            checkable: false,
        },
        ToolButton {
            action: "theme",
            icon: "sun",
            label: t.toolbar_theme,
            tooltip: t.tooltip_theme,
            checkable: false,
        },
        ToolButton {
            action: "auto",
            icon: "arrow-autofit-down",
            label: t.toolbar_auto,
            tooltip: t.tooltip_auto,
            checkable: true,
        },
        ToolButton {
            action: "fullscreen",
            icon: "arrows-maximize",
            label: t.toolbar_fullscreen,
            tooltip: t.tooltip_fullscreen,
            checkable: false,
        },
        ToolButton {
            action: "options",
            icon: "settings",
            label: t.toolbar_profile,
            tooltip: t.tooltip_profile,
            checkable: false,
        },
        ToolButton {
            action: "speed_down",
            icon: "chevrons-left",
            label: t.toolbar_speed_dw,
            tooltip: t.tooltip_speed_dw,
            checkable: false,
        },
        ToolButton {
            action: "speed_up",
            icon: "chevrons-right",
            label: t.toolbar_speed_up,
            tooltip: t.tooltip_speed_up,
            checkable: false,
        },
        ToolButton {
            action: "timing",
            icon: "timing",
            label: t.toolbar_timing,
            tooltip: t.tooltip_timing,
            checkable: false,
        },
        ToolButton {
            action: "quit",
            icon: "logout",
            label: t.toolbar_quit,
            tooltip: t.tooltip_quit,
            checkable: false,
        },
    ]
}

/// 生成单个工具栏按钮的 HTML。
fn render_button(btn: &ToolButton) -> String {
    let icon = assets::svg(btn.icon);
    let checkable = if btn.checkable { " checkable" } else { "" };
    format!(
        r#"<button type="button" class="tb-btn{checkable}" data-action="{action}" title="{tooltip}">
  <span class="tb-icon">{icon}</span>
  <span class="tb-label">{label}</span>
</button>"#,
        action = btn.action,
        checkable = checkable,
        tooltip = btn.tooltip,
        icon = icon,
        label = btn.label
    )
}

/// 从完整 HTML 文档中提取 `<body>` 内部内容，并剥离 `<style>` 块。
///
/// 外壳面板是把文档片段嵌入同一页面，若保留 `<head>/<style>` 会被容错解析成可见文本；
/// 表格等基础样式由外壳 CSS 提供。
fn clean_html_doc(raw: &str) -> String {
    let body_start = raw
        .find("<body")
        .and_then(|i| raw[i..].find('>').map(|j| i + j + 1));
    let body_end = raw.rfind("</body>");
    let inner = match (body_start, body_end) {
        (Some(a), Some(b)) if b >= a => &raw[a..b],
        _ => raw,
    };

    let mut out = String::new();
    let mut rest = inner;
    while let Some(si) = rest.find("<style") {
        out.push_str(&rest[..si]);
        match rest[si..].find("</style>") {
            Some(ei) => rest = &rest[si + ei + 8..],
            None => rest = "",
        }
    }
    out.push_str(rest);
    out.trim().to_string()
}

/// 生成外壳完整 HTML 页面。
pub fn build_html(prefs: &Preferences) -> String {
    let t = text();
    let buttons_html = buttons()
        .iter()
        .map(render_button)
        .collect::<Vec<_>>()
        .join("\n");

    let speed_text = t.tips_speed.replace("{}", &prefs.speed.to_string());
    let wx_img = assets::data_url("img/wx_qrcode.jpg", "image/jpeg");
    let alipay_img = assets::data_url("img/alipay_qrcode.jpg", "image/jpeg");
    let help_html = clean_html_doc(&assets::read_text("html/help.html"));
    let about_html = clean_html_doc(&assets::read_text("html/about.html"));

    format!(
        r#"<!DOCTYPE html>
<html lang="zh-CN">
<head>
<meta charset="UTF-8" />
<meta name="viewport" content="width=device-width, initial-scale=1.0" />
<title>{app_name}</title>
<style>
  * {{ margin: 0; padding: 0; box-sizing: border-box; }}
  html, body {{ width: 100%; height: 100%; background: transparent; font-family: "微软雅黑", "Segoe UI", sans-serif; }}
  body {{ display: flex; flex-direction: column; overflow: hidden; user-select: none; }}

  /* 工具栏 */
  #toolbar {{
    height: 54px; background: #ffffff; border-bottom: 1px solid #ececec;
    display: flex; align-items: center; gap: 2px; padding: 0 6px; flex: none;
  }}
  body.toolbar-hidden #toolbar {{ display: none; }}
  .tb-btn {{
    border: none; background: transparent; border-radius: 6px; cursor: pointer;
    display: flex; flex-direction: column; align-items: center; justify-content: center;
    min-width: 52px; height: 44px; padding: 2px 4px; color: #333;
  }}
  .tb-btn:hover {{ background: #f1f1f1; }}
  .tb-btn.active {{ background: #e8f3ff; color: #1677ff; }}
  .tb-icon {{ display: inline-flex; width: 20px; height: 20px; }}
  .tb-icon svg {{ width: 20px; height: 20px; }}
  .tb-label {{ font-size: 12px; line-height: 14px; margin-top: 2px; }}

  /* 中间透出区 */
  #spacer {{ flex: 1; background: transparent; }}

  /* 状态栏 */
  #statusbar {{
    height: 28px; background: #f0f0f0; border-top: 1px solid #e4e4e4;
    display: flex; align-items: center; gap: 8px; padding: 0 8px; flex: none;
    font-size: 12px; color: #444;
  }}
  #status {{ flex: 1; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }}
  #url {{ flex: 6; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; color: #666; }}
  #speed {{ flex: 1; text-align: right; white-space: nowrap; }}

  /* 模态对话框 */
  #mask {{
    position: fixed; inset: 0; background: rgba(0,0,0,.28); display: none;
    align-items: center; justify-content: center; z-index: 100;
  }}
  #mask.show {{ display: flex; }}
  #dialog {{
    background: #fff; border-radius: 10px; box-shadow: 0 10px 32px rgba(0,0,0,.24);
    min-width: 420px; max-width: 720px; max-height: 80vh; overflow: auto; padding: 18px 20px;
  }}
  #dialog h3 {{ font-size: 16px; margin-bottom: 12px; }}
  .row {{ display: flex; align-items: center; gap: 10px; margin: 10px 0; }}
  .row label {{ min-width: 84px; font-size: 13px; }}
  .row input[type=text], .row input[type=time] {{
    flex: 1; height: 30px; border: 1px solid #d9d9d9; border-radius: 6px; padding: 0 8px; font-size: 13px;
  }}
  .row input[type=number] {{ width: 90px; height: 30px; border: 1px solid #d9d9d9; border-radius: 6px; padding: 0 6px; }}
  .btn {{
    border: 1px solid #34a7ff; background: #f4f8f8; border-radius: 6px; min-width: 64px;
    min-height: 30px; padding: 0 12px; cursor: pointer; font-size: 13px; color: #333;
  }}
  .btn:hover {{ background: #e8f3ff; }}
  .dialog-actions {{ display: flex; justify-content: flex-end; gap: 10px; margin-top: 14px; }}
  #dialog-tip {{ font-size: 12px; min-height: 16px; }}
  #dialog-tip.ok {{ color: #2e9e5b; }}
  #dialog-tip.bad {{ color: #d4380d; }}
  .sponsor-imgs {{ display: flex; gap: 24px; justify-content: center; margin-top: 10px; }}
  .sponsor-imgs img {{ height: 300px; }}
  .sponsor-tip {{ text-align: center; font-size: 14px; margin-bottom: 8px; }}
  .help-body {{ font-size: 13px; line-height: 1.7; }}
  .help-body table {{ border-collapse: collapse; }}
  .help-body th, .help-body td {{ border: 1px solid #ccc; padding: 4px 10px; }}
  .about-body {{ font-size: 14px; line-height: 2; }}
  .about-body a {{ color: #1677ff; }}
</style>
</head>
<body>
  <div id="toolbar">
{buttons_html}
  </div>
  <div id="spacer"></div>
  <div id="statusbar">
    <span id="status"></span>
    <span id="url"></span>
    <span id="speed">{speed_text}</span>
  </div>

  <div id="mask">
    <div id="dialog"></div>
  </div>

  <div id="help-source" style="display:none">{help_html}</div>
  <div id="about-source" style="display:none">{about_html}</div>
  <div id="wx-img" style="display:none">{wx_img}</div>
  <div id="alipay-img" style="display:none">{alipay_img}</div>

<script>
(function () {{
  var currentKind = null;
  var dialog = document.getElementById('dialog');
  var mask = document.getElementById('mask');

  function ipc(msg) {{
    window.ipc.postMessage(JSON.stringify(msg));
  }}

  function esc(s) {{
    return String(s == null ? '' : s);
  }}

  function openMask() {{ mask.classList.add('show'); }}
  function closeMask() {{ mask.classList.remove('show'); currentKind = null; dialog.innerHTML = ''; }}

  function renderOptions(p) {{
    currentKind = 'options';
    dialog.innerHTML =
      '<h3>{options_title}</h3>' +
      '<div class="row"><label>{opt_speed}</label>' +
        '<input type="number" id="opt-speed" min="1" max="100" value="' + esc(p.speed) + '" title="{opt_speed_tip}"></div>' +
      '<div class="row"><label>{opt_step}</label>' +
        '<input type="number" id="opt-step" min="1" max="10" value="' + esc(p.step) + '" title="{opt_step_tip}"></div>' +
      '<div class="row"><label>{opt_notice}</label>' +
        '<input type="text" id="opt-url" placeholder="{opt_placeholder}" value="' + esc(p.notice_url) + '">' +
        '<button class="btn" id="opt-test">{opt_test}</button></div>' +
      '<div id="dialog-tip"></div>' +
      '<div class="dialog-actions"><button class="btn" id="opt-close">关闭</button>' +
      '<button class="btn" id="opt-save">保存</button></div>';

    document.getElementById('opt-test').onclick = function () {{
      ipc({{ cmd: 'test_api', url: document.getElementById('opt-url').value }});
    }};
    document.getElementById('opt-close').onclick = closeMask;
    document.getElementById('opt-save').onclick = function () {{
      var speed = parseInt(document.getElementById('opt-speed').value, 10) || 1;
      var step = parseInt(document.getElementById('opt-step').value, 10) || 1;
      ipc({{ cmd: 'options', speed: speed, step: step, notice_url: document.getElementById('opt-url').value }});
      closeMask();
    }};
  }}

  function toTime(ms) {{
    var total = Math.max(0, Math.floor(ms / 1000));
    var h = Math.floor(total / 3600);
    var m = Math.floor((total % 3600) / 60);
    var s = total % 60;
    function pad(n) {{ return (n < 10 ? '0' : '') + n; }}
    return pad(h) + ':' + pad(m) + ':' + pad(s);
  }}

  function renderTiming(p) {{
    currentKind = 'timing';
    dialog.innerHTML =
      '<h3>{timing_title}</h3>' +
      '<div class="row"><label>{timing_start}</label>' +
        '<input type="time" id="tm-start" step="1" value="' + esc(toTime(p.start)) + '"></div>' +
      '<div class="row"><label>{timing_stop}</label>' +
        '<input type="time" id="tm-stop" step="1" value="' + esc(toTime(p.stop)) + '"></div>' +
      '<div class="row"><label></label>' +
        '<label style="min-width:auto"><input type="checkbox" id="tm-every" ' + (p.every_day ? 'checked' : '') + '> {timing_every}</label></div>' +
      '<div class="dialog-actions"><button class="btn" id="tm-close">关闭</button>' +
      '<button class="btn" id="tm-save">保存</button></div>';

    document.getElementById('tm-close').onclick = closeMask;
    document.getElementById('tm-save').onclick = function () {{
      function secs(v) {{
        if (!v) return 0;
        var parts = v.split(':');
        var h = parseInt(parts[0], 10) || 0;
        var m = parseInt(parts[1], 10) || 0;
        var s = parseInt(parts[2], 10) || 0;
        return (h * 3600 + m * 60 + s) * 1000;
      }}
      ipc({{ cmd: 'timing', every_day: document.getElementById('tm-every').checked,
        start: secs(document.getElementById('tm-start').value),
        stop: secs(document.getElementById('tm-stop').value) }});
      closeMask();
    }};
  }}

  function renderSponsor() {{
    currentKind = 'sponsor';
    var wx = document.getElementById('wx-img').textContent;
    var alipay = document.getElementById('alipay-img').textContent;
    dialog.innerHTML =
      '<div class="sponsor-tip">{sponsor_tip}</div>' +
      '<div class="sponsor-imgs"><img src="' + wx + '" alt="微信收款码"><img src="' + alipay + '" alt="支付宝收款码"></div>' +
      '<div class="dialog-actions"><button class="btn" id="sp-close">关闭</button></div>';
    document.getElementById('sp-close').onclick = closeMask;
  }}

  function renderSource(kind) {{
    currentKind = kind;
    var src = document.getElementById(kind + '-source').textContent;
    var cls = kind === 'help' ? 'help-body' : 'about-body';
    dialog.innerHTML = '<div class="' + cls + '">' + src + '</div>' +
      '<div class="dialog-actions"><button class="btn" id="src-close">关闭</button></div>';
    document.getElementById('src-close').onclick = closeMask;
  }}

  window.App = {{
    update: function (state) {{
      document.getElementById('status').textContent = state.status || '';
      document.getElementById('url').textContent = state.url || '';
      document.getElementById('speed').textContent = state.speed_text || '';
      var autoBtn = document.querySelector('[data-action="auto"]');
      if (autoBtn) autoBtn.classList.toggle('active', !!state.auto);
      document.body.classList.toggle('toolbar-hidden', !state.pinned);
    }},
    openDialog: function (kind, payload) {{
      payload = payload || {{}};
      if (kind === 'options') renderOptions(payload);
      else if (kind === 'timing') renderTiming(payload);
      else if (kind === 'sponsor') renderSponsor();
      else if (kind === 'help') renderSource('help');
      else if (kind === 'about') renderSource('about');
      openMask();
    }},
    closeDialog: closeMask,
    setTestResult: function (ok) {{
      var tip = document.getElementById('dialog-tip');
      if (!tip) return;
      tip.className = ok ? 'ok' : 'bad';
      tip.textContent = ok ? 'OK' : 'BAD';
    }}
  }};

  document.querySelectorAll('.tb-btn').forEach(function (btn) {{
    btn.addEventListener('click', function () {{
      ipc({{ cmd: 'action', action: btn.dataset.action }});
    }});
  }});
}})();
</script>
</body>
</html>"#,
        app_name = t.app_name,
        buttons_html = buttons_html,
        speed_text = speed_text,
        options_title = t.toolbar_profile,
        opt_speed = t.options_speed,
        opt_speed_tip = t.options_tooltip_speed,
        opt_step = t.options_step,
        opt_step_tip = t.options_tooltip_step,
        opt_notice = t.options_finished_notice,
        opt_placeholder = t.options_finished_placeholder,
        opt_test = t.options_api_test,
        timing_title = t.toolbar_timing,
        timing_start = t.timing_start,
        timing_stop = t.timing_stop,
        timing_every = t.timing_every_day,
        sponsor_tip = t.notice_sponsor,
    )
}
