//! 集成测试：脚本装配与 GM 垫片生成。

use std::fs;
use std::path::Path;

use wxreader::core::settings::AppConfig;
use wxreader::web::userscript::runtime::{assemble, shim};
use wxreader::web::userscript::{ScriptRegistry, ScriptStore};

fn test_config(dir: &Path) -> AppConfig {
    let mut cfg = AppConfig::default();
    cfg.userscript.scripts_dir = dir.to_string_lossy().to_string();
    cfg
}

#[test]
fn empty_registry_emits_empty_script() {
    let cfg = AppConfig::default();
    let registry = ScriptRegistry::load(&cfg);
    let store = ScriptStore::new(std::env::temp_dir().join("wxreader-runtime-empty"));
    assert!(assemble(&registry, &store, &cfg, "https://weread.qq.com/").is_empty());
}

#[test]
fn assembles_matched_script_with_gm_shim() {
    let dir = std::env::temp_dir().join(format!("wxreader-runtime-{}", std::process::id()));
    let _ = fs::create_dir_all(&dir);
    let script = concat!(
        "// ==UserScript==\n",
        "// @name 示例\n",
        "// @match https://weread.qq.com/web/reader/*\n",
        "// @run-at document-end\n",
        "// ==/UserScript==\n",
        "GM_addStyle('.x{}');\n"
    );
    fs::write(dir.join("demo.user.js"), script).expect("写入脚本");

    let cfg = test_config(&dir);
    let registry = ScriptRegistry::load(&cfg);
    let store = ScriptStore::new(dir.clone());

    let matched = assemble(&registry, &store, &cfg, "https://weread.qq.com/web/reader/abc");
    assert!(matched.contains("GM_addStyle"));
    assert!(matched.contains("document-end"));
    assert!(matched.contains("__wxScripts"));

    let home = assemble(&registry, &store, &cfg, "https://weread.qq.com/");
    assert!(home.is_empty());

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn shim_exposes_fetch_interceptor_api() {
    let shim = shim();
    assert!(shim.contains("__wxInterceptors"));
    assert!(shim.contains("registerInterceptor"));
    assert!(shim.contains("window.fetch ="));
    assert!(shim.contains("onRequest"));
    assert!(shim.contains("onResponse"));
}

#[test]
fn shim_supports_host_forward_via_xhr_channel() {
    let shim = shim();
    // 宿主转发复用 gm_xhr IPC 链路，内部请求表与分发/收尾函数齐备。
    assert!(shim.contains("__wxHostReq"));
    assert!(shim.contains("__wxHostDispatch"));
    assert!(shim.contains("__wxHostFinish"));
    assert!(shim.contains("cmd: 'gm_xhr'"));
    assert!(shim.contains("forward === 'host'"));
}
