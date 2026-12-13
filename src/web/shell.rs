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

/// 生成弹窗面板主体 HTML（不含外层遮罩容器）。
/// 设置面板骨架：顶部横向页签 + 下方分组卡片；控件值由脚本从 PAYLOAD 回填。
fn settings_panel_html() -> String {
    r#"<div class="settings">
  <nav class="tabs">
    <button type="button" class="tab active" data-tab="reading">阅读设置</button>
    <button type="button" class="tab" data-tab="push">推送设置</button>
    <button type="button" class="tab" data-tab="advanced">高级设置</button>
    <button type="button" class="tab" data-tab="scripts">脚本管理</button>
  </nav>
  <section class="content">
    <div class="pane" data-pane="reading">
      <h2 class="pane-title">阅读设置</h2>
      <div class="card">
        <div class="group-label">外观</div>
        <div class="field">
          <div class="field-text"><div class="field-name">主题</div><div class="field-desc">选择应用外观，暂未接入</div></div>
          <select id="set-theme">
            <option value="system">跟随系统</option>
            <option value="light">明亮主题</option>
            <option value="dark">暗黑主题</option>
          </select>
        </div>
        <div class="field">
          <div class="field-text"><div class="field-name">语言</div><div class="field-desc">应用显示语言</div></div>
          <select id="set-lang" disabled><option value="zh-CN">简体中文</option></select>
        </div>
      </div>
      <div class="card">
        <div class="group-label">阅读行为</div>
        <div class="field">
          <div class="field-text"><div class="field-name">滚动速度</div><div class="field-desc">自动阅读滚动速度</div></div>
          <input type="number" id="set-speed" min="1" max="100">
        </div>
        <div class="field">
          <div class="field-text"><div class="field-name">调节步幅</div><div class="field-desc">速度每次增减的步幅</div></div>
          <input type="number" id="set-step" min="1" max="10">
        </div>
        <div class="field">
          <div class="field-text"><div class="field-name">听读语速</div><div class="field-desc">语音朗读语速，1.0 为正常</div></div>
          <input type="number" id="set-rate" min="0.5" max="2.0" step="0.1">
        </div>
      </div>
      <div class="card">
        <div class="group-label">定时阅读</div>
        <div class="field">
          <div class="field-text"><div class="field-name">每天生效</div><div class="field-desc">按每天设定时间自动开关</div></div>
          <label class="switch"><input type="checkbox" id="set-timing-every"></label>
        </div>
        <div class="field">
          <div class="field-text"><div class="field-name">开始时间</div><div class="field-desc">开启自动阅读的时间</div></div>
          <input type="time" id="set-timing-start" step="1">
        </div>
        <div class="field">
          <div class="field-text"><div class="field-name">结束时间</div><div class="field-desc">停止自动阅读的时间</div></div>
          <input type="time" id="set-timing-stop" step="1">
        </div>
      </div>
    </div>

    <div class="pane" data-pane="push" hidden>
      <h2 class="pane-title">推送设置</h2>
      <div class="card">
        <div class="group-label">读完通知</div>
        <div class="field">
          <div class="field-text"><div class="field-name">通知接口</div><div class="field-desc">全书读完时向该地址发起 GET 请求</div></div>
          <input type="text" id="set-notice-url" placeholder="填入一个 GET 接口">
        </div>
        <div class="field">
          <span></span>
          <button type="button" class="btn" id="set-test">测试</button>
        </div>
        <div id="set-tip" class="tip"></div>
      </div>
    </div>

    <div class="pane" data-pane="advanced" hidden>
      <h2 class="pane-title">高级设置</h2>
      <div class="card">
        <div class="group-label">阅读默认值与区间</div>
        <div class="field"><div class="field-text"><div class="field-name">默认速度</div></div><input type="number" id="set-default-speed" min="1" max="100"></div>
        <div class="field"><div class="field-text"><div class="field-name">速度区间</div></div><div class="range"><input type="number" id="set-speed-min" min="1"><span>-</span><input type="number" id="set-speed-max" min="1"></div></div>
        <div class="field"><div class="field-text"><div class="field-name">默认步幅</div></div><input type="number" id="set-default-step" min="1" max="10"></div>
        <div class="field"><div class="field-text"><div class="field-name">步幅区间</div></div><div class="range"><input type="number" id="set-step-min" min="1"><span>-</span><input type="number" id="set-step-max" min="1"></div></div>
        <div class="field"><div class="field-text"><div class="field-name">默认语速</div></div><input type="number" id="set-default-rate" min="0.5" max="2.0" step="0.1"></div>
        <div class="field"><div class="field-text"><div class="field-name">语速区间</div></div><div class="range"><input type="number" id="set-rate-min" min="0.5" step="0.1"><span>-</span><input type="number" id="set-rate-max" min="0.5" step="0.1"></div></div>
      </div>
      <div class="card">
        <div class="group-label">节拍与翻章</div>
        <div class="field"><div class="field-text"><div class="field-name">滚动节拍</div><div class="field-desc">毫秒，越小滚得越快</div></div><input type="number" id="set-reading-tick" min="1"></div>
        <div class="field"><div class="field-text"><div class="field-name">检查节拍</div><div class="field-desc">毫秒</div></div><input type="number" id="set-check-tick" min="1"></div>
        <div class="field"><div class="field-text"><div class="field-name">翻章等待</div><div class="field-desc">秒，等待新章正文就绪</div></div><input type="number" id="set-chapter-wait" min="0"></div>
      </div>
      <div class="card">
        <div class="group-label">网络地址</div>
        <div class="field"><div class="field-text"><div class="field-name">首页地址</div></div><input type="text" id="set-home-url"></div>
        <div class="field"><div class="field-text"><div class="field-name">阅读页前缀</div></div><input type="text" id="set-book-prefix"></div>
      </div>
      <div class="card">
        <div class="group-label">本地 API</div>
        <div class="field"><div class="field-text"><div class="field-name">启用服务</div><div class="field-desc">提供 HTTP 触发动作接口</div></div><label class="switch"><input type="checkbox" id="set-api-enabled"></label></div>
        <div class="field"><div class="field-text"><div class="field-name">监听地址</div></div><input type="text" id="set-api-host"></div>
        <div class="field"><div class="field-text"><div class="field-name">端口</div></div><input type="number" id="set-api-port" min="1" max="65535"></div>
      </div>
      <div class="card">
        <div class="group-label">调试连接</div>
        <div class="field"><div class="field-text"><div class="field-name">CDP 地址</div></div><input type="text" id="set-cdp-host"></div>
        <div class="field"><div class="field-text"><div class="field-name">CDP 端口</div></div><input type="number" id="set-cdp-port" min="1" max="65535"></div>
      </div>
    </div>

    <div class="pane" data-pane="scripts" hidden>
      <div class="pane-head">
        <h2 class="pane-title">脚本管理</h2>
        <button type="button" class="btn" id="scripts-reload">重载脚本</button>
      </div>
      <div id="scripts-list" class="script-list"></div>
      <h3 class="sub-title">菜单命令</h3>
      <div id="menu-list" class="menu-list"></div>
    </div>
  </section>
  <footer class="footer">
    <button type="button" class="btn" data-close>关闭</button>
    <button type="button" class="btn primary" id="set-save">保存</button>
  </footer>
</div>"#.to_string()
}

fn dialog_body(kind: &str) -> String {
    let t = text();
    match kind {
        "settings" => settings_panel_html(),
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
    let body = dialog_body(kind);
    let dialog_class = if kind == "settings" { "settings-dialog" } else { "" };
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

  /* ---- 设置面板（顶部横向页签 + 下方分组卡片） ---- */
  #dialog.settings-dialog {{ max-width: none; max-height: none; width: 100%; height: 100%; border-radius: 0; padding: 0; }}
  .settings {{ display: flex; flex-direction: column; width: 100%; height: 100%; background: #f5f6f7; }}
  .tabs {{ display: flex; align-items: stretch; gap: 4px; background: #fff; border-bottom: 1px solid #ececec; padding: 0 20px; }}
  .tab {{ border: none; background: transparent; cursor: pointer; font-size: 13px; color: #555; padding: 13px 16px; border-bottom: 2px solid transparent; margin-bottom: -1px; }}
  .tab:hover {{ color: #1677ff; }}
  .tab.active {{ color: #1677ff; font-weight: 600; border-bottom-color: #1677ff; }}
  .content {{ flex: 1; overflow: auto; padding: 24px 28px; }}
  .pane-title {{ font-size: 18px; margin-bottom: 18px; }}
  .card {{ background: #fff; border-radius: 12px; padding: 6px 18px; margin-bottom: 18px; box-shadow: 0 1px 3px rgba(0,0,0,.05); }}
  .group-label {{ font-size: 13px; color: #888; padding: 14px 0 6px; }}
  .field {{ display: flex; align-items: center; justify-content: space-between; gap: 16px; padding: 12px 0; border-top: 1px solid #f2f2f2; }}
  .group-label + .field, .field:first-of-type {{ border-top: none; }}
  .field-text {{ display: flex; flex-direction: column; gap: 2px; }}
  .field-name {{ font-size: 13px; color: #333; }}
  .field-desc {{ font-size: 12px; color: #999; }}
  .field input[type=text], .field input[type=number], .field input[type=time], .field select {{
    height: 32px; border: 1px solid #d9d9d9; border-radius: 6px; padding: 0 8px; font-size: 13px; min-width: 160px;
  }}
  .field input[type=checkbox] {{ width: 16px; height: 16px; }}
  .range {{ display: flex; align-items: center; gap: 8px; }}
  .range input {{ width: 90px; min-width: 0; }}
  .range span {{ color: #999; }}
  .switch {{ display: inline-flex; }}
  .tip {{ font-size: 12px; min-height: 16px; padding: 6px 0 12px; }}
  .tip.ok {{ color: #2e9e5b; }}
  .tip.bad {{ color: #d4380d; }}
  .footer {{ display: flex; justify-content: flex-end; gap: 10px; padding: 14px 28px; background: #fff; border-top: 1px solid #ececec; }}
  .btn.primary {{ background: #1677ff; border-color: #1677ff; color: #fff; }}

  /* ---- 脚本管理面板 ---- */
  .pane-head {{ display: flex; align-items: center; justify-content: space-between; margin-bottom: 18px; }}
  .script-item {{ background: #fff; border-radius: 12px; padding: 14px 18px; margin-bottom: 12px; box-shadow: 0 1px 3px rgba(0,0,0,.05); }}
  .script-main {{ display: flex; align-items: center; justify-content: space-between; gap: 16px; }}
  .script-name {{ font-size: 14px; color: #333; }}
  .script-meta {{ font-size: 12px; color: #999; margin-top: 4px; }}
  .script-matches {{ display: flex; flex-wrap: wrap; gap: 6px; margin-top: 8px; }}
  .match-tag {{ font-size: 11px; color: #1677ff; background: #e8f3ff; border-radius: 4px; padding: 2px 8px; }}
  .script-error {{ font-size: 12px; color: #d4380d; margin-top: 6px; }}
  .sub-title {{ font-size: 14px; margin: 18px 0 10px; color: #333; }}
  .menu-item {{ display: flex; align-items: center; justify-content: space-between; gap: 16px; background: #fff; border-radius: 10px; padding: 12px 16px; margin-bottom: 10px; }}
  .menu-text {{ font-size: 13px; color: #333; }}
  .menu-script {{ font-size: 11px; color: #999; }}
  .empty-tip {{ font-size: 12px; color: #999; padding: 12px 0; }}
</style>
</head>
<body>
  <div id="mask">
    <div id="dialog" class="{dialog_class}">
{body}
    </div>
  </div>
<script>
(function () {{
  var PAYLOAD = {payload};
  function ipc(msg) {{ window.ipc.postMessage(JSON.stringify(msg)); }}
  function close() {{ ipc({{ cmd: 'close_dialog' }}); }}

  document.querySelectorAll('[data-close]').forEach(function (b) {{ b.onclick = close; }});

  // 页签切换
  var tabs = document.querySelectorAll('.tab');
  tabs.forEach(function (tab) {{
    tab.onclick = function () {{
      tabs.forEach(function (t) {{ t.classList.remove('active'); }});
      tab.classList.add('active');
      document.querySelectorAll('.pane').forEach(function (p) {{
        p.hidden = p.dataset.pane !== tab.dataset.tab;
      }});
    }};
  }});

  function val(id, fallback) {{
    var el = document.getElementById(id);
    return el ? el.value : (fallback === undefined ? '' : fallback);
  }}
  function num(id, fallback) {{
    var n = parseFloat(val(id, ''));
    return isNaN(n) ? fallback : n;
  }}
  function msToTime(ms) {{
    ms = Math.max(0, ms || 0);
    var h = Math.floor(ms / 3600000), m = Math.floor((ms % 3600000) / 60000), s = Math.floor((ms % 60000) / 1000);
    function p(x) {{ return (x < 10 ? '0' : '') + x; }}
    return p(h) + ':' + p(m) + ':' + p(s);
  }}
  function timeToMs(v) {{
    if (!v) return 0;
    var p = v.split(':');
    var h = parseInt(p[0], 10) || 0, m = parseInt(p[1], 10) || 0, s = parseInt(p[2], 10) || 0;
    return (h * 3600 + m * 60 + s) * 1000;
  }}

  // 回填设置面板（仅 settings 弹窗存在这些控件）
  if (document.getElementById('set-speed')) {{
    document.getElementById('set-speed').value = PAYLOAD.speed;
    document.getElementById('set-step').value = PAYLOAD.step;
    document.getElementById('set-rate').value = PAYLOAD.tts_rate;
    document.getElementById('set-notice-url').value = PAYLOAD.notice_url || '';
    document.getElementById('set-timing-every').checked = !!PAYLOAD.timing_every_day;
    document.getElementById('set-timing-start').value = msToTime(PAYLOAD.timing_start);
    document.getElementById('set-timing-stop').value = msToTime(PAYLOAD.timing_stop);

    document.getElementById('set-default-speed').value = PAYLOAD.default_speed;
    document.getElementById('set-speed-min').value = PAYLOAD.speed_range[0];
    document.getElementById('set-speed-max').value = PAYLOAD.speed_range[1];
    document.getElementById('set-default-step').value = PAYLOAD.default_step;
    document.getElementById('set-step-min').value = PAYLOAD.step_range[0];
    document.getElementById('set-step-max').value = PAYLOAD.step_range[1];
    document.getElementById('set-default-rate').value = PAYLOAD.default_tts_rate;
    document.getElementById('set-rate-min').value = PAYLOAD.rate_range[0];
    document.getElementById('set-rate-max').value = PAYLOAD.rate_range[1];
    document.getElementById('set-reading-tick').value = PAYLOAD.reading_tick_ms;
    document.getElementById('set-check-tick').value = PAYLOAD.check_tick_ms;
    document.getElementById('set-chapter-wait').value = PAYLOAD.chapter_wait_secs;
    document.getElementById('set-home-url').value = PAYLOAD.home_url || '';
    document.getElementById('set-book-prefix').value = PAYLOAD.book_url_prefix || '';
    document.getElementById('set-api-enabled').checked = !!PAYLOAD.api_enabled;
    document.getElementById('set-api-host').value = PAYLOAD.api_host || '';
    document.getElementById('set-api-port').value = PAYLOAD.api_port;
    document.getElementById('set-cdp-host').value = PAYLOAD.cdp_host || '';
    document.getElementById('set-cdp-port').value = PAYLOAD.cdp_port;
  }}

  // ---- 脚本管理：渲染脚本列表与菜单命令 ----
  function escapeText(s) {{ return String(s == null ? '' : s); }}

  function renderScripts(scripts, menus) {{
    var list = document.getElementById('scripts-list');
    var menuList = document.getElementById('menu-list');
    if (!list || !menuList) return;

    scripts = scripts || [];
    menus = menus || [];

    if (scripts.length === 0) {{
      list.innerHTML = '<div class="empty-tip">暂无脚本，可将 .user.js 放入脚本目录后点重载</div>';
    }} else {{
      list.innerHTML = '';
      scripts.forEach(function (s) {{
        var item = document.createElement('div');
        item.className = 'script-item';

        var main = document.createElement('div');
        main.className = 'script-main';

        var info = document.createElement('div');
        var name = document.createElement('div');
        name.className = 'script-name';
        name.textContent = escapeText(s.name);
        var meta = document.createElement('div');
        meta.className = 'script-meta';
        meta.textContent = escapeText(s.namespace || s.id);
        info.appendChild(name);
        info.appendChild(meta);

        var tags = document.createElement('div');
        tags.className = 'script-matches';
        (s.matches || []).forEach(function (m) {{
          var tag = document.createElement('span');
          tag.className = 'match-tag';
          tag.textContent = escapeText(m);
          tags.appendChild(tag);
        }});
        info.appendChild(tags);

        var toggle = document.createElement('label');
        toggle.className = 'switch';
        var cb = document.createElement('input');
        cb.type = 'checkbox';
        cb.checked = !!s.enabled;
        cb.onchange = function () {{
          ipc({{ cmd: 'gm_script_toggle', id: s.id, enabled: cb.checked }});
        }};
        toggle.appendChild(cb);

        main.appendChild(info);
        main.appendChild(toggle);
        item.appendChild(main);

        if (s.error) {{
          var err = document.createElement('div');
          err.className = 'script-error';
          err.textContent = escapeText(s.error);
          item.appendChild(err);
        }}
        list.appendChild(item);
      }});
    }}

    if (menus.length === 0) {{
      menuList.innerHTML = '<div class="empty-tip">脚本未注册菜单命令</div>';
    }} else {{
      menuList.innerHTML = '';
      menus.forEach(function (m) {{
        var item = document.createElement('div');
        item.className = 'menu-item';
        var left = document.createElement('div');
        var text = document.createElement('div');
        text.className = 'menu-text';
        text.textContent = escapeText(m.text);
        var script = document.createElement('div');
        script.className = 'menu-script';
        script.textContent = escapeText(m.script);
        left.appendChild(text);
        left.appendChild(script);
        var btn = document.createElement('button');
        btn.className = 'btn';
        btn.textContent = '执行';
        btn.onclick = function () {{
          ipc({{ cmd: 'gm_menu_trigger', id: m.id }});
        }};
        item.appendChild(left);
        item.appendChild(btn);
        menuList.appendChild(item);
      }});
    }}
  }}

  renderScripts(PAYLOAD.scripts, PAYLOAD.menu_commands);

  var reloadBtn = document.getElementById('scripts-reload');
  if (reloadBtn) reloadBtn.onclick = function () {{
    ipc({{ cmd: 'gm_script_reload' }});
  }};

  // 通知接口连通性测试
  var testBtn = document.getElementById('set-test');
  if (testBtn) testBtn.onclick = function () {{
    ipc({{ cmd: 'test_api', url: document.getElementById('set-notice-url').value }});
  }};

  // 保存：收集全部页签表单并提交
  var saveBtn = document.getElementById('set-save');
  if (saveBtn) saveBtn.onclick = function () {{
    var msg = {{
      cmd: 'settings',
      speed: Math.round(num('set-speed', PAYLOAD.speed)),
      step: Math.round(num('set-step', PAYLOAD.step)),
      tts_rate: num('set-rate', PAYLOAD.tts_rate),
      notice_url: val('set-notice-url', ''),
      timing_every_day: document.getElementById('set-timing-every').checked,
      timing_start: timeToMs(val('set-timing-start', '')),
      timing_stop: timeToMs(val('set-timing-stop', '')),
      default_speed: Math.round(num('set-default-speed', PAYLOAD.default_speed)),
      default_step: Math.round(num('set-default-step', PAYLOAD.default_step)),
      default_tts_rate: num('set-default-rate', PAYLOAD.default_tts_rate),
      speed_range: [Math.round(num('set-speed-min', PAYLOAD.speed_range[0])), Math.round(num('set-speed-max', PAYLOAD.speed_range[1]))],
      step_range: [Math.round(num('set-step-min', PAYLOAD.step_range[0])), Math.round(num('set-step-max', PAYLOAD.step_range[1]))],
      rate_range: [num('set-rate-min', PAYLOAD.rate_range[0]), num('set-rate-max', PAYLOAD.rate_range[1])],
      reading_tick_ms: Math.max(1, Math.round(num('set-reading-tick', PAYLOAD.reading_tick_ms))),
      check_tick_ms: Math.max(1, Math.round(num('set-check-tick', PAYLOAD.check_tick_ms))),
      chapter_wait_secs: Math.round(num('set-chapter-wait', PAYLOAD.chapter_wait_secs)),
      home_url: val('set-home-url', ''),
      book_url_prefix: val('set-book-prefix', ''),
      api_enabled: document.getElementById('set-api-enabled').checked,
      api_host: val('set-api-host', ''),
      api_port: Math.round(num('set-api-port', PAYLOAD.api_port)),
      cdp_host: val('set-cdp-host', ''),
      cdp_port: Math.round(num('set-cdp-port', PAYLOAD.cdp_port))
    }};
    ipc(msg);
  }};

  window.App = {{
    setTestResult: function (ok) {{
      var tip = document.getElementById('set-tip');
      if (!tip) return;
      tip.className = ok ? 'tip ok' : 'tip bad';
      tip.textContent = ok ? 'OK' : 'BAD';
    }},
    refreshScripts: renderScripts
  }};
}})();
</script>
</body>
</html>"#,
        app_name = text().app_name,
        body = body,
        dialog_class = dialog_class,
        payload = payload,
    )
}
