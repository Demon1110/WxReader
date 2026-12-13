//! `GM_download` 宿主下载执行。
//!
//! 阻塞式下载远程资源，由应用层放到后台线程调用；结果以
//! [`GmDownloadOutcome`] 回传页面垫片触发对应回调。下载文件落到
//! 配置目录 `downloads/`，`saveAs` 时弹出目录选择器。

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;
#[cfg(test)]
use std::fs;

use reqwest::blocking::Client;
use reqwest::header::{HeaderName, HeaderValue};

use crate::core::bridge::{GmDownloadOutcome, GmDownloadResponse};

/// 一次第三方脚本下载请求参数。
#[derive(Debug, Clone)]
pub struct GmDownloadRequest {
    /// 请求 ID，关联回调。
    pub id: String,
    /// 资源地址。
    pub url: String,
    /// 建议文件名；留空按 URL 末段推断。
    pub name: String,
    /// 自定义请求头。
    pub headers: HashMap<String, String>,
    /// 是否弹出目录选择器让用户选择保存位置。
    pub save_as: bool,
    /// User-Agent；为空则不主动设置。
    pub user_agent: String,
}

/// 执行下载并返回结果（阻塞，需在后台线程调用）。
pub fn download(req: &GmDownloadRequest) -> GmDownloadOutcome {
    let mut builder = Client::builder().timeout(Duration::from_secs(30));
    if !req.user_agent.is_empty() {
        builder = builder.user_agent(&req.user_agent);
    }
    let client = match builder.build() {
        Ok(c) => c,
        Err(e) => return GmDownloadOutcome::Err { error: e.to_string() },
    };

    let mut request = client.get(&req.url);
    for (k, v) in &req.headers {
        if let (Ok(name), Ok(value)) = (
            HeaderName::from_bytes(k.as_bytes()),
            HeaderValue::from_str(v),
        ) {
            request = request.header(name, value);
        }
    }

    let resp = match request.send() {
        Ok(r) => r,
        Err(e) => return GmDownloadOutcome::Err { error: e.to_string() },
    };

    let status = resp.status().as_u16();
    let final_url = resp.url().as_str().to_string();
    let bytes = match resp.bytes() {
        Ok(b) => b,
        Err(e) => return GmDownloadOutcome::Err { error: e.to_string() },
    };

    let dir = match target_dir(req.save_as) {
        Some(d) => d,
        None => return GmDownloadOutcome::Err { error: "未选择保存目录".to_string() },
    };
    let _ = std::fs::create_dir_all(&dir);

    let file_name = sanitize_file_name(&req.name, &final_url);
    let path = unique_path(&dir, &file_name);

    match std::fs::write(&path, &bytes) {
        Ok(_) => GmDownloadOutcome::Ok(GmDownloadResponse {
            status,
            final_url,
            filename: path.to_string_lossy().to_string(),
            size: bytes.len(),
            error: None,
        }),
        Err(e) => GmDownloadOutcome::Err { error: e.to_string() },
    }
}

/// 选择保存目录：`saveAs` 弹原生目录选择器，否则用配置目录 `downloads/`。
fn target_dir(save_as: bool) -> Option<PathBuf> {
    if save_as {
        rfd::FileDialog::new()
            .set_title("选择保存目录")
            .pick_folder()
    } else {
        Some(crate::core::settings::AppConfig::config_dir().join("downloads"))
    }
}

/// 清洗文件名：非法字符替换为下划线；空名按 URL 末段推断。
fn sanitize_file_name(name: &str, url: &str) -> String {
    let cleaned = name
        .trim()
        .chars()
        .map(|c| if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') { '_' } else { c })
        .collect::<String>();
    if !cleaned.is_empty() {
        return cleaned;
    }
    let tail = url
        .rsplit('/')
        .next()
        .unwrap_or("download")
        .split('?')
        .next()
        .unwrap_or("download");
    if tail.is_empty() {
        "download".to_string()
    } else {
        tail.to_string()
    }
}

/// 文件名冲突时追加序号：`file.ext` → `file (1).ext`。
fn unique_path(dir: &std::path::Path, file_name: &str) -> PathBuf {
    let mut candidate = dir.join(file_name);
    if !candidate.exists() {
        return candidate;
    }
    let (stem, ext) = match file_name.rsplit_once('.') {
        Some((stem, ext)) => (stem, format!(".{ext}")),
        None => (file_name, String::new()),
    };
    for n in 1..=999 {
        let name = format!("{stem} ({n}){ext}");
        candidate = dir.join(name);
        if !candidate.exists() {
            return candidate;
        }
    }
    candidate
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_replaces_illegal_chars() {
        assert_eq!(
            sanitize_file_name("a/b\\c:d?e", "https://x/y"),
            "a_b_c_d_e"
        );
    }

    #[test]
    fn sanitize_falls_back_to_url_tail() {
        assert_eq!(
            sanitize_file_name("", "https://x/report.pdf?a=1"),
            "report.pdf"
        );
        assert_eq!(sanitize_file_name("  ", "https://x/"), "download");
    }

    #[test]
    fn unique_path_appends_sequence() {
        let dir = std::env::temp_dir().join(format!("wxreader-dl-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let first = unique_path(&dir, "file.txt");
        let _ = fs::write(&first, "x");
        let second = unique_path(&dir, "file.txt");
        assert_ne!(first, second);
        assert!(second.ends_with("file (1).txt"));
        let _ = fs::remove_dir_all(&dir);
    }
}
