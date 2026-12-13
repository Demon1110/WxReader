//! 第三方脚本装配：生成 GM 垫片、独立作用域包装与按 `@run-at` 调度的注入脚本。
//!
//! 装配脚本在内容 WebView 初始化阶段注入；每个脚本以 IIFE 隔离，顶层变量互不泄漏。
//! GM 方法经垫片转发到宿主 IPC；脚本执行异常被捕获并上报，不影响内置功能。

use serde_json::json;
use std::collections::HashSet;
use std::path::Path;

use crate::core::settings::AppConfig;
use crate::web::userscript::manifest::RunAt;
use crate::web::userscript::registry::ScriptRegistry;
use crate::web::userscript::remote;
use crate::web::userscript::resource::{self, ResolvedResource};
use crate::web::userscript::store::ScriptStore;

/// 把运行时机归一为油猴风格字符串。
fn run_at_str(at: RunAt) -> &'static str {
    match at {
        RunAt::DocumentStart => "document-start",
        RunAt::DocumentEnd => "document-end",
        RunAt::DocumentIdle => "document-idle",
    }
}

/// 为当前页面生成第三方脚本装配脚本；无匹配脚本时返回空串。
pub fn assemble(registry: &ScriptRegistry, store: &ScriptStore, cfg: &AppConfig, url: &str) -> String {
    let allow = cfg.userscript.allow_remote_require;
    let scripts_dir = registry.scripts_dir().to_path_buf();
    let ua = cfg.userscript.user_agent.clone();

    // 跨脚本共享的 `@require` 依赖：同一地址只下载/前置一次。
    let mut loaded: HashSet<String> = HashSet::new();

    let metas: Vec<serde_json::Value> = registry
        .enabled_for(url)
        .iter()
        .filter_map(|s| {
            let m = s.manifest()?;
            let dir = s.path().parent().unwrap_or(Path::new("."));

            // `@require` 依赖：按声明顺序前置到主脚本之前执行。
            let mut dep_codes: Vec<String> = Vec::new();
            let mut requires: Vec<serde_json::Value> = Vec::new();
            for req in &m.requires {
                if loaded.contains(req) {
                    continue;
                }
                match load_require(req, allow, &scripts_dir, dir, &ua) {
                    Some(code) => {
                        loaded.insert(req.clone());
                        requires.push(json!({ "url": req, "code": code }));
                        dep_codes.push(code);
                    }
                    None => crate::core::log::warn(&format!("[脚本 {}] 未加载 @require: {}", s.id(), req)),
                }
            }

            let resources = m
                .resources
                .iter()
                .map(|(n, u)| resolve_resource(dir, n, u, allow, &scripts_dir, &ua))
                .map(|r: ResolvedResource| resource::to_json(&r))
                .collect::<Vec<_>>();

            let body = if dep_codes.is_empty() {
                m.source.clone()
            } else {
                format!("{}\n{}", dep_codes.join("\n"), m.source)
            };

            Some(json!({
                "id": s.id(),
                "name": m.name,
                "namespace": m.namespace,
                "version": m.version,
                "description": m.description,
                "runAt": run_at_str(m.run_at),
                "source": body,
                "store": store.load(s.id()),
                "resources": resources,
                "requires": requires,
            }))
        })
        .collect();

    if metas.is_empty() {
        return String::new();
    }
    let metas_json = serde_json::to_string(&metas).unwrap_or_else(|_| "[]".to_string());

    format!("var __wxScripts = {};\n__wxBoot(__wxScripts);", metas_json)
}

/// 垫片首段：回调表、GM 工厂、执行调度与路由监听；仅在页面初始化注入一次。
pub fn shim() -> String {
    SHIM.to_string()
}

/// 读取 `@require` 依赖脚本：远程地址走下载缓存，本地路径相对脚本目录解析。
fn load_require(
    req: &str,
    allow: bool,
    scripts_dir: &Path,
    dir: &Path,
    ua: &str,
) -> Option<String> {
    let trimmed = req.trim();
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        let blob = remote::fetch(trimmed, allow, scripts_dir, ua)?;
        Some(String::from_utf8_lossy(&blob.bytes).to_string())
    } else {
        let local = if Path::new(trimmed).is_absolute() {
            Path::new(trimmed).to_path_buf()
        } else {
            dir.join(trimmed)
        };
        std::fs::read_to_string(local).ok()
    }
}

/// 解析 `@resource`：远程地址命中缓存后包成 data URL，未命中回退原 URL 现状。
fn resolve_resource(
    dir: &Path,
    name: &str,
    url: &str,
    allow: bool,
    scripts_dir: &Path,
    ua: &str,
) -> ResolvedResource {
    let trimmed = url.trim();
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        if let Some(blob) = remote::fetch(trimmed, allow, scripts_dir, ua) {
            return resource::from_remote(name, trimmed, &blob);
        }
    }
    resource::resolve(dir, name, url)
}

/// GM 垫片与调度逻辑；脚本元数据由 `__wxScripts` 注入。
const SHIM: &str = r#"(function () {
  'use strict';

  function __send(payload) {
    if (window.ipc && window.ipc.postMessage) {
      window.ipc.postMessage(JSON.stringify(payload));
    }
  }

  var __menu = {};
  var __menuSeq = 0;
  window.__wxMenu = __menu;

  var __wxXhrCb = {};
  var __xhrSeq = 0;
  window.__wxXhr = {
    resolve: function (id, outcome) {
      var d = __wxXhrCb[id];
      if (!d) return;
      if (outcome.Ok) {
        if (d.onload) d.onload(outcome.Ok);
      } else if (outcome.Err) {
        if (d.onerror) d.onerror(outcome.Err);
      }
      delete __wxXhrCb[id];
    }
  };

  var __wxDownloadCb = {};
  var __dlSeq = 0;
  window.__wxDownload = {
    resolve: function (id, outcome) {
      var d = __wxDownloadCb[id];
      if (!d) return;
      if (outcome.Ok) {
        if (d.onload) d.onload(outcome.Ok);
      } else if (outcome.Err) {
        if (d.onerror) d.onerror(outcome.Err);
      }
      delete __wxDownloadCb[id];
    }
  };

  var __wxNtf = {};
  var __ntfSeq = 0;
  window.__wxNtf = __wxNtf;

  // 已执行脚本 ID 集合：SPA 路由切换后重装配时跳过已跑脚本。
  var __wxRan = {};

  function __resource(meta, name) {
    var list = meta.resources || [];
    for (var i = 0; i < list.length; i++) {
      if (list[i].name === name) return list[i];
    }
    return null;
  }

  function __dataUrlText(dataUrl) {
    var comma = dataUrl.indexOf(',');
    if (comma < 0) return '';
    var encoded = dataUrl.slice(comma + 1);
    try {
      return decodeURIComponent(encoded.replace(/\+/g, '%20'));
    } catch (e) {
      return '';
    }
  }

  function __gmFor(meta, store) {
    return {
      getValue: function (key, def) {
        return Object.prototype.hasOwnProperty.call(store, key) ? store[key] : def;
      },
      setValue: function (key, val) {
        store[key] = val;
        __send({ cmd: 'gm_store', script: meta.id, op: 'set', key: key, value: val });
      },
      deleteValue: function (key) {
        delete store[key];
        __send({ cmd: 'gm_store', script: meta.id, op: 'delete', key: key });
      },
      listValues: function () { return Object.keys(store); },
      addStyle: function (css) {
        var s = document.createElement('style');
        s.textContent = css;
        (document.head || document.documentElement).appendChild(s);
        return s;
      },
      addElement: function (tag, attrs) {
        var el = document.createElement(tag);
        if (attrs) {
          Object.keys(attrs).forEach(function (k) { el[k] = attrs[k]; });
        }
        return el;
      },
      setClipboard: function (text, info) {
        __send({ cmd: 'gm_clipboard', script: meta.id, text: String(text), info: info || {} });
      },
      registerMenuCommand: function (text, fn) {
        var id = meta.id + '::' + (++__menuSeq);
        __menu[id] = { fn: fn, text: text };
        __send({ cmd: 'gm_menu', script: meta.id, op: 'register', id: id, text: text });
        return id;
      },
      unregisterMenuCommand: function (id) {
        delete __menu[id];
        __send({ cmd: 'gm_menu', script: meta.id, op: 'unregister', id: id });
      },
      GM_xmlhttpRequest: function (details) {
        var id = meta.id + '::xhr-' + (++__xhrSeq);
        __wxXhrCb[id] = details;
        __send({
          cmd: 'gm_xhr',
          id: id,
          method: details.method || 'GET',
          url: details.url,
          headers: details.headers || {},
          data: details.data != null ? String(details.data) : null,
          timeout: details.timeout || 0,
          responseType: details.responseType || '',
          anonymous: !!details.anonymous
        });
        return {
          abort: function () { __send({ cmd: 'gm_xhr_abort', id: id }); }
        };
      },
      download: function (details) {
        var id = meta.id + '::dl-' + (++__dlSeq);
        __wxDownloadCb[id] = details;
        __send({
          cmd: 'gm_download',
          id: id,
          url: details.url,
          name: details.name || '',
          headers: details.headers || {},
          saveAs: !!details.saveAs
        });
        return {
          abort: function () { /* 下载阻塞执行，中止预留 */ }
        };
      },
      getResourceURL: function (name) {
        var r = __resource(meta, name);
        return r ? r.dataUrl : '';
      },
      getResourceText: function (name) {
        var r = __resource(meta, name);
        if (!r) return '';
        if (r.url.indexOf('data:') === 0) return __dataUrlText(r.url);
        return r.text || '';
      },
      notification: function (details) {
        details = details || {};
        var id = meta.id + '::ntf-' + (++__ntfSeq);
        var title = details.title || meta.name;
        var text = details.text || '';
        var image = details.image || '';
        var timeout = Number(details.timeout) || 0;
        __wxNtf[id] = { details: details, timer: null };
        __send({
          cmd: 'gm_notification',
          id: id,
          title: String(title),
          text: String(text),
          image: String(image)
        });
        var done = function (clicked) {
          var entry = __wxNtf[id];
          if (!entry) return;
          if (entry.timer) clearTimeout(entry.timer);
          delete __wxNtf[id];
          if (clicked && details.onclick) details.onclick();
          if (details.ondone) details.ondone();
        };
        if (timeout > 0) {
          __wxNtf[id].timer = setTimeout(function () { done(false); }, timeout);
        }
        return {
          id: id,
          onclick: function () { done(true); },
          ondone: function () { done(false); }
        };
      },
      info: {
        name: meta.name,
        namespace: meta.namespace,
        version: meta.version,
        description: meta.description,
        scriptHandler: 'WxReader',
        scriptId: meta.id
      }
    };
  }

  function __run(meta) {
    if (__wxRan[meta.id]) return;
    __wxRan[meta.id] = true;
    var store = meta.store || {};
    var GM = __gmFor(meta, store);
    var GM_info = GM.info;
    var fn;
    try {
      fn = new Function('GM', 'GM_info', 'unsafeWindow', '"use strict";\n' + meta.source);
    } catch (e) {
      __send({ cmd: 'gm_error', script: meta.id, message: String(e) });
      return;
    }
    var runner = function () {
      try {
        fn(GM, GM_info, window);
      } catch (e) {
        var msg = e && (e.stack || e.message) || String(e);
        __send({ cmd: 'gm_error', script: meta.id, message: String(msg) });
      }
    };
    if (meta.runAt === 'document-start') {
      runner();
    } else if (meta.runAt === 'document-end') {
      document.addEventListener('DOMContentLoaded', runner);
    } else {
      window.addEventListener('load', runner);
    }
  }

  window.__wxBoot = function (metas) {
    (metas || []).forEach(__run);
  };

  // SPA 路由切换：包装 history API 并监听 popstate/hashchange，
  // URL 变化后通知宿主按新地址重新装配匹配脚本。
  var __wxLastUrl = location.href;
  function __wxNotifyNav() {
    if (location.href !== __wxLastUrl) {
      __wxLastUrl = location.href;
      __send({ cmd: 'gm_nav_changed', url: location.href });
    }
  }
  var __wxPushState = history.pushState;
  history.pushState = function () {
    var r = __wxPushState.apply(this, arguments);
    __wxNotifyNav();
    return r;
  };
  var __wxReplaceState = history.replaceState;
  history.replaceState = function () {
    var r = __wxReplaceState.apply(this, arguments);
    __wxNotifyNav();
    return r;
  };
  window.addEventListener('popstate', __wxNotifyNav);
  window.addEventListener('hashchange', __wxNotifyNav);
})();
"#;

