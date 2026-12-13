//! 本地资源定位与读取（图标、HTML、二维码图片、注入脚本）。
//!
//! 资源在编译期通过 [`include_dir`] 打包进可执行文件，运行时不再依赖外部
//! `resources` 目录；发布产物仅需单个 exe。

use base64::Engine;
use include_dir::{include_dir, Dir};

/// 编译期嵌入的 `resources` 目录。
static RESOURCES: Dir = include_dir!("$CARGO_MANIFEST_DIR/resources");

/// 按相对路径读取二进制资源；缺失时返回空字节。
pub fn read_bytes(rel: &str) -> Vec<u8> {
    RESOURCES
        .get_file(rel)
        .map(|f| f.contents().to_vec())
        .unwrap_or_default()
}

/// 按相对路径读取文本资源；缺失或非 UTF-8 时返回空字符串。
pub fn read_text(rel: &str) -> String {
    RESOURCES
        .get_file(rel)
        .and_then(|f| f.contents_utf8())
        .unwrap_or_default()
        .to_string()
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
