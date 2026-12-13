//! 集成测试：脚本键值存储读写往返。

use std::fs;

use wxreader::web::userscript::ScriptStore;

#[test]
fn set_get_delete_roundtrip() {
    let dir = std::env::temp_dir().join(format!("wxreader-store-{}", std::process::id()));
    let store = ScriptStore::new(dir.clone());

    store.set_value("ns/脚本", "speed", serde_json::json!(12));
    assert_eq!(store.load("ns/脚本").get("speed"), Some(&serde_json::json!(12)));
    assert_eq!(store.list_values("ns/脚本"), vec!["speed"]);

    store.delete_value("ns/脚本", "speed");
    assert!(store.load("ns/脚本").is_empty());

    let _ = fs::remove_dir_all(dir);
}
