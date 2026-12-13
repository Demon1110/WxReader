//! 脚本注册表：扫描脚本目录、解析元数据、维护启停状态并持久化。
//!
//! 注册表在应用启动时构建；页面加载后按当前 URL 挑选已启用且匹配的脚本，
//! 交由运行时装配注入（脚本正文与 GM API 绑定在后续里程碑接入）。

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::core::settings::{AppConfig, UserscriptConfig};
use crate::web::userscript::manifest::ScriptManifest;
use crate::web::userscript::matcher::UrlMatcher;

/// 注册表内单个脚本条目。
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct RegisteredScript {
    /// 稳定标识：`namespace/name`，缺失时为文件名。
    pub id: String,
    /// 文件名（含扩展名）。
    pub file_name: String,
    /// 脚本文件绝对路径。
    pub path: PathBuf,
    /// 解析后的元数据；裸脚本为 `None`。
    pub manifest: Option<ScriptManifest>,
    /// URL 匹配器；裸脚本匹配所有页面。
    pub matcher: UrlMatcher,
    /// 是否启用。
    pub enabled: bool,
    /// 不可用原因（解析失败、裸脚本被禁等）；`None` 表示正常。
    pub error: Option<String>,
}

impl RegisteredScript {
    /// 脚本稳定标识。
    pub fn id(&self) -> &str {
        &self.id
    }

    /// 解析后的元数据；裸脚本为 `None`。
    pub fn manifest(&self) -> Option<&ScriptManifest> {
        self.manifest.as_ref()
    }

    /// URL 匹配器。
    #[allow(dead_code)]
    pub fn matcher(&self) -> &UrlMatcher {
        &self.matcher
    }

    /// 脚本文件路径。
    pub fn path(&self) -> &PathBuf {
        &self.path
    }
}

/// 启停状态持久化结构：`id -> 是否启用`。
#[derive(Debug, Default, Serialize, Deserialize)]
struct RegistryState {
    #[serde(default)]
    entries: HashMap<String, bool>,
}

/// 全部已注册脚本。
#[derive(Debug, Clone, Default)]
pub struct ScriptRegistry {
    scripts: Vec<RegisteredScript>,
    scripts_dir: PathBuf,
}

#[allow(dead_code)]
impl ScriptRegistry {
    /// 按配置构建注册表：扫描脚本目录并恢复启停状态。
    pub fn load(cfg: &AppConfig) -> Self {
        if !cfg.userscript.enabled {
            return Self::default();
        }
        let dir = scripts_dir(&cfg.userscript);
        let _ = fs::create_dir_all(&dir);
        let state = read_state(&dir);

        let mut scripts = Vec::new();
        if let Ok(entries) = fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_file() {
                    continue;
                }
                let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                if !file_name.ends_with(".user.js") {
                    continue;
                }
                scripts.push(register_file(&path, file_name, &cfg.userscript, &state));
            }
        }

        Self { scripts, scripts_dir: dir }
    }

    /// 脚本目录路径（配置留空时落到配置目录下的 `scripts`）。
    pub fn scripts_dir(&self) -> &Path {
        &self.scripts_dir
    }

    /// 全部脚本条目（只读遍历）。
    pub fn iter(&self) -> impl Iterator<Item = &RegisteredScript> {
        self.scripts.iter()
    }

    /// 按标识查找脚本。
    pub fn get(&self, id: &str) -> Option<&RegisteredScript> {
        self.scripts.iter().find(|s| s.id == id)
    }

    /// 给定页面地址，返回已启用且匹配的脚本。
    pub fn enabled_for(&self, url: &str) -> Vec<&RegisteredScript> {
        self.scripts
            .iter()
            .filter(|s| s.enabled && s.error.is_none() && s.matcher.matches(url))
            .collect()
    }

    /// 设置脚本启停状态并落盘。
    pub fn set_enabled(&mut self, id: &str, enabled: bool) {
        let Some(script) = self.scripts.iter_mut().find(|s| s.id == id) else {
            return;
        };
        script.enabled = enabled;
        self.persist();
    }

    /// 重新扫描目录，保留已有启停状态。
    pub fn reload(&mut self, cfg: &AppConfig) {
        let previous: HashMap<String, bool> = self
            .scripts
            .iter()
            .map(|s| (s.id.clone(), s.enabled))
            .collect();
        let dir = scripts_dir(&cfg.userscript);
        let _ = fs::create_dir_all(&dir);

        let mut scripts = Vec::new();
        if let Ok(entries) = fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_file() {
                    continue;
                }
                let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                if !file_name.ends_with(".user.js") {
                    continue;
                }
                let mut script = register_file(&path, file_name, &cfg.userscript, &RegistryState::default());
                if let Some(prev) = previous.get(&script.id) {
                    script.enabled = *prev;
                }
                scripts.push(script);
            }
        }
        self.scripts = scripts;
        self.scripts_dir = dir;
        self.persist();
    }

    /// 把当前启停状态写入注册表文件。
    fn persist(&self) {
        let state = RegistryState {
            entries: self
                .scripts
                .iter()
                .map(|s| (s.id.clone(), s.enabled))
                .collect(),
        };
        if let Ok(text) = serde_json::to_string_pretty(&state) {
            let _ = fs::write(state_path(&self.scripts_dir), text);
        }
    }
}

/// 解析单个脚本文件并注册为条目。
fn register_file(
    path: &Path,
    file_name: &str,
    cfg: &UserscriptConfig,
    state: &RegistryState,
) -> RegisteredScript {
    let source = fs::read_to_string(path).unwrap_or_default();

    match ScriptManifest::parse(&source, file_name) {
        Some(manifest) => {
            let id = manifest.id(file_name);
            let matcher = UrlMatcher::from_manifest(&manifest);
            let enabled = state.entries.get(&id).copied().unwrap_or(true);
            RegisteredScript {
                id,
                file_name: file_name.to_string(),
                path: path.to_path_buf(),
                manifest: Some(manifest),
                matcher,
                enabled,
                error: None,
            }
        }
        None => {
            let id = file_name.to_string();
            if cfg.allow_bare_js {
                let enabled = state.entries.get(&id).copied().unwrap_or(false);
                RegisteredScript {
                    id,
                    file_name: file_name.to_string(),
                    path: path.to_path_buf(),
                    manifest: None,
                    matcher: UrlMatcher::default(),
                    enabled,
                    error: Some("无 UserScript 元数据头，按裸脚本处理".to_string()),
                }
            } else {
                RegisteredScript {
                    id,
                    file_name: file_name.to_string(),
                    path: path.to_path_buf(),
                    manifest: None,
                    matcher: UrlMatcher::default(),
                    enabled: false,
                    error: Some("缺少元数据头，未启用（可在配置放开 allow_bare_js）".to_string()),
                }
            }
        }
    }
}

/// 解析脚本目录：配置优先，否则配置目录下 `scripts`。
fn scripts_dir(cfg: &UserscriptConfig) -> PathBuf {
    if !cfg.scripts_dir.trim().is_empty() {
        return PathBuf::from(cfg.scripts_dir.trim());
    }
    AppConfig::config_dir().join("scripts")
}

fn state_path(dir: &Path) -> PathBuf {
    dir.join("registry.json")
}

/// 读取持久化的启停状态；损坏或缺失时返回空状态。
fn read_state(dir: &Path) -> RegistryState {
    fs::read_to_string(state_path(dir))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
