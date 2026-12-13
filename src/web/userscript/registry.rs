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
        ensure_sample_script(&dir);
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

    /// 新建脚本文件：写入 UserScript 头与正文，注册到内存并持久化状态。
    pub fn add_script(
        &mut self,
        cfg: &UserscriptConfig,
        name: &str,
        url: &str,
        source: &str,
    ) -> Result<(), String> {
        let name = name.trim().to_string();
        let display = if name.is_empty() { "未命名脚本" } else { name.as_str() };
        let match_url = url.trim().to_string();
        let match_url = if match_url.is_empty() { "*://*/*".to_string() } else { match_url };

        let file_stem = slugify(display);
        let file_name = format!("{file_stem}.user.js");
        let path = unique_path(&self.scripts_dir, &file_name);

        let mut header = String::from("// ==UserScript==\n");
        header.push_str(&format!("// @name {display}\n"));
        header.push_str(&format!("// @match {match_url}\n"));
        header.push_str("// @run-at document-end\n");
        header.push_str("// ==/UserScript==\n");
        let body = if source.trim().is_empty() {
            "// 在此编写脚本逻辑\n".to_string()
        } else {
            source.to_string()
        };
        let content = format!("{header}{body}");

        std::fs::write(&path, content).map_err(|e| format!("写入脚本文件失败: {e}"))?;
        let file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or("脚本文件名无效")?
            .to_string();

        let script = register_file(&path, &file_name, cfg, &RegistryState::default());
        self.scripts.push(script);
        self.persist();
        Ok(())
    }

    /// 更新已有脚本：重写元数据头与正文，保留原文件路径与启停状态。
    pub fn update_script(
        &mut self,
        cfg: &UserscriptConfig,
        id: &str,
        name: &str,
        url: &str,
        source: &str,
    ) -> Result<(), String> {
        let Some(script) = self.scripts.iter_mut().find(|s| s.id == id) else {
            return Err("脚本不存在或已被删除".to_string());
        };

        let display = name.trim();
        let display = if display.is_empty() { script.file_name.as_str() } else { display };
        let match_url = url.trim();
        let match_url = if match_url.is_empty() { "*://*/*" } else { match_url };

        let mut header = String::from("// ==UserScript==\n");
        header.push_str(&format!("// @name {display}\n"));
        header.push_str(&format!("// @match {match_url}\n"));
        header.push_str("// @run-at document-end\n");
        header.push_str("// ==/UserScript==\n");
        let body = if source.trim().is_empty() {
            "// 在此编写脚本逻辑\n".to_string()
        } else {
            source.to_string()
        };
        let content = format!("{header}{body}");

        std::fs::write(&script.path, content).map_err(|e| format!("写入脚本文件失败: {e}"))?;

        let enabled = script.enabled;
        let refreshed = register_file(&script.path, &script.file_name, cfg, &RegistryState::default());
        *script = refreshed;
        script.enabled = enabled;
        self.persist();
        Ok(())
    }

    /// 从本地文件导入脚本：复制到脚本目录（重名加序号），注册并持久化。
    pub fn import_script(&mut self, cfg: &UserscriptConfig, src: &Path) -> Result<(), String> {
        let ext = src
            .extension()
            .and_then(|e| e.to_str())
            .ok_or("脚本文件缺少扩展名")?;
        if ext != "user.js" && ext != "js" {
            return Err("仅支持 .user.js / .js 脚本文件".to_string());
        }
        let file_name = src
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or("脚本文件名无效")?
            .to_string();
        let dest = unique_path(&self.scripts_dir, &file_name);
        std::fs::copy(src, &dest).map_err(|e| format!("复制脚本文件失败: {e}"))?;

        let file_name = dest
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or("脚本文件名无效")?
            .to_string();
        let script = register_file(&dest, &file_name, cfg, &RegistryState::default());
        self.scripts.push(script);
        self.persist();
        Ok(())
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

/// 把展示名清洗为可用文件茎：保留字母数字与中文，其余替换为 `-`，合并连续分隔符。
fn slugify(name: &str) -> String {
    let mut out: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || ('\u{4e00}'..='\u{9fff}').contains(&c) {
                c
            } else {
                '-'
            }
        })
        .collect();
    while out.contains("--") {
        out = out.replace("--", "-");
    }
    let trimmed = out.trim_matches('-');
    if trimmed.is_empty() {
        "script".to_string()
    } else {
        trimmed.to_string()
    }
}

/// 在目录下为文件名取唯一路径；冲突时追加 `(n)` 序号。
fn unique_path(dir: &Path, file_name: &str) -> PathBuf {
    let candidate = dir.join(file_name);
    if !candidate.exists() {
        return candidate;
    }
    let stem = Path::new(file_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("script");
    let ext = Path::new(file_name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("js");
    let mut n = 1;
    loop {
        let candidate = dir.join(format!("{stem} ({n}).{ext}"));
        if !candidate.exists() {
            return candidate;
        }
        n += 1;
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

/// 首次启动（脚本目录下无任何 `.user.js`）时，把内嵌示例脚本拷贝到脚本目录。
fn ensure_sample_script(dir: &Path) {
    let has_script = fs::read_dir(dir)
        .ok()
        .map(|entries| {
            entries.flatten().any(|e| {
                e.path()
                    .is_file()
                    && e.path()
                        .file_name()
                        .and_then(|n| n.to_str())
                        .map(|n| n.ends_with(".user.js"))
                        .unwrap_or(false)
            })
        })
        .unwrap_or(false);
    if has_script {
        return;
    }
    let sample = crate::web::assets::read_text("userscript/demo-reading-helper.user.js");
    if sample.is_empty() {
        return;
    }
    let _ = fs::write(dir.join("demo-reading-helper.user.js"), sample);
}

/// 去掉 UserScript 元数据头块，返回脚本正文（供编辑弹框回填）。
fn strip_header(source: &str) -> String {
    let lines: Vec<&str> = source.lines().collect();
    let mut start: Option<usize> = None;
    let mut end: Option<usize> = None;
    for (i, line) in lines.iter().enumerate() {
        match line.trim() {
            "// ==UserScript==" => start = Some(i),
            "// ==/UserScript==" => {
                end = Some(i);
                break;
            }
            _ => {}
        }
    }
    match (start, end) {
        (Some(s), Some(e)) => lines[..s]
            .iter()
            .chain(lines[e + 1..].iter())
            .copied()
            .collect::<Vec<_>>()
            .join("\n")
            .trim_matches('\n')
            .to_string(),
        _ => source.trim().to_string(),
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

/// 脚本管理面板展示用摘要（含脚本正文，供编辑弹框回填）。
#[derive(Debug, Clone, Serialize)]
pub struct ScriptSummary {
    /// 稳定标识。
    pub id: String,
    /// 展示名（裸脚本退化为文件名）。
    pub name: String,
    /// 命名空间。
    pub namespace: String,
    /// `@match` 标准匹配模式。
    pub matches: Vec<String>,
    /// 是否启用。
    pub enabled: bool,
    /// 脚本正文。
    pub source: String,
    /// 不可用原因；`None` 表示正常。
    pub error: Option<String>,
}

impl ScriptRegistry {
    /// 全部脚本的面板摘要。
    pub fn summaries(&self) -> Vec<ScriptSummary> {
        self.scripts
            .iter()
            .map(|s| {
                let (name, namespace, matches) = s
                    .manifest
                    .as_ref()
                    .map(|m| (m.name.clone(), m.namespace.clone(), m.matches.clone()))
                    .unwrap_or_else(|| (s.file_name.clone(), String::new(), Vec::new()));
                let source = strip_header(&fs::read_to_string(&s.path).unwrap_or_default());
                ScriptSummary {
                    id: s.id.clone(),
                    name,
                    namespace,
                    matches,
                    enabled: s.enabled,
                    source,
                    error: s.error.clone(),
                }
            })
            .collect()
    }
}

