//! 全局静态配置（YAML）。
//!
//! 与随运行时改动、即时落盘的 [`Preferences`](crate::core::config::Preferences)
//! 不同，本模块承载可调参的默认值与行为阈值：窗口尺寸、布局高度、节拍、
//! CDP 连接参数、阅读速度/步幅/语速区间等。
//!
//! 加载顺序：优先读取系统配置目录下的 `config.yaml`；文件缺失、损坏或字段
//! 留空时回退到编译期内嵌的 [`default.yaml`]，并在配置目录落盘一份模板便于修改。

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

use include_dir::{include_dir, Dir};

/// 编译期内嵌的默认配置模板。
static DEFAULT_CONFIG: Dir = include_dir!("$CARGO_MANIFEST_DIR/config");

fn default_yaml() -> &'static str {
    DEFAULT_CONFIG
        .get_file("default.yaml")
        .and_then(|f| f.contents_utf8())
        .unwrap_or("")
}

/// 窗口相关配置。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WindowConfig {
    /// 首次启动默认位置与尺寸。
    #[serde(default)]
    pub default: RectCfg,
    /// 窗口允许的最小尺寸。
    #[serde(default)]
    pub min_size: SizeCfg,
}

/// 矩形位置与尺寸（逻辑像素）。
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct RectCfg {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// 二维尺寸（逻辑像素）。
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct SizeCfg {
    pub width: f64,
    pub height: f64,
}

/// 外壳布局高度配置。
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct LayoutConfig {
    /// 顶部工具栏高度（逻辑像素）。
    #[serde(default = "default_toolbar_height")]
    pub toolbar_height: f64,
    /// 底部状态栏高度（逻辑像素）。
    #[serde(default = "default_statusbar_height")]
    pub statusbar_height: f64,
}

/// 节拍与翻章等待配置。
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct TimingConfig {
    /// 自动阅读滚动节拍（毫秒）。
    #[serde(default = "default_reading_tick_ms")]
    pub reading_tick_ms: u64,
    /// 定时阅读检查节拍（毫秒）。
    #[serde(default = "default_check_tick_ms")]
    pub check_tick_ms: u64,
    /// 翻章后等待新章正文就绪的秒数。
    #[serde(default = "default_chapter_wait_secs")]
    pub chapter_wait_secs: u64,
}

/// CDP 调试连接配置。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CdpConfig {
    /// 调试端口监听地址。
    #[serde(default = "default_cdp_host")]
    pub host: String,
    /// 调试端口。
    #[serde(default = "default_cdp_port")]
    pub port: u16,
    /// 连接超时（秒）。
    #[serde(default = "default_connect_timeout_secs")]
    pub connect_timeout_secs: u64,
    /// WebSocket 读取超时（秒）。
    #[serde(default = "default_read_timeout_secs")]
    pub read_timeout_secs: u64,
    /// 目录展开等待时长（毫秒）。
    #[serde(default = "default_catalog_open_wait_ms")]
    pub catalog_open_wait_ms: u64,
    /// 鼠标按下/抬起间隔（毫秒）。
    #[serde(default = "default_click_interval_ms")]
    pub click_interval_ms: u64,
}

/// 本地 HTTP 触发 API 配置。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiConfig {
    /// 是否启动本地 API 服务。
    #[serde(default = "default_api_enabled")]
    pub enabled: bool,
    /// 监听地址（建议保持回环地址，不对外暴露）。
    #[serde(default = "default_api_host")]
    pub host: String,
    /// 监听端口。
    #[serde(default = "default_api_port")]
    pub port: u16,
}

/// 内置油猴兼容脚本运行时配置。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserscriptConfig {
    /// 脚本运行时总开关。
    #[serde(default = "default_userscript_enabled")]
    pub enabled: bool,
    /// 脚本目录；留空使用配置目录下的 `scripts`。
    #[serde(default)]
    pub scripts_dir: String,
    /// 是否允许无元数据的纯 JS 脚本注入。
    #[serde(default)]
    pub allow_bare_js: bool,
    /// 是否允许 `@require` / `@resource` 远程下载。
    #[serde(default)]
    pub allow_remote_require: bool,
    /// 未声明 `@grant` 时默认开放的 GM 方法集。
    #[serde(default)]
    pub default_grant: Vec<String>,
    /// 跨域请求 User-Agent；留空使用默认值。
    #[serde(default = "default_user_agent")]
    pub user_agent: String,
}

impl Default for UserscriptConfig {
    fn default() -> Self {
        Self {
            enabled: default_userscript_enabled(),
            scripts_dir: String::new(),
            allow_bare_js: false,
            allow_remote_require: false,
            default_grant: Vec::new(),
            user_agent: default_user_agent(),
        }
    }
}

/// 阅读行为参数与区间配置。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReaderConfig {    /// 首页地址。
    #[serde(default = "default_home_url")]
    pub home_url: String,
    /// 阅读页地址前缀。
    #[serde(default = "default_book_prefix")]
    pub book_url_prefix: String,
    /// 默认滚动速度。
    #[serde(default = "default_speed")]
    pub default_speed: i32,
    /// 速度允许区间 [min, max]。
    #[serde(default = "default_speed_range")]
    pub speed_range: [i32; 2],
    /// 默认速度调节步幅。
    #[serde(default = "default_step")]
    pub default_step: i32,
    /// 步幅允许区间 [min, max]。
    #[serde(default = "default_step_range")]
    pub step_range: [i32; 2],
    /// 默认听读语速（1.0 为正常语速）。
    #[serde(default = "default_rate")]
    pub default_tts_rate: f64,
    /// 语速允许区间 [min, max]。
    #[serde(default = "default_rate_range")]
    pub tts_rate_range: [f64; 2],
}

/// 全局配置根结构。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default)]
    pub window: WindowConfig,
    #[serde(default)]
    pub layout: LayoutConfig,
    #[serde(default)]
    pub timing: TimingConfig,
    #[serde(default)]
    pub cdp: CdpConfig,
    #[serde(default)]
    pub reader: ReaderConfig,
    #[serde(default)]
    pub api: ApiConfig,
    #[serde(default)]
    pub userscript: UserscriptConfig,
}

// ---- 默认值（对齐重构前硬编码） ----

fn default_toolbar_height() -> f64 {
    54.0
}
fn default_statusbar_height() -> f64 {
    28.0
}
fn default_reading_tick_ms() -> u64 {
    85
}
fn default_check_tick_ms() -> u64 {
    100
}
fn default_chapter_wait_secs() -> u64 {
    6
}
fn default_cdp_host() -> String {
    "127.0.0.1".to_string()
}
fn default_cdp_port() -> u16 {
    9223
}
fn default_connect_timeout_secs() -> u64 {
    2
}
fn default_read_timeout_secs() -> u64 {
    3
}
fn default_catalog_open_wait_ms() -> u64 {
    1200
}
fn default_click_interval_ms() -> u64 {
    120
}
fn default_home_url() -> String {
    "https://weread.qq.com/".to_string()
}
fn default_book_prefix() -> String {
    "https://weread.qq.com/web/reader/".to_string()
}
fn default_speed() -> i32 {
    1
}
fn default_speed_range() -> [i32; 2] {
    [1, 100]
}
fn default_step() -> i32 {
    1
}
fn default_step_range() -> [i32; 2] {
    [1, 10]
}
fn default_rate() -> f64 {
    1.0
}
fn default_rate_range() -> [f64; 2] {
    [0.5, 2.0]
}
fn default_api_enabled() -> bool {
    true
}
fn default_api_host() -> String {
    "127.0.0.1".to_string()
}
fn default_api_port() -> u16 {
    8780
}
fn default_userscript_enabled() -> bool {
    true
}
fn default_user_agent() -> String {
    "WxReader/0.1".to_string()
}

impl Default for RectCfg {
    fn default() -> Self {
        Self {
            x: 640,
            y: 880,
            width: 640,
            height: 480,
        }
    }
}

impl Default for SizeCfg {
    fn default() -> Self {
        Self {
            width: 640.0,
            height: 480.0,
        }
    }
}

impl Default for LayoutConfig {
    fn default() -> Self {
        Self {
            toolbar_height: default_toolbar_height(),
            statusbar_height: default_statusbar_height(),
        }
    }
}

impl Default for TimingConfig {
    fn default() -> Self {
        Self {
            reading_tick_ms: default_reading_tick_ms(),
            check_tick_ms: default_check_tick_ms(),
            chapter_wait_secs: default_chapter_wait_secs(),
        }
    }
}

impl Default for CdpConfig {
    fn default() -> Self {
        Self {
            host: default_cdp_host(),
            port: default_cdp_port(),
            connect_timeout_secs: default_connect_timeout_secs(),
            read_timeout_secs: default_read_timeout_secs(),
            catalog_open_wait_ms: default_catalog_open_wait_ms(),
            click_interval_ms: default_click_interval_ms(),
        }
    }
}

impl Default for ApiConfig {
    fn default() -> Self {
        Self {
            enabled: default_api_enabled(),
            host: default_api_host(),
            port: default_api_port(),
        }
    }
}

impl Default for ReaderConfig {
    fn default() -> Self {
        Self {
            home_url: default_home_url(),
            book_url_prefix: default_book_prefix(),
            default_speed: default_speed(),
            speed_range: default_speed_range(),
            default_step: default_step(),
            step_range: default_step_range(),
            default_tts_rate: default_rate(),
            tts_rate_range: default_rate_range(),
        }
    }
}

impl ReaderConfig {
    /// 速度限制在配置区间内。
    pub fn clamp_speed(&self, v: i32) -> i32 {
        v.clamp(self.speed_range[0], self.speed_range[1])
    }

    /// 步幅限制在配置区间内。
    pub fn clamp_step(&self, v: i32) -> i32 {
        v.clamp(self.step_range[0], self.step_range[1])
    }

    /// 语速限制在配置区间内。
    pub fn clamp_rate(&self, v: f64) -> f64 {
        v.clamp(self.tts_rate_range[0], self.tts_rate_range[1])
    }
}

impl AppConfig {
    /// 运行时数据目录：存放配置文件、偏好与抓取正文，不写入可执行文件运行目录。
    ///
    /// Windows 下为 `%LOCALAPPDATA%\WxReader`（`C:\Users\<用户>\AppData\Local\WxReader`）；
    /// 其他平台回退到用户目录下的 `.local/share/WxReader`，均不可用时退回到当前目录。
    /// 后期便携（portable）模式可在此处改为优先使用可执行文件同级数据目录。
    pub fn config_dir() -> PathBuf {
        let base = dirs::data_local_dir()
            .or_else(|| dirs::home_dir().map(|h| h.join(".local/share")))
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("WxReader")
    }

    /// 全局配置文件完整路径。
    pub fn config_path() -> PathBuf {
        Self::config_dir().join("config.yaml")
    }

    /// 把旧版写入 Roaming（`dirs::config_dir`）的配置迁移到 Local 数据目录。
    ///
    /// 仅当本地缺少关键配置而旧目录存在时执行；本地已有文件不覆盖，
    /// 迁移后旧目录重命名为 `WxReader.legacy-backup` 作为回滚备份。
    pub fn migrate_legacy_config() {
        let local = Self::config_dir();
        let Some(legacy) = dirs::config_dir().map(|d| d.join("WxReader")) else {
            return;
        };
        if !legacy.is_dir() || legacy == local {
            return;
        }
        let local_has = local.join("config.yaml").exists() || local.join("WxReader.json").exists();
        if local_has {
            return;
        }
        let _ = fs::create_dir_all(&local);
        if let Ok(entries) = fs::read_dir(&legacy) {
            for entry in entries.flatten() {
                let src = entry.path();
                let Ok(rel) = src.strip_prefix(&legacy) else { continue };
                let dst = local.join(rel);
                if src.is_dir() {
                    copy_dir_all(&src, &dst);
                } else if !dst.exists() {
                    let _ = fs::copy(&src, &dst);
                }
            }
        }
        let backup = legacy.with_file_name("WxReader.legacy-backup");
        let _ = fs::rename(&legacy, &backup);
    }

    /// 把旧版扁平布局的 WebView2 用户数据（Cookie / 本地存储 / 缓存等）一次性迁移到
    /// 固定数据目录 `webview/EBWebView`。新库已有数据则不覆盖；须在创建 WebView2 前调用。
    pub fn migrate_webview_data() {
        let base = Self::config_dir();
        let webview_root = base.join("webview");
        let new_root = webview_root.join("EBWebView");
        // 以标记文件判断是否已迁移；空库的 Cookies 已存在但无数据，不能作为跳过依据。
        let marker = webview_root.join(".data-migrated");
        if marker.exists() {
            return;
        }
        let _ = fs::create_dir_all(&new_root);
        // 旧扁平布局条目：旧根目录项 -> 新 EBWebView 下相对路径。
        // 注意：Cookie 受 WebView2 DPAPI 加密保护，跨目录复制后解密失败的条目会被
        // 运行时清理，因此不在文件层迁移；登录态在新目录重新登录一次后持久保留。
        let mapping: &[(&str, &str)] = &[
            ("Local Storage", "Default/Local Storage"),
            ("IndexedDB", "Default/IndexedDB"),
            ("Cache", "Default/Cache"),
            ("GPUCache", "Default/GPUCache"),
            ("blob_storage", "Default/blob_storage"),
            ("databases", "Default/databases"),
        ];
        for (src_rel, dst_rel) in mapping {
            let src = base.join(src_rel);
            if !src.exists() {
                continue;
            }
            let dst = new_root.join(dst_rel);
            if src.is_dir() {
                copy_dir_all(&src, &dst);
            } else if !dst.exists() {
                if let Some(parent) = dst.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                let _ = fs::copy(&src, &dst);
            }
        }
        let _ = fs::write(marker, "1");
    }

    /// 加载全局配置；缺失或损坏时回退内置默认并落盘模板。
    pub fn load() -> Self {
        Self::migrate_legacy_config();
        let path = Self::config_path();
        let text = fs::read_to_string(&path).unwrap_or_default();

        if text.trim().is_empty() {
            // 首次启动：把内嵌模板写到配置目录，便于用户后续修改。
            let _ = fs::create_dir_all(Self::config_dir());
            let _ = fs::write(&path, default_yaml());
            return AppConfig::default();
        }

        serde_yaml::from_str::<AppConfig>(&text).unwrap_or_default()
    }

    /// 把当前全局配置写回 `config.yaml`（高级设置面板保存时调用）。
    pub fn save(&self) -> std::io::Result<()> {
        let dir = Self::config_dir();
        fs::create_dir_all(&dir)?;
        let text = serde_yaml::to_string(self).unwrap_or_default();
        fs::write(Self::config_path(), text)
    }
}

/// 递归复制目录；目标已存在的文件不覆盖。
fn copy_dir_all(src: &Path, dst: &Path) {
    let Ok(entries) = fs::read_dir(src) else { return };
    let _ = fs::create_dir_all(dst);
    for entry in entries.flatten() {
        let path = entry.path();
        let target = dst.join(entry.file_name());
        if path.is_dir() {
            copy_dir_all(&path, &target);
        } else if !target.exists() {
            let _ = fs::copy(&path, &target);
        }
    }
}
