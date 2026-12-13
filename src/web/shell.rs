//! 外壳页面：顶部工具栏条、底部状态栏条与按需弹出的模态弹窗。
//!
//! 外壳被拆成互不重叠的子 WebView：工具栏条与状态栏条分别只占自身矩形，
//! 中间区域完全留给内容页 WebView 直接接收点击与滚动；弹窗单独按需创建、
//! 关闭即销毁，平时不遮挡内容页。

use crate::core::config::Preferences;
use crate::core::i18n::text;
use crate::web::assets;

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
            action: "listen",
            icon: "player-play",
            label: t.toolbar_listen,
            tooltip: t.tooltip_listen,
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

/// 顶部工具栏条页面。
pub fn build_toolbar_html() -> String {
    let buttons_html = buttons()
        .iter()
        .map(render_button)
        .collect::<Vec<_>>()
        .join("\n");

    format!(
        r#"<!DOCTYPE html>
<html lang="zh-CN">
<head>
<meta charset="UTF-8" />
<title>{app_name}</title>
<style>
  * {{ margin: 0; padding: 0; box-sizing: border-box; }}
  html, body {{ width: 100%; height: 100%; background: transparent; font-family: "微软雅黑", "Segoe UI", sans-serif; }}
  body {{ display: flex; overflow: hidden; user-select: none; }}
  #toolbar {{
    height: 100%; background: #ffffff; border-bottom: 1px solid #ececec;
    min-width: 640px; max-width: 800px; width: 100%;
    display: flex; align-items: center; gap: 2px; padding: 0 6px;
    box-sizing: border-box;
  }}
  body.toolbar-hidden #toolbar {{ display: none; }}
  .tb-btn {{
    border: none; background: transparent; border-radius: 6px; cursor: pointer;
    display: flex; flex-direction: column; align-items: center; justify-content: center;
    flex: 1 1 0; min-width: 0; height: 44px; padding: 2px 4px; color: #333;
    white-space: nowrap;
  }}
  .tb-btn:hover {{ background: #f1f1f1; }}
  .tb-btn.active {{ background: #e8f3ff; color: #1677ff; }}
  .tb-icon {{ display: inline-flex; width: 20px; height: 20px; }}
  .tb-icon svg {{ width: 20px; height: 20px; }}
  .tb-label {{ font-size: 12px; line-height: 14px; margin-top: 2px; }}
</style>
</head>
<body>
  <div id="toolbar">
{buttons_html}
  </div>
<script>
(function () {{
  function ipc(msg) {{ window.ipc.postMessage(JSON.stringify(msg)); }}
  document.querySelectorAll('.tb-btn').forEach(function (btn) {{
    btn.addEventListener('click', function () {{ ipc({{ cmd: 'action', action: btn.dataset.action }}); }});
  }});
  window.App = {{
    update: function (state) {{
      var autoBtn = document.querySelector('[data-action="auto"]');
      if (autoBtn) autoBtn.classList.toggle('active', !!state.auto);
      var listenBtn = document.querySelector('[data-action="listen"]');
      if (listenBtn) listenBtn.classList.toggle('active', !!state.listen);
      document.body.classList.toggle('toolbar-hidden', !state.pinned);
    }}
  }};
}})();
</script>
</body>
</html>"#,
        app_name = text().app_name,
        buttons_html = buttons_html,
    )
}

/// 底部状态栏条页面。
pub fn build_statusbar_html(prefs: &Preferences) -> String {
    let t = text();
    let speed_text = t.tips_speed.replace("{}", &prefs.speed.to_string());
    format!(
        r#"<!DOCTYPE html>
<html lang="zh-CN">
<head>
<meta charset="UTF-8" />
<title>{app_name}</title>
<style>
  * {{ margin: 0; padding: 0; box-sizing: border-box; }}
  html, body {{ width: 100%; height: 100%; background: transparent; font-family: "微软雅黑", "Segoe UI", sans-serif; }}
  #statusbar {{
    height: 100%; background: #f0f0f0; border-top: 1px solid #e4e4e4;
    display: flex; align-items: center; gap: 8px; padding: 0 8px;
    font-size: 12px; color: #444;
  }}
  #status {{ flex: 1; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }}
  #url {{ flex: 6; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; color: #666; }}
  #speed {{ flex: 1; text-align: right; white-space: nowrap; }}
</style>
</head>
<body>
  <div id="statusbar">
    <span id="status"></span>
    <span id="url"></span>
    <span id="speed">{speed_text}</span>
  </div>
<script>
window.App = {{
  update: function (state) {{
    document.getElementById('status').textContent = state.status || '';
    document.getElementById('url').textContent = state.url || '';
    document.getElementById('speed').textContent = state.speed_text || '';
  }}
}};
</script>
</body>
</html>"#,
        app_name = t.app_name,
        speed_text = speed_text,
    )
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
}

/// 毫秒数转 `HH:MM:SS`。
fn to_time(ms: i64) -> String {
    let total = ms.max(0) / 1000;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    format!("{:02}:{:02}:{:02}", h, m, s)
}

/// 生成弹窗面板主体 HTML（不含外层遮罩容器）。
fn dialog_body(kind: &str, payload: &serde_json::Value) -> String {
    let t = text();
    match kind {
        "options" => format!(
            r#"<h3>{options_title}</h3>
<div class="row"><label>{opt_speed}</label>
  <input type="number" id="opt-speed" min="{speed_min}" max="{speed_max}" value="{speed}" title="{opt_speed_tip}"></div>
<div class="row"><label>{opt_step}</label>
  <input type="number" id="opt-step" min="{step_min}" max="{step_max}" value="{step}" title="{opt_step_tip}"></div>
<div class="row"><label>{opt_rate}</label>
  <input type="number" id="opt-rate" min="{rate_min}" max="{rate_max}" step="0.1" value="{rate}" title="{opt_rate_tip}"></div>
<div class="row"><label>{opt_notice}</label>
  <input type="text" id="opt-url" placeholder="{opt_placeholder}" value="{notice_url}">
  <button class="btn" id="opt-test">{opt_test}</button></div>
<div id="dialog-tip"></div>
<div class="dialog-actions"><button class="btn" id="opt-close" data-close>关闭</button>
<button class="btn" id="opt-save">保存</button></div>"#,
            options_title = t.toolbar_profile,
            opt_speed = t.options_speed,
            opt_speed_tip = t.options_tooltip_speed,
            opt_step = t.options_step,
            opt_step_tip = t.options_tooltip_step,
            opt_rate = t.options_rate,
            opt_rate_tip = t.options_tooltip_rate,
            opt_notice = t.options_finished_notice,
            opt_placeholder = t.options_finished_placeholder,
            opt_test = t.options_api_test,
            speed = payload.get("speed").and_then(|v| v.as_i64()).unwrap_or(1),
            step = payload.get("step").and_then(|v| v.as_i64()).unwrap_or(1),
            rate = payload
                .get("tts_rate")
                .and_then(|v| v.as_f64())
                .unwrap_or(1.0),
            speed_min = payload
                .get("speed_range")
                .and_then(|v| v[0].as_i64())
                .unwrap_or(1),
            speed_max = payload
                .get("speed_range")
                .and_then(|v| v[1].as_i64())
                .unwrap_or(100),
            step_min = payload
                .get("step_range")
                .and_then(|v| v[0].as_i64())
                .unwrap_or(1),
            step_max = payload
                .get("step_range")
                .and_then(|v| v[1].as_i64())
                .unwrap_or(10),
            rate_min = payload
                .get("rate_range")
                .and_then(|v| v[0].as_f64())
                .unwrap_or(0.5),
            rate_max = payload
                .get("rate_range")
                .and_then(|v| v[1].as_f64())
                .unwrap_or(2.0),
            notice_url = esc(payload
                .get("notice_url")
                .and_then(|v| v.as_str())
                .unwrap_or("")),
        ),
        "timing" => format!(
            r#"<h3>{timing_title}</h3>
<div class="row"><label>{timing_start}</label>
  <input type="time" id="tm-start" step="1" value="{start}"></div>
<div class="row"><label>{timing_stop}</label>
  <input type="time" id="tm-stop" step="1" value="{stop}"></div>
<div class="row"><label></label>
  <label style="min-width:auto"><input type="checkbox" id="tm-every" {checked}> {timing_every}</label></div>
<div class="dialog-actions"><button class="btn" id="tm-close" data-close>关闭</button>
<button class="btn" id="tm-save">保存</button></div>"#,
            timing_title = t.toolbar_timing,
            timing_start = t.timing_start,
            timing_stop = t.timing_stop,
            timing_every = t.timing_every_day,
            start = to_time(payload.get("start").and_then(|v| v.as_i64()).unwrap_or(0)),
            stop = to_time(payload.get("stop").and_then(|v| v.as_i64()).unwrap_or(0)),
            checked = if payload
                .get("every_day")
                .and_then(|v| v.as_bool())
                .unwrap_or(false)
            {
                "checked"
            } else {
                ""
            },
        ),
        "sponsor" => {
            let wx = assets::data_url("img/wx_qrcode.jpg", "image/jpeg");
            let alipay = assets::data_url("img/alipay_qrcode.jpg", "image/jpeg");
            format!(
                r#"<div class="sponsor-tip">{sponsor_tip}</div>
<div class="sponsor-imgs"><img src="{wx}" alt="微信收款码"><img src="{alipay}" alt="支付宝收款码"></div>
<div class="dialog-actions"><button class="btn" id="sp-close" data-close>关闭</button></div>"#,
                sponsor_tip = t.notice_sponsor,
                wx = wx,
                alipay = alipay,
            )
        }
        "help" => {
            let body = clean_html_doc(&assets::read_text("html/help.html"));
            format!(
                r#"<div class="help-body">{body}</div>
<div class="dialog-actions"><button class="btn" id="src-close" data-close>关闭</button></div>"#,
                body = body
            )
        }
        "about" => {
            let body = clean_html_doc(&assets::read_text("html/about.html"));
            format!(
                r#"<div class="about-body">{body}</div>
<div class="dialog-actions"><button class="btn" id="src-close" data-close>关闭</button></div>"#,
                body = body
            )
        }
        _ => String::new(),
    }
}

/// 模态弹窗页面（全屏遮罩 + 居中卡片），按需创建、关闭即销毁。
pub fn build_dialog_html(kind: &str, payload: &serde_json::Value) -> String {
    let body = dialog_body(kind, payload);
    format!(
        r#"<!DOCTYPE html>
<html lang="zh-CN">
<head>
<meta charset="UTF-8" />
<title>{app_name}</title>
<style>
  * {{ margin: 0; padding: 0; box-sizing: border-box; }}
  html, body {{ width: 100%; height: 100%; font-family: "微软雅黑", "Segoe UI", sans-serif; }}
  #mask {{
    position: fixed; inset: 0; background: rgba(0,0,0,.28);
    display: flex; align-items: center; justify-content: center;
  }}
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
  <div id="mask">
    <div id="dialog">
{body}
    </div>
  </div>
<script>
(function () {{
  function ipc(msg) {{ window.ipc.postMessage(JSON.stringify(msg)); }}
  function close() {{ ipc({{ cmd: 'close_dialog' }}); }}

  var dialog = document.getElementById('dialog');
  dialog.querySelectorAll('[data-close]').forEach(function (b) {{ b.onclick = close; }});

  var testBtn = document.getElementById('opt-test');
  if (testBtn) testBtn.onclick = function () {{
    ipc({{ cmd: 'test_api', url: document.getElementById('opt-url').value }});
  }};
  var optSave = document.getElementById('opt-save');
  if (optSave) optSave.onclick = function () {{
    var speed = parseInt(document.getElementById('opt-speed').value, 10) || 1;
    var step = parseInt(document.getElementById('opt-step').value, 10) || 1;
    var rate = parseFloat(document.getElementById('opt-rate').value) || 1.0;
    ipc({{ cmd: 'options', speed: speed, step: step, tts_rate: rate, notice_url: document.getElementById('opt-url').value }});
  }};
  var tmSave = document.getElementById('tm-save');
  if (tmSave) tmSave.onclick = function () {{
    function secs(v) {{
      if (!v) return 0;
      var p = v.split(':');
      var h = parseInt(p[0], 10) || 0, m = parseInt(p[1], 10) || 0, s = parseInt(p[2], 10) || 0;
      return (h * 3600 + m * 60 + s) * 1000;
    }}
    ipc({{ cmd: 'timing', every_day: document.getElementById('tm-every').checked,
      start: secs(document.getElementById('tm-start').value),
      stop: secs(document.getElementById('tm-stop').value) }});
  }};

  window.App = {{
    setTestResult: function (ok) {{
      var tip = document.getElementById('dialog-tip');
      if (!tip) return;
      tip.className = ok ? 'ok' : 'bad';
      tip.textContent = ok ? 'OK' : 'BAD';
    }}
  }};
}})();
</script>
</body>
</html>"#,
        app_name = text().app_name,
        body = body,
    )
}
