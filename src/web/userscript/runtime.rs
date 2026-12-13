//! 第三方脚本装配：生成 GM 垫片、独立作用域包装与按 `@run-at` 调度的注入脚本。
//!
//! 装配脚本在内容 WebView 初始化阶段注入；每个脚本以 IIFE 隔离，顶层变量互不泄漏。
//! GM 方法经垫片转发到宿主 IPC；脚本执行异常被捕获并上报，不影响内置功能。

use serde_json::json;

use crate::web::userscript::manifest::RunAt;
use crate::web::userscript::registry::ScriptRegistry;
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
pub fn assemble(registry: &ScriptRegistry, store: &ScriptStore, url: &str) -> String {
    let metas: Vec<serde_json::Value> = registry
        .enabled_for(url)
        .iter()
        .filter_map(|s| {
            s.manifest().map(|m| {
                json!({
                    "id": s.id(),
                    "name": m.name,
                    "namespace": m.namespace,
                    "version": m.version,
                    "description": m.description,
                    "runAt": run_at_str(m.run_at),
                    "source": m.source,
                    "store": store.load(s.id()),
                })
            })
        })
        .collect();

    if metas.is_empty() {
        return String::new();
    }
    let metas_json = serde_json::to_string(&metas).unwrap_or_else(|_| "[]".to_string());

    format!("{}\nvar __wxScripts = {};", SHIM, metas_json)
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

  __wxScripts.forEach(__run);
})();
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::settings::AppConfig;

    fn test_config(dir: &std::path::Path) -> AppConfig {
        let mut cfg = AppConfig::default();
        cfg.userscript.scripts_dir = dir.to_string_lossy().to_string();
        cfg
    }

    #[test]
    fn empty_registry_emits_empty_script() {
        let cfg = AppConfig::default();
        let registry = ScriptRegistry::load(&cfg);
        let store = ScriptStore::new(std::env::temp_dir().join("wxreader-runtime-empty"));
        assert!(assemble(&registry, &store, "https://weread.qq.com/").is_empty());
    }

    #[test]
    fn assembles_matched_script_with_gm_shim() {
        let dir = std::env::temp_dir().join(format!("wxreader-runtime-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let script = concat!(
            "// ==UserScript==\n",
            "// @name 示例\n",
            "// @match https://weread.qq.com/web/reader/*\n",
            "// @run-at document-end\n",
            "// ==/UserScript==\n",
            "GM_addStyle('.x{}');\n"
        );
        std::fs::write(dir.join("demo.user.js"), script).expect("写入脚本");

        let cfg = test_config(&dir);
        let registry = ScriptRegistry::load(&cfg);
        let store = ScriptStore::new(dir.clone());

        let matched = assemble(&registry, &store, "https://weread.qq.com/web/reader/abc");
        assert!(matched.contains("GM_addStyle"));
        assert!(matched.contains("document-end"));
        assert!(matched.contains("__wxScripts"));

        let home = assemble(&registry, &store, "https://weread.qq.com/");
        assert!(home.is_empty());

        let _ = std::fs::remove_dir_all(dir);
    }
}
