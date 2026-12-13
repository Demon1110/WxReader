//! `@resource` 资源解析：把脚本声明的资源地址解析为可注入页面的 data URL 与文本。
//!
//! 支持三类地址：
//! - `data:` 内联 URL：直接解码文本，保留原 data URL；
//! - 本地相对/绝对路径：按脚本所在目录解析，读取文件并包成 data URL；
//! - 远程 `http/https`：第一版不下载，原样保留地址，文本为空。

use std::path::Path;

use base64::Engine;
use serde_json::json;

/// 解析后的脚本资源。
#[derive(Debug, Clone)]
pub struct ResolvedResource {
    /// 资源名称（`@resource` 首段）。
    pub name: String,
    /// 原始资源地址。
    pub url: String,
    /// 资源文本（文本类资源；二进制/远程为空）。
    pub text: String,
    /// 可在页面引用的地址（本地/内联为 data URL，远程为原 URL）。
    pub data_url: String,
}

/// 解析单个资源。`script_dir` 为脚本文件所在目录，用于解析相对路径。
pub fn resolve(script_dir: &Path, name: &str, url: &str) -> ResolvedResource {
    let trimmed = url.trim().to_string();

    if trimmed.starts_with("data:") {
        return resolve_data_url(name, &trimmed);
    }

    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return ResolvedResource {
            name: name.to_string(),
            url: trimmed.clone(),
            text: String::new(),
            data_url: trimmed,
        };
    }

    // 本地路径：相对脚本目录解析。
    let local = if Path::new(&trimmed).is_absolute() {
        Path::new(&trimmed).to_path_buf()
    } else {
        script_dir.join(&trimmed)
    };
    match std::fs::read(&local) {
        Ok(bytes) => {
            let text = String::from_utf8_lossy(&bytes).to_string();
            let mime = mime_guess_by_path(&local);
            let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
            let data_url = format!("data:{mime};base64,{b64}");
            ResolvedResource {
                name: name.to_string(),
                url: trimmed,
                text,
                data_url,
            }
        }
        Err(_) => ResolvedResource {
            name: name.to_string(),
            url: trimmed.clone(),
            text: String::new(),
            data_url: trimmed,
        },
    }
}

/// 解析 data URL：提取文本与可引用地址。
fn resolve_data_url(name: &str, data_url: &str) -> ResolvedResource {
    let comma = data_url.find(',');
    let Some(comma) = comma else {
        return ResolvedResource {
            name: name.to_string(),
            url: data_url.to_string(),
            text: String::new(),
            data_url: data_url.to_string(),
        };
    };
    let meta = &data_url[5..comma];
    let payload = &data_url[comma + 1..];
    let is_base64 = meta.contains("base64");

    let text = if is_base64 {
        decode_b64(payload)
            .map(|bytes| String::from_utf8_lossy(&bytes).to_string())
            .unwrap_or_default()
    } else {
        url_decode(payload)
    };

    ResolvedResource {
        name: name.to_string(),
        url: data_url.to_string(),
        text,
        data_url: data_url.to_string(),
    }
}

/// 按路径后缀猜测简易 MIME 类型。
fn mime_guess_by_path(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()) {
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("svg") => "image/svg+xml",
        Some("css") => "text/css",
        Some("js") => "text/javascript",
        Some("txt") => "text/plain",
        _ => "application/octet-stream",
    }
}

/// 容错 base64 解码（URL-safe 字符归一、补填充）。
fn decode_b64(input: &str) -> Option<Vec<u8>> {
    let normalized = input.replace('-', "+").replace('_', "/");
    let mut padded = normalized.trim().to_string();
    let pad = padded.len() % 4;
    if pad != 0 {
        padded.push_str(&"=".repeat(4 - pad));
    }
    base64::engine::general_purpose::STANDARD.decode(&padded).ok()
}

/// URL 百分号解码。
fn url_decode(input: &str) -> String {
    let mut out = String::new();
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(v) = u8::from_str_radix(&input[i + 1..i + 3], 16) {
                out.push(v as char);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i] as char);
        i += 1;
    }
    out
}

/// 序列化为垫片可用的 JSON 对象。
pub fn to_json(resource: &ResolvedResource) -> serde_json::Value {
    json!({
        "name": resource.name,
        "url": resource.url,
        "text": resource.text,
        "dataUrl": resource.data_url,
    })
}

/// 基于已下载的远程资源构造解析结果：字节包成 data URL，文本类型取解码文本。
pub fn from_remote(name: &str, url: &str, blob: &crate::web::userscript::remote::RemoteBlob) -> ResolvedResource {
    let b64 = base64::engine::general_purpose::STANDARD.encode(&blob.bytes);
    let data_url = format!("data:{};base64,{}", blob.mime, b64);
    let text = if crate::web::userscript::remote::is_text(blob) {
        String::from_utf8_lossy(&blob.bytes).to_string()
    } else {
        String::new()
    };
    ResolvedResource {
        name: name.to_string(),
        url: url.to_string(),
        text,
        data_url,
    }
}

