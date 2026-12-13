//! 远程 `@require` / `@resource` 下载与本地缓存。
//!
//! 缓存位于脚本目录下 `cache/`，按 URL 归一为文件名；命中即复用旧缓存，
//! 网络失败时优先回退已有缓存。整体受 `userscript.allow_remote_require`
//! 开关控制：关闭时不发起任何远程请求。

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use base64::Engine;
use serde::{Deserialize, Serialize};

/// 已下载的远程资源字节与内容类型。
#[derive(Debug, Clone)]
pub struct RemoteBlob {
    /// 原始字节。
    pub bytes: Vec<u8>,
    /// 内容类型（MIME）。
    pub mime: String,
}

/// 缓存元信息（与字节文件成对落盘）。
#[derive(Debug, Serialize, Deserialize)]
struct CacheMeta {
    url: String,
    mime: String,
    len: usize,
    /// 落盘时间（Unix 秒），用于缓存过期判断。
    fetched_at: u64,
}

const CACHE_DIR: &str = "cache";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
/// 缓存有效期：7 天，过期后优先重新下载，失败再回退旧缓存。
const CACHE_TTL_SECS: u64 = 7 * 24 * 3600;

/// 拉取远程资源；开关关闭、下载失败且无旧缓存时返回 `None`。
pub fn fetch(url: &str, allow: bool, scripts_dir: &Path, user_agent: &str) -> Option<RemoteBlob> {
    if !allow {
        return None;
    }
    let cache_dir = scripts_dir.join(CACHE_DIR);
    let blob_path = blob_path(&cache_dir, url);
    let meta_path = meta_path(&blob_path);

    // 旧缓存回退：网络失败时仍可使用此前下载的内容。
    let cached = read_cache(&blob_path, &meta_path);
    let expired = cached.as_ref().map(|(_, expired)| *expired).unwrap_or(true);

    // 未过期直接复用；过期才发起下载，失败仍回退旧缓存。
    if !expired {
        return cached.map(|(blob, _)| blob);
    }

    match download(url, user_agent) {
        Some(blob) => {
            let _ = fs::create_dir_all(&cache_dir);
            let _ = fs::write(&blob_path, &blob.bytes);
            if let Ok(meta) = serde_json::to_string(&CacheMeta {
                url: url.to_string(),
                mime: blob.mime.clone(),
                len: blob.bytes.len(),
                fetched_at: now_secs(),
            }) {
                let _ = fs::write(&meta_path, meta);
            }
            Some(blob)
        }
        None => cached.map(|(blob, _)| blob),
    }
}

/// 阻塞式下载远程字节；超时 10 秒，失败返回 `None`。
fn download(url: &str, user_agent: &str) -> Option<RemoteBlob> {
    let mut builder = reqwest::blocking::Client::builder().timeout(REQUEST_TIMEOUT);
    if !user_agent.is_empty() {
        builder = builder.user_agent(user_agent);
    }
    let client = builder.build().ok()?;
    let resp = client.get(url).send().ok()?;

    let mime = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.split(';').next().unwrap_or("").trim().to_string())
        .filter(|m| !m.is_empty())
        .unwrap_or_else(|| mime_by_extension(url));

    let bytes = resp.bytes().ok()?.to_vec();
    Some(RemoteBlob { bytes, mime })
}

/// 读取缓存字节与元信息；字节缺失返回 `None`。第二项为是否已过期。
fn read_cache(blob_path: &Path, meta_path: &Path) -> Option<(RemoteBlob, bool)> {
    let bytes = fs::read(blob_path).ok()?;
    let meta = fs::read_to_string(meta_path)
        .ok()
        .and_then(|text| serde_json::from_str::<CacheMeta>(&text).ok());
    let expired = match meta.as_ref() {
        Some(m) => now_secs().saturating_sub(m.fetched_at) > CACHE_TTL_SECS,
        None => false,
    };
    let mime = meta
        .map(|m| m.mime)
        .filter(|m| !m.is_empty())
        .unwrap_or_else(|| mime_by_extension(blob_path.to_str().unwrap_or("")));
    Some((RemoteBlob { bytes, mime }, expired))
}

/// 当前 Unix 时间戳（秒）。
fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// 判断内容是否为可解码为文本的类型。
pub fn is_text(blob: &RemoteBlob) -> bool {
    matches!(
        blob.mime.as_str(),
        m if m.starts_with("text/")
            || m.contains("javascript")
            || m.contains("json")
            || m.contains("css")
            || m.contains("xml")
    )
}

/// 按 URL 扩展名兜底猜测 MIME。
fn mime_by_extension(url: &str) -> String {
    let ext = Path::new(url)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "css" => "text/css",
        "js" => "text/javascript",
        "txt" => "text/plain",
        "json" => "application/json",
        _ => "application/octet-stream",
    }
    .to_string()
}

/// URL 归一为安全文件名：base64url 编码（无填充）。
fn cache_name(url: &str) -> String {
    base64::engine::general_purpose::STANDARD
        .encode(url.as_bytes())
        .replace('+', "-")
        .replace('/', "_")
        .replace('=', "")
}

fn blob_path(dir: &Path, url: &str) -> PathBuf {
    dir.join(format!("{}.bin", cache_name(url)))
}

fn meta_path(blob: &Path) -> PathBuf {
    blob.with_extension("meta.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_cache(dir: &Path, fetched_at: u64) -> (PathBuf, PathBuf) {
        let blob = dir.join("x.bin");
        let meta = dir.join("x.meta.json");
        fs::write(&blob, b"abc").unwrap();
        let m = CacheMeta {
            url: "https://x/lib.js".into(),
            mime: "text/javascript".into(),
            len: 3,
            fetched_at,
        };
        fs::write(&meta, serde_json::to_string(&m).unwrap()).unwrap();
        (blob, meta)
    }

    #[test]
    fn stale_cache_is_flagged_expired() {
        let dir = std::env::temp_dir().join(format!("wxreader-cache-old-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let (blob, meta) = write_cache(&dir, 0);
        let (_, expired) = read_cache(&blob, &meta).unwrap();
        assert!(expired);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn fresh_cache_is_not_expired() {
        let dir = std::env::temp_dir().join(format!("wxreader-cache-new-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let (blob, meta) = write_cache(&dir, now_secs());
        let (blob, expired) = read_cache(&blob, &meta).unwrap();
        assert!(!expired);
        assert_eq!(blob.bytes, b"abc");
        let _ = fs::remove_dir_all(&dir);
    }
}
