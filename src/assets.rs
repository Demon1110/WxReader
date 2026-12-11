//! 本地资源定位与读取（图标、HTML、二维码图片、注入脚本）。

use base64::Engine;
use std::path::PathBuf;

/// 资源根目录。
///
/// 解析顺序：
/// 1. 编译期 `CARGO_MANIFEST_DIR`（开发环境）；
/// 2. 可执行文件同级 `resources` 目录（打包后）；
/// 3. 当前工作目录下的 `resources`。
pub fn resource_root() -> PathBuf {
    if let Ok(dir) = std::env::var("CARGO_MANIFEST_DIR") {
        let p = PathBuf::from(dir).join("resources");
        if p.exists() {
            return p;
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let p = dir.join("resources");
            if p.exists() {
                return p;
            }
        }
    }
    PathBuf::from("resources")
}

/// 按相对路径读取文本资源。
pub fn read_text(rel: &str) -> String {
    let path = resource_root().join(rel);
    std::fs::read_to_string(path).unwrap_or_default()
}

/// 按相对路径读取二进制资源。
pub fn read_bytes(rel: &str) -> Vec<u8> {
    let path = resource_root().join(rel);
    std::fs::read(path).unwrap_or_default()
}

/// 读取图标 SVG 原文。
pub fn svg(name: &str) -> String {
    read_text(&format!("icon/{name}.svg"))
}

/// 生成 `data:` Base64 地址，用于在外壳页面内嵌图片。
pub fn data_url(rel: &str, mime: &str) -> String {
    let bytes = read_bytes(rel);
    let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
    format!("data:{mime};base64,{encoded}")
}

/// 读取页面注入脚本（原 `resources/js/inject.js`）。
pub fn inject_script() -> String {
    read_text("js/inject.js")
}

/// 解码应用图标 `app.ico` 为 32bpp RGBA 及其宽高。
///
/// 用于窗口标题栏图标与系统托盘图标；解码失败时返回 `None`，由调用方回退。
pub fn app_icon_rgba() -> Option<(Vec<u8>, u32, u32)> {
    let bytes = read_bytes("icon/app.ico");
    if bytes.is_empty() {
        return None;
    }
    let img = image::load_from_memory(&bytes).ok()?.into_rgba8();
    let (w, h) = img.dimensions();
    Some((img.into_raw(), w, h))
}
