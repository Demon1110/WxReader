//! 本地 HTTP 触发 API：经回环地址暴露动作触发端点，外部脚本或工具可通过 HTTP
//! 等价点击工具栏 / 快捷键动作。
//!
//! 服务在后台线程阻塞监听；收到动作请求后，通过注入的回调把 [`ActionKind`]
//! 投递回事件循环，由统一的 `dispatch` 执行，避免 HTTP 线程直接操作 WebView 与窗口。
//!
//! 端点概览见 `docs/api.md`。

use std::io::Cursor;

use serde_json::json;
use tiny_http::{Header, Method, Response, Server};

use crate::core::bridge::ActionKind;
use crate::core::settings::ApiConfig;

/// 启动本地 API 服务。
///
/// - 配置 `enabled = false` 时直接返回，不监听端口；
/// - 监听地址建议保持回环地址，不对外网暴露；
/// - `on_action` 在收到合法动作请求时回调，参数为解析后的动作标识。
pub fn start<F>(cfg: ApiConfig, on_action: F)
where
    F: Fn(ActionKind) + Send + 'static,
{
    if !cfg.enabled {
        return;
    }

    let addr = format!("{}:{}", cfg.host, cfg.port);
    let server = match Server::http(&addr) {
        Ok(server) => server,
        Err(e) => {
            eprintln!("[api] 监听 {addr} 失败：{e}");
            return;
        }
    };

    std::thread::spawn(move || {
        for req in server.incoming_requests() {
            handle(&on_action, req);
        }
    });
}

/// 处理单个 HTTP 请求，按路径与方法路由到对应端点。
fn handle<F: Fn(ActionKind)>(on_action: &F, req: tiny_http::Request) {
    let method = req.method().clone();
    let path = req.url().split('?').next().unwrap_or(req.url());
    let segments: Vec<&str> = path.split('/').collect();

    let resp = match (method, segments.as_slice()) {
        (Method::Get, ["", "api", "health"]) => json_response(
            200,
            json!({ "ok": true, "service": "wxreader" }),
        ),
        (Method::Get, ["", "api", "actions"]) => {
            let actions = ActionKind::ALL
                .iter()
                .map(|a| json!({ "name": a.name(), "description": a.description() }))
                .collect::<Vec<_>>();
            json_response(200, json!({ "service": "wxreader", "actions": actions }))
        }
        (m, ["", "api", "action", name]) if m == Method::Get || m == Method::Post => {
            match ActionKind::from_name(name) {
                Some(action) => {
                    on_action(action);
                    json_response(200, json!({ "ok": true, "action": name }))
                }
                None => json_response(
                    404,
                    json!({ "ok": false, "error": "unknown action", "action": name }),
                ),
            }
        }
        _ => json_response(404, json!({ "ok": false, "error": "not found" })),
    };

    let _ = req.respond(resp);
}

/// 构造 JSON 响应，附带通用 CORS 头便于本地浏览器调试。
fn json_response(status: u16, body: serde_json::Value) -> Response<Cursor<Vec<u8>>> {
    let bytes = serde_json::to_vec(&body).unwrap_or_default();
    Response::from_data(bytes)
        .with_status_code(status)
        .with_header(content_type())
        .with_header(cors_allow_origin())
}

fn content_type() -> Header {
    Header::from_bytes("Content-Type", "application/json; charset=utf-8")
        .expect("构造 Content-Type 头失败")
}

fn cors_allow_origin() -> Header {
    Header::from_bytes("Access-Control-Allow-Origin", "*")
        .expect("构造 CORS 头失败")
}
