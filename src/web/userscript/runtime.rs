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
      // 拦截器转发到宿主链路的内部请求，走独立回调通道。
      if (__wxHostReq[id]) {
        __wxHostFinish(id, outcome);
        return;
      }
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

  // ---- 请求拦截器注册表 ----
  var __wxInterceptors = [];

  function __wxMatchUrl(spec, url) {
    var m = spec.match;
    if (m == null) return true;
    var patterns = Array.isArray(m) ? m : [m];
    for (var i = 0; i < patterns.length; i++) {
      var p = patterns[i];
      if (p instanceof RegExp) {
        if (p.test(url)) return true;
      } else if (url.indexOf(String(p)) >= 0) {
        return true;
      }
    }
    return false;
  }

  function __wxHeadersToObj(headers) {
    var out = {};
    if (!headers) return out;
    if (typeof Headers !== 'undefined' && headers instanceof Headers) {
      headers.forEach(function (v, k) { out[k] = v; });
    } else if (typeof headers === 'object') {
      Object.keys(headers).forEach(function (k) { out[k] = headers[k]; });
    }
    return out;
  }

  function __wxReadBody(source) {
    if (source == null) return Promise.resolve(null);
    if (typeof source === 'string') return Promise.resolve(source);
    if (typeof Blob !== 'undefined' && source instanceof Blob) return source.text();
    if (typeof FormData !== 'undefined' && source instanceof FormData) return Promise.resolve(source);
    if (source && typeof source.text === 'function') return source.text();
    if (source && typeof source.arrayBuffer === 'function') {
      return source.arrayBuffer().then(function () { return ''; });
    }
    return Promise.resolve(String(source));
  }

  function __wxParseRequest(input, init) {
    var req = { method: 'GET', url: '', headers: {}, body: null, bodySource: null };
    if (input && typeof Request !== 'undefined' && input instanceof Request) {
      req.url = input.url;
      req.method = (input.method || 'GET').toUpperCase();
      req.headers = __wxHeadersToObj(input.headers);
      if (input.body != null) req.bodySource = input.body;
    } else {
      req.url = String(input);
      req.method = ((init && init.method) || 'GET').toUpperCase();
      req.headers = __wxHeadersToObj((init && init.headers) || {});
      if (init && init.body != null) req.bodySource = init.body;
    }
    return req;
  }

  var __wxOrigFetch = window.fetch.bind(window);

  // 拦截器转发到宿主 GM_xmlhttpRequest 链路的内部请求表。
  var __wxHostReq = {};
  var __hostSeq = 0;

  function __wxParseRespHeaders(text) {
    var headers = {};
    (text || '').split('\n').forEach(function (line) {
      var idx = line.indexOf(':');
      if (idx > 0) headers[line.slice(0, idx).trim()] = line.slice(idx + 1).trim();
    });
    return headers;
  }

  // 跑 onResponse 链并把响应 view 重建为 Response 返回。
  function __wxRespond(req, matched, view) {
    var chain = Promise.resolve();
    matched.forEach(function (ic) {
      chain = chain.then(function () {
        if (ic.onResponse) return ic.onResponse({ url: req.url, method: req.method, script: ic.script }, req, view);
      });
    });
    return chain.then(function () {
      var outHeaders = new Headers();
      Object.keys(view.headers || {}).forEach(function (k) { outHeaders.set(k, view.headers[k]); });
      var status = Number(view.status) || 200;
      return new Response(view.body, { status: status, headers: outHeaders });
    });
  }

  // 改由宿主 reqwest 代发：绕过 WebView 同源策略，响应回到垫片后再跑 onResponse。
  function __wxHostDispatch(req, matched) {
    var id = 'host::' + (++__hostSeq);
    var headers = {};
    Object.keys(req.headers || {}).forEach(function (k) { headers[k] = req.headers[k]; });
    __send({
      cmd: 'gm_xhr',
      id: id,
      method: req.method,
      url: req.url,
      headers: headers,
      data: req.body != null ? req.body : null,
      timeout: 0,
      response_type: '',
      anonymous: false
    });
    return new Promise(function (resolve, reject) {
      __wxHostReq[id] = { req: req, matched: matched, resolve: resolve, reject: reject };
    });
  }

  function __wxHostFinish(id, outcome) {
    var entry = __wxHostReq[id];
    if (!entry) return;
    delete __wxHostReq[id];
    if (outcome.Err) {
      entry.reject(new TypeError('Host request failed: ' + outcome.Err.error));
      return;
    }
    var resp = outcome.Ok;
    var view = {
      status: resp.status,
      headers: __wxParseRespHeaders(resp.responseHeaders),
      body: resp.responseText,
      finalUrl: resp.finalUrl
    };
    entry.resolve(__wxRespond(entry.req, entry.matched, view));
  }

  // 包装原生 fetch：请求到达服务器前跑 onRequest，响应回客户端前跑 onResponse。
  window.fetch = function (input, init) {
    var req = __wxParseRequest(input, init);
    var matched = __wxInterceptors.filter(function (ic) {
      return __wxMatchUrl(ic, req.url);
    });

    var requestChain = __wxReadBody(req.bodySource).then(function (bodyText) {
      req.body = bodyText;
      var chain = Promise.resolve();
      matched.forEach(function (ic) {
        chain = chain.then(function () {
          if (ic.onRequest) return ic.onRequest({ url: req.url, method: req.method, script: ic.script }, req);
        });
      });
      return chain.then(function () {
        // 标记 forward='host' 的请求改由宿主代发，绕过 WebView 同源策略。
        if (req.forward === 'host') {
          return __wxHostDispatch(req, matched);
        }
        var headers = new Headers();
        Object.keys(req.headers || {}).forEach(function (k) { headers.set(k, req.headers[k]); });
        var fetchInit = { method: req.method, headers: headers };
        if (req.body != null && req.body !== '') fetchInit.body = req.body;
        return __wxOrigFetch(req.url, fetchInit).then(function (resp) {
          return resp.text().then(function (text) {
            var view = { status: resp.status, headers: __wxHeadersToObj(resp.headers), body: text };
            return __wxRespond(req, matched, view);
          });
        });
      });
    });

    return requestChain;
  };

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
          response_type: details.responseType || '',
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
      registerInterceptor: function (spec) {
        spec = spec || {};
        __wxInterceptors.push({
          match: spec.match,
          onRequest: typeof spec.onRequest === 'function' ? spec.onRequest : null,
          onResponse: typeof spec.onResponse === 'function' ? spec.onResponse : null,
          script: meta.id
        });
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

