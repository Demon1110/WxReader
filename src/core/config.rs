//! 用户运行时偏好持久化，对齐原项目 `Preferences.py`。
//!
//! 偏好文件存放于系统配置目录下的 `WxReader/WxReader.json`，
//! 首次启动以全局配置 [`AppConfig`](crate::core::settings::AppConfig) 为默认值，
//! 后续变更即时落盘。可调区间与默认值见 `config/default.yaml`。

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use crate::core::settings::AppConfig;

/// 窗口尺寸矩形：`[x, y, width, height]`
pub type WinRect = [i32; 4];

fn default_rect() -> WinRect {
    [640, 480, 640, 480]
}

/// 用户配置项（键名保持与原 Python 版本一致，便于迁移旧配置）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Preferences {
    /// 滚动速度（区间见配置 `reader.speed_range`）
    #[serde(rename = "reader.speed", default)]
    pub speed: i32,
    /// 速度调节步幅（区间见配置 `reader.step_range`）
    #[serde(rename = "reader.step", default)]
    pub step: i32,
    /// 是否处于自动阅读状态
    #[serde(rename = "reader.scrollable", default)]
    pub scrollable: bool,
    /// 听读语速（区间见配置 `reader.tts_rate_range`）
    #[serde(rename = "reader.tts_rate", default = "default_rate")]
    pub tts_rate: f64,
    /// 工具栏是否展开（原 pinned 语义：收起/展开）
    #[serde(rename = "reader.pinned", default = "default_true")]
    pub pinned: bool,
    /// 最近一次访问的页面地址
    #[serde(rename = "reader.latest_url", default)]
    pub latest_url: String,

    #[serde(rename = "general.win_rect", default = "default_rect")]
    pub win_rect: WinRect,
    #[serde(rename = "profile.win_rect", default = "default_rect")]
    pub profile_win_rect: WinRect,
    #[serde(rename = "about.win_rect", default = "default_rect")]
    pub about_win_rect: WinRect,
    #[serde(rename = "help.win_rect", default = "default_rect")]
    pub help_win_rect: WinRect,
    #[serde(rename = "sponsor.win_rect", default = "default_rect")]
    pub sponsor_win_rect: WinRect,
    #[serde(rename = "timing.win_rect", default = "default_rect")]
    pub timing_win_rect: WinRect,

    /// 读完通知 GET 接口
    #[serde(rename = "profile.notice_url", default)]
    pub notice_url: String,

    /// 定时阅读：是否每天生效
    #[serde(rename = "timing.every_day", default)]
    pub timing_every_day: bool,
    /// 定时开始时间（当天毫秒数）
    #[serde(rename = "timing.start_time", default)]
    pub timing_start: i64,
    /// 定时结束时间（当天毫秒数）
    #[serde(rename = "timing.stop_time", default)]
    pub timing_stop: i64,

    /// 兼容旧版本中未建模的额外键，读取时保留、写回时不丢失。
    #[serde(flatten)]
    extra: HashMap<String, serde_json::Value>,
}

fn default_rate() -> f64 {
    1.0
}
fn default_true() -> bool {
    true
}

impl Preferences {
    /// 配置文件所在目录。
    pub fn config_dir() -> PathBuf {
        AppConfig::config_dir()
    }

    /// 配置文件完整路径。
    pub fn config_path() -> PathBuf {
        Self::config_dir().join("WxReader.json")
    }

    /// 读取偏好；缺失或损坏时以全局配置为默认值并落盘。
    pub fn load(cfg: &AppConfig) -> Self {
        let path = Self::config_path();
        let exists = path.exists();
        let mut pref = match fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str::<Preferences>(&text).unwrap_or_default(),
            Err(_) => Preferences::default(),
        };
        // 全新启动：窗口位置与尺寸取自全局配置 `window.default`。
        if !exists {
            let d = &cfg.window.default;
            pref.win_rect = [d.x, d.y, d.width, d.height];
        }
        pref.sync_defaults(cfg);
        pref
    }

    /// 补齐缺失/越界字段，默认值与区间取自全局配置。
    fn sync_defaults(&mut self, cfg: &AppConfig) {
        let r = &cfg.reader;
        if self.latest_url.is_empty() {
            self.latest_url = r.home_url.clone();
        }
        if self.speed <= 0 {
            self.speed = r.default_speed;
        }
        self.speed = r.clamp_speed(self.speed);
        if self.step <= 0 {
            self.step = r.default_step;
        }
        self.step = r.clamp_step(self.step);
        if !(r.tts_rate_range[0]..=r.tts_rate_range[1]).contains(&self.tts_rate) {
            self.tts_rate = r.default_tts_rate;
        }
    }

    /// 写入磁盘。
    pub fn save(&self) -> std::io::Result<()> {
        let dir = Self::config_dir();
        fs::create_dir_all(&dir)?;
        let text = serde_json::to_string_pretty(self)?;
        fs::write(Self::config_path(), text)
    }
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            speed: 1,
            step: 1,
            scrollable: false,
            tts_rate: default_rate(),
            pinned: default_true(),
            latest_url: String::new(),
            win_rect: default_rect(),
            profile_win_rect: default_rect(),
            about_win_rect: default_rect(),
            help_win_rect: default_rect(),
            sponsor_win_rect: default_rect(),
            timing_win_rect: default_rect(),
            notice_url: String::new(),
            timing_every_day: false,
            timing_start: 0,
            timing_stop: 0,
            extra: HashMap::new(),
        }
    }
}
