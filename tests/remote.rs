//! 集成测试：远程 `@require` / `@resource` 下载缓存与本地依赖解析。

use std::fs;
use std::path::Path;

use wxreader::core::settings::AppConfig;
use wxreader::web::userscript::remote::RemoteBlob;
use wxreader::web::userscript::resource::from_remote;
use wxreader::web::userscript::runtime::assemble;
use wxreader::web::userscript::{ScriptRegistry, ScriptStore};

fn test_config(dir: &Path) -> AppConfig {
    let mut cfg = AppConfig::default();
    cfg.userscript.scripts_dir = dir.to_string_lossy().to_string();
    cfg
}

#[test]
fn local_require_prepended_to_main_script() {
    let dir = std::env::temp_dir().join(format!("wxreader-require-{}", std::process::id()));
    let _ = fs::create_dir_all(&dir);

    fs::write(dir.join("lib.js"), "var __wxDep = 42;").expect("写入依赖脚本");
    let script = concat!(
        "// ==UserScript==\n",
        "// @name 本地依赖\n",
        "// @match https://weread.qq.com/web/reader/*\n",
        "// @require lib.js\n",
        "// ==/UserScript==\n",
        "console.log(__wxDep);\n"
    );
    fs::write(dir.join("demo.user.js"), script).expect("写入主脚本");

    let cfg = test_config(&dir);
    let registry = ScriptRegistry::load(&cfg);
    let store = ScriptStore::new(dir.clone());

    let assembled = assemble(&registry, &store, &cfg, "https://weread.qq.com/web/reader/abc");
    assert!(assembled.contains("var __wxDep = 42;"));
    assert!(assembled.contains("console.log(__wxDep);"));

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn remote_require_skipped_when_disabled() {
    let dir = std::env::temp_dir().join(format!("wxreader-require-off-{}", std::process::id()));
    let _ = fs::create_dir_all(&dir);

    let script = concat!(
        "// ==UserScript==\n",
        "// @name 远程依赖\n",
        "// @match https://weread.qq.com/web/reader/*\n",
        "// @require https://example.com/dep.js\n",
        "// ==/UserScript==\n",
        "console.log('main');\n"
    );
    fs::write(dir.join("demo.user.js"), script).expect("写入主脚本");

    // 默认 allow_remote_require = false：不发起远程请求，依赖被跳过。
    let cfg = test_config(&dir);
    let registry = ScriptRegistry::load(&cfg);
    let store = ScriptStore::new(dir.clone());

    let assembled = assemble(&registry, &store, &cfg, "https://weread.qq.com/web/reader/abc");
    assert!(assembled.contains("\"requires\":[]"));

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn from_remote_builds_data_url_and_text() {
    let text_blob = RemoteBlob {
        bytes: b"hello world".to_vec(),
        mime: "text/plain".to_string(),
    };
    let text_resource = from_remote("tip", "https://x/t.txt", &text_blob);
    assert_eq!(text_resource.text, "hello world");
    assert!(text_resource.data_url.starts_with("data:text/plain;base64,"));

    let binary_blob = RemoteBlob {
        bytes: vec![0x89, 0x50, 0x4e, 0x47],
        mime: "image/png".to_string(),
    };
    let binary_resource = from_remote("icon", "https://x/a.png", &binary_blob);
    assert!(binary_resource.text.is_empty());
    assert!(binary_resource.data_url.starts_with("data:image/png;base64,"));
}

#[test]
fn shared_require_loaded_only_once() {
    let dir = std::env::temp_dir().join(format!("wxreader-require-shared-{}", std::process::id()));
    let _ = fs::create_dir_all(&dir);

    fs::write(dir.join("lib.js"), "var __shared = 1; //shared-dep").expect("写入共享依赖");
    let script_a = concat!(
        "// ==UserScript==\n",
        "// @name 脚本 A\n",
        "// @match https://weread.qq.com/web/reader/*\n",
        "// @require lib.js\n",
        "// ==/UserScript==\n",
        "console.log('A');\n"
    );
    let script_b = concat!(
        "// ==UserScript==\n",
        "// @name 脚本 B\n",
        "// @match https://weread.qq.com/web/reader/*\n",
        "// @require lib.js\n",
        "// ==/UserScript==\n",
        "console.log('B');\n"
    );
    fs::write(dir.join("a.user.js"), script_a).expect("写入脚本 A");
    fs::write(dir.join("b.user.js"), script_b).expect("写入脚本 B");

    let cfg = test_config(&dir);
    let registry = ScriptRegistry::load(&cfg);
    let store = ScriptStore::new(dir.clone());

    let assembled = assemble(&registry, &store, &cfg, "https://weread.qq.com/web/reader/abc");
    // 共享依赖只前置一次：标记出现在 A 的正文与 A 的 requires 元数据中，
    // B 不再重复前置（未去重时标记会出现 4 次）。
    assert_eq!(assembled.matches("//shared-dep").count(), 2);
    assert!(assembled.contains("console.log('A');"));
    assert!(assembled.contains("console.log('B');"));

    let _ = fs::remove_dir_all(dir);
}
