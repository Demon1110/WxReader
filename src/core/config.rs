//! 用户配置持久化，对齐原项目 `Preferences.py`。
//!
//! 配置文件存放于系统配置目录下的 `WxReader/WxReader.json`，
//! 首次启动写入默认值，后续变更即时落盘。

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

/// 窗口尺寸矩形：`[x, y, width, height]`
pub type WinRect = [i32; 4];

fn default_rect() -> WinRect {
    [640, 480, 640, 480]
}

/// 用户配置项（键名保持与原 Python 版本一致，便于迁移旧配置）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Preferences {
    /// 滚动速度（1-100）
    #[serde(rename = "reader.speed", default = "default_speed")]
    pub speed: i32,
    /// 速度调节步幅（1-10）
    #[serde(rename = "reader.step", default = "default_step")]
    pub step: i32,
    /// 是否处于自动阅读状态
    #[serde(rename = "reader.scrollable", default = "default_false")]
    pub scrollable: bool,
    /// 听读语速（0.5–2.0，1.0 为正常语速）
    #[serde(rename = "reader.tts_rate", default = "default_rate")]
    pub tts_rate: f64,
    /// 工具栏是否展开（原 pinned 语义：收起/展开）
    #[serde(rename = "reader.pinned", default = "default_true")]
    pub pinned: bool,
    /// 最近一次访问的页面地址
    #[serde(rename = "reader.latest_url", default = "default_url")]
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
    #[serde(rename = "profile.notice_url", default = "default_empty")]
    pub notice_url: String,

    /// 定时阅读：是否每天生效
    #[serde(rename = "timing.every_day", default = "default_false")]
    pub timing_every_day: bool,
    /// 定时开始时间（当天毫秒数）
    #[serde(rename = "timing.start_time", default = "default_zero")]
    pub timing_start: i64,
    /// 定时结束时间（当天毫秒数）
    #[serde(rename = "timing.stop_time", default = "default_zero")]
    pub timing_stop: i64,

    /// 兼容旧版本中未建模的额外键，读取时保留、写回时不丢失。
    #[serde(flatten)]
    extra: HashMap<String, serde_json::Value>,
}

fn default_speed() -> i32 {
    1
}
fn default_step() -> i32 {
    1
}
fn default_false() -> bool {
    false
}
fn default_rate() -> f64 {
    1.0
}
fn default_true() -> bool {
    true
}
fn default_url() -> String {
    "https://weread.qq.com/".to_string()
}
fn default_empty() -> String {
    String::new()
}
fn default_zero() -> i64 {
    0
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            speed: default_speed(),
            step: default_step(),
            scrollable: default_false(),
            tts_rate: default_rate(),
            pinned: default_true(),
            latest_url: default_url(),
            win_rect: default_rect(),
            profile_win_rect: default_rect(),
            about_win_rect: default_rect(),
            help_win_rect: default_rect(),
            sponsor_win_rect: default_rect(),
            timing_win_rect: default_rect(),
            notice_url: default_empty(),
            timing_every_day: default_false(),
            timing_start: default_zero(),
            timing_stop: default_zero(),
            extra: HashMap::new(),
        }
    }
}

impl Preferences {
    /// 配置文件所在目录。
    pub fn config_dir() -> PathBuf {
        let base = dirs::config_dir()
            .or_else(|| dirs::home_dir().map(|h| h.join(".config")))
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("WxReader")
    }

    /// 配置文件完整路径。
    pub fn config_path() -> PathBuf {
        Self::config_dir().join("WxReader.json")
    }

    /// 读取配置；文件缺失或损坏时回退默认值并落盘。
    pub fn load() -> Self {
        let path = Self::config_path();
        match fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str::<Preferences>(&text) {
                Ok(mut pref) => {
                    pref.sync_defaults();
                    pref
                }
                Err(_) => {
                    let pref = Preferences::default();
                    let _ = pref.save();
                    pref
                }
            },
            Err(_) => {
                let pref = Preferences::default();
                let _ = pref.save();
                pref
            }
        }
    }

    /// 补齐缺失的默认字段（旧配置缺少新增键时不报错）。
    fn sync_defaults(&mut self) {
        let default = Preferences::default();
        if self.latest_url.is_empty() {
            self.latest_url = default.latest_url;
        }
        if self.speed <= 0 {
            self.speed = default.speed;
        }
        if self.step <= 0 {
            self.step = default.step;
        }
        if !(0.5..=2.0).contains(&self.tts_rate) {
            self.tts_rate = default.tts_rate;
        }
    }

    /// 写入磁盘。
    pub fn save(&self) -> std::io::Result<()> {
        let dir = Self::config_dir();
        fs::create_dir_all(&dir)?;
        let text = serde_json::to_string_pretty(self)?;
        fs::write(Self::config_path(), text)
    }

    /// 速度限制在 1-100。
    pub fn clamp_speed(speed: i32) -> i32 {
        speed.clamp(1, 100)
    }

    /// 步幅限制在 1-10。
    pub fn clamp_step(step: i32) -> i32 {
        step.clamp(1, 10)
    }

    /// 听读语速限制在 0.5–2.0。
    pub fn clamp_rate(rate: f64) -> f64 {
        rate.clamp(0.5, 2.0)
    }
}
