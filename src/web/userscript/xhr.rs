//! `GM_xmlhttpRequest` 宿主请求执行。
//!
//! 阻塞式发起跨域请求，由应用层放到后台线程调用；结果以 [`GmXhrOutcome`]
//! 回传页面垫片触发对应回调。第一版不使用持久 Cookie Jar，`anonymous`
//! 请求与普通请求在客户端层面均不携带站点 Cookie。

use std::collections::HashMap;
use std::time::Duration;

use reqwest::blocking::Client;
use reqwest::header::{HeaderName, HeaderValue};
use serde_json::Value;

use crate::core::bridge::{GmXhrOutcome, GmXhrResponse};

/// 一次第三方脚本跨域请求参数。
#[derive(Debug, Clone)]
pub struct GmXhrRequest {
    /// 请求 ID，关联回调。
    pub id: String,
    /// HTTP 方法。
    pub method: String,
    /// 请求地址。
    pub url: String,
    /// 自定义请求头。
    pub headers: HashMap<String, String>,
    /// 请求体。
    pub data: Option<String>,
    /// 超时毫秒；0 表示不设超时。
    pub timeout: u64,
    /// 期望响应类型（`json` / 空串等）。
    pub response_type: String,
    /// 是否匿名（不携带站点 Cookie）。
    #[allow(dead_code)]
    pub anonymous: bool,
}

/// 执行请求并返回结果（阻塞，需在后台线程调用）。
pub fn perform(req: &GmXhrRequest) -> GmXhrOutcome {
    let mut client_builder = Client::builder().user_agent("WxReader/0.1");
    if req.timeout > 0 {
        client_builder = client_builder.timeout(Duration::from_millis(req.timeout));
    }
    let client = match client_builder.build() {
        Ok(c) => c,
        Err(e) => return GmXhrOutcome::Err { error: e.to_string() },
    };

    let method = req.method.to_uppercase();
    let mut request = match method.as_str() {
        "POST" => client.post(&req.url),
        "PUT" => client.put(&req.url),
        "DELETE" => client.delete(&req.url),
        "HEAD" => client.head(&req.url),
        _ => client.get(&req.url),
    };

    for (k, v) in &req.headers {
        if let (Ok(name), Ok(value)) = (
            HeaderName::from_bytes(k.as_bytes()),
            HeaderValue::from_str(v),
        ) {
            request = request.header(name, value);
        }
    }
    if let Some(data) = &req.data {
        request = request.body(data.clone());
    }

    match request.send() {
        Ok(resp) => {
            let status = resp.status();
            let final_url = resp.url().as_str().to_string();
            let response_headers = resp
                .headers()
                .iter()
                .map(|(k, v)| format!("{}: {}", k, v.to_str().unwrap_or("")))
                .collect::<Vec<_>>()
                .join("\n");
            let response_text = resp.text().unwrap_or_default();
            let response = if req.response_type == "json" {
                serde_json::from_str(&response_text)
                    .unwrap_or(Value::String(response_text.clone()))
            } else {
                Value::String(response_text.clone())
            };

            GmXhrOutcome::Ok(GmXhrResponse {
                ready_state: 4,
                status: status.as_u16(),
                status_text: status.canonical_reason().unwrap_or("").to_string(),
                final_url,
                response_headers,
                response,
                response_text,
            })
        }
        Err(e) => GmXhrOutcome::Err { error: e.to_string() },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_url_returns_err() {
        let req = GmXhrRequest {
            id: "x1".to_string(),
            method: "GET".to_string(),
            url: "not-a-url".to_string(),
            headers: HashMap::new(),
            data: None,
            timeout: 1000,
            response_type: String::new(),
            anonymous: false,
        };
        match perform(&req) {
            GmXhrOutcome::Err { .. } => {}
            other => panic!("应返回错误，实际 {:?}", other),
        }
    }
}
