//! 第三方脚本键值存储：按脚本分桶，JSON 落盘到脚本目录 `store/`。
//!
//! 每个脚本一个存储文件，键值对以 JSON 对象保存；读写由宿主代理，
//! 页面垫片同步读内存、异步落盘，避免阻塞脚本执行。

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use serde_json::Value;

/// 脚本存储读写入口。
pub struct ScriptStore {
    /// 存储文件所在目录。
    dir: PathBuf,
}

impl ScriptStore {
    /// 基于脚本目录构造（存储位于其下 `store/`）。
    pub fn new(scripts_dir: PathBuf) -> Self {
        Self {
            dir: scripts_dir.join("store"),
        }
    }

    /// 读取脚本全部键值；缺失或损坏时返回空表。
    pub fn load(&self, script_id: &str) -> HashMap<String, Value> {
        fs::read_to_string(self.path(script_id))
            .ok()
            .and_then(|text| serde_json::from_str::<HashMap<String, Value>>(&text).ok())
            .unwrap_or_default()
    }

    /// 写入单个键值并落盘。
    pub fn set_value(&self, script_id: &str, key: &str, value: Value) {
        let mut map = self.load(script_id);
        map.insert(key.to_string(), value);
        self.persist(script_id, &map);
    }

    /// 删除键并落盘。
    pub fn delete_value(&self, script_id: &str, key: &str) {
        let mut map = self.load(script_id);
        map.remove(key);
        self.persist(script_id, &map);
    }

    /// 列出脚本全部键。
    #[allow(dead_code)]
    pub fn list_values(&self, script_id: &str) -> Vec<String> {
        self.load(script_id).into_keys().collect()
    }

    /// 落盘整个脚本存储。
    fn persist(&self, script_id: &str, map: &HashMap<String, Value>) {
        let _ = fs::create_dir_all(&self.dir);
        if let Ok(text) = serde_json::to_string_pretty(map) {
            let _ = fs::write(self.path(script_id), text);
        }
    }

    /// 脚本存储文件路径（标识中的路径分隔符替换为下划线）。
    fn path(&self, script_id: &str) -> PathBuf {
        let safe = script_id
            .chars()
            .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
            .collect::<String>();
        self.dir.join(format!("{safe}.json"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
