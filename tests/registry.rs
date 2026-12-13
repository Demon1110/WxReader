//! 集成测试：脚本注册表扫描、匹配与启停持久化。

use std::fs;
use std::path::Path;

use wxreader::core::settings::AppConfig;
use wxreader::web::userscript::ScriptRegistry;

fn test_config(dir: &Path) -> AppConfig {
    let mut cfg = AppConfig::default();
    cfg.userscript.scripts_dir = dir.to_string_lossy().to_string();
    cfg
}

#[test]
fn scans_scripts_and_persists_toggle() {
    let dir = std::env::temp_dir().join(format!("wxreader-registry-{}", std::process::id()));
    let _ = fs::create_dir_all(&dir);

    let script = concat!(
        "// ==UserScript==\n",
        "// @name 示例\n",
        "// @match https://weread.qq.com/web/reader/*\n",
        "// ==/UserScript==\n",
        "console.log('ok');\n"
    );
    fs::write(dir.join("demo.user.js"), script).expect("写入脚本");

    let cfg = test_config(&dir);
    let mut registry = ScriptRegistry::load(&cfg);

    assert_eq!(registry.iter().count(), 1);
    let reader_url = "https://weread.qq.com/web/reader/abc";
    assert_eq!(registry.enabled_for(reader_url).len(), 1);
    assert!(registry.enabled_for("https://weread.qq.com/").is_empty());

    let id = registry.iter().next().unwrap().id.clone();
    registry.set_enabled(&id, false);
    assert!(registry.enabled_for(reader_url).is_empty());

    // reload 后启停状态保持。
    registry.reload(&cfg);
    assert!(!registry.get(&id).unwrap().enabled);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn summaries_expose_name_match_and_enabled() {
    let dir = std::env::temp_dir().join(format!("wxreader-registry-sum-{}", std::process::id()));
    let _ = fs::create_dir_all(&dir);

    let script = concat!(
        "// ==UserScript==\n",
        "// @name 示例摘要\n",
        "// @namespace wxreader/demo\n",
        "// @match https://weread.qq.com/web/reader/*\n",
        "// ==/UserScript==\n",
        "console.log('ok');\n"
    );
    fs::write(dir.join("demo.user.js"), script).expect("写入脚本");

    let cfg = test_config(&dir);
    let registry = ScriptRegistry::load(&cfg);

    let summaries = registry.summaries();
    assert_eq!(summaries.len(), 1);
    let summary = &summaries[0];
    assert_eq!(summary.name, "示例摘要");
    assert_eq!(summary.namespace, "wxreader/demo");
    assert_eq!(summary.matches, vec!["https://weread.qq.com/web/reader/*"]);
    assert!(summary.enabled);
    assert!(summary.error.is_none());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn add_script_writes_file_and_registers() {
    let dir = std::env::temp_dir().join(format!("wxreader-registry-add-{}", std::process::id()));
    let _ = fs::create_dir_all(&dir);

    let cfg = test_config(&dir);
    let mut registry = ScriptRegistry::load(&cfg);

    registry
        .add_script(&cfg.userscript, "测试脚本", "https://example.com/*", "console.log(1);")
        .unwrap();

    assert_eq!(registry.iter().count(), 1);
    let summary = registry.summaries();
    assert_eq!(summary[0].name, "测试脚本");
    assert_eq!(summary[0].matches, vec!["https://example.com/*"]);
    assert!(summary[0].enabled);

    let content = fs::read_to_string(registry.iter().next().unwrap().path()).unwrap();
    assert!(content.contains("@name 测试脚本"));
    assert!(content.contains("@match https://example.com/*"));
    assert!(content.contains("console.log(1);"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn import_script_copies_file_and_registers() {
    let dir = std::env::temp_dir().join(format!("wxreader-registry-imp-{}", std::process::id()));
    let src_dir = std::env::temp_dir().join(format!("wxreader-registry-src-{}", std::process::id()));
    let _ = fs::create_dir_all(&dir);
    let _ = fs::create_dir_all(&src_dir);

    let script = concat!(
        "// ==UserScript==\n",
        "// @name 导入脚本\n",
        "// @match https://a.com/*\n",
        "// ==/UserScript==\n",
        "console.log(2);\n"
    );
    let src = src_dir.join("imp.user.js");
    fs::write(&src, script).unwrap();

    let cfg = test_config(&dir);
    let mut registry = ScriptRegistry::load(&cfg);
    registry.import_script(&cfg.userscript, &src).unwrap();

    assert_eq!(registry.iter().count(), 1);
    let summary = registry.summaries();
    assert_eq!(summary[0].name, "导入脚本");
    assert_eq!(summary[0].matches, vec!["https://a.com/*"]);
    assert!(dir.join("imp.user.js").exists());

    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(&src_dir);
}
