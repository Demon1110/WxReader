//! CDP（Chrome DevTools Protocol）接入：负责打开 WebView2 远程调试端口，
//! 供开发调试与按需接入浏览器输入管线。
//!
//! 自动翻章当前由注入脚本内的 `nextChapter()` 完成（页面自身键盘/按钮逻辑），
//! 下方基于目录定位与真实鼠标点击的 CDP 翻章链路为备用实现，当前未被主流程调用。

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, SystemTime};

use serde::Deserialize;
use serde_json::{json, Value};

use crate::core::settings::CdpConfig;

/// CDP 调试连接配置（由全局 YAML 注入）。
static CDP: OnceLock<CdpConfig> = OnceLock::new();

/// 注入全局 CDP 配置（须在创建 WebView2 之前调用一次）。
pub fn init(cfg: CdpConfig) {
    let _ = CDP.set(cfg);
}

fn cfg() -> &'static CdpConfig {
    CDP.get_or_init(CdpConfig::default)
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Deserialize)]
struct CdpTarget {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    url: String,
    #[serde(default, rename = "webSocketDebuggerUrl")]
    web_socket_debugger_url: String,
}

/// 启动前打开 WebView2 远程调试端口（仅 Windows 生效）。
pub fn enable_debug_port() {
    #[cfg(target_os = "windows")]
    {
        std::env::set_var(
            "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS",
            format!("--remote-debugging-port={}", cfg().port),
        );
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = cfg();
    }
}

fn next_id() -> i64 {
    NEXT_ID.fetch_add(1, Ordering::Relaxed) as i64
}

/// 记录诊断信息到临时日志，便于排查 CDP 接入问题。
fn log_err(msg: &str) {
    let Some(dir) = std::env::var_os("TEMP") else {
        return;
    };
    let path = std::path::Path::new(&dir).join("wxreader_cdp.log");
    let mut file = match std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(path)
    {
        Ok(f) => f,
        Err(_) => return,
    };
    let _ = writeln!(file, "{msg}");
}

/// 读取目录面板是否已展开，以及目录开关按钮的视口坐标。
const CATALOG_STATE_JS: &str = r#"(function(){
  var list = document.querySelector('.readerCatalog_list');
  var lr = list ? list.getBoundingClientRect() : null;
  var open = !!(lr && lr.height > 0);
  var btn = document.querySelector('.readerControls_item.catalog');
  var br = btn ? btn.getBoundingClientRect() : null;
  return { open: open, btnX: br ? Math.round(br.x + br.width / 2) : 0, btnY: br ? Math.round(br.y + br.height / 2) : 0 };
})()"#;

/// 定位阅读页底部「下一章」按钮，返回视口中心；不存在或不可见时返回末章标记。
const FOOTER_BTN_JS: &str = r#"(function(){
  var b = document.querySelector('.readerFooter_button');
  var ending = !!document.querySelector('.readerFooter_ending');
  if (!b) return { found:false, ending: ending };
  var r = b.getBoundingClientRect();
  var cs = getComputedStyle(b);
  var visible = r.width > 0 && r.height > 0 && cs.visibility !== 'hidden' && cs.display !== 'none';
  if (!visible) return { found:false, ending: ending };
  return { found:true, x: Math.round(r.x + r.width / 2), y: Math.round(r.y + r.height / 2) };
})()"#;

/// 定位当前选中条目之后的下一个目录条目（任意 level），滚入视口并返回中心坐标。
const LOCATE_NEXT_JS: &str = r#"(function(){
  var its = Array.prototype.slice.call(document.querySelectorAll('.readerCatalog_list_item'));
  function lv(li) { var m = li.querySelector('[class*=level]'); return m ? (m.className.match(/level_\d/)||[''])[0] : ''; }
  var sel = its.findIndex(function(li) { return /selected/.test(li.className); });
  var nxt = -1;
  for (var i = sel + 1; i < its.length; i++) { if (lv(its[i])) { nxt = i; break; } }
  var t = its[nxt];
  if (!t) return { end: true };
  t.scrollIntoView({ block: 'center' });
  var r = t.getBoundingClientRect();
  return { x: Math.round(r.x + r.width / 2), y: Math.round(r.y + r.height / 2), txt: t.innerText.trim().slice(0, 16) };
})()"#;

/// 翻到下一章；失败或已是最后一章时返回 `false`。
pub fn send_next_chapter_key() -> bool {
    match next_chapter_inner() {
        Ok(ok) => ok,
        Err(e) => {
            log_err(&format!("next_chapter: {e}"));
            false
        }
    }
}

fn next_chapter_inner() -> Result<bool, String> {
    let ws_url = reader_ws_url_inner()?;
    let mut stream = connect_ws(&ws_url).map_err(|e| e.to_string())?;

    // 优先：点击阅读页底部「下一章」按钮（与原型 nextChapter 判断一致），不依赖目录是否展开。
    let footer = eval_value(&mut stream, FOOTER_BTN_JS)?;
    let found = footer.get("found").and_then(|v| v.as_bool()).unwrap_or(false);
    if found {
        let x = footer.get("x").and_then(|v| v.as_f64()).ok_or("missing x")?;
        let y = footer.get("y").and_then(|v| v.as_f64()).ok_or("missing y")?;
        mouse_click(&mut stream, x, y)?;
        log_err(&format!("clicked footer button {x},{y}"));
        return Ok(true);
    }

    // 回退：目录面板定位下一章；目录未展开时先用真实鼠标点击目录开关。
    let state = eval_value(&mut stream, CATALOG_STATE_JS)?;
    let open = state.get("open").and_then(|v| v.as_bool()).unwrap_or(false);
    if !open {
        let bx = state
            .get("btnX")
            .and_then(|v| v.as_f64())
            .ok_or("missing btnX")?;
        let by = state
            .get("btnY")
            .and_then(|v| v.as_f64())
            .ok_or("missing btnY")?;
        mouse_click(&mut stream, bx, by)?;
        std::thread::sleep(Duration::from_millis(cfg().catalog_open_wait_ms));
    }

    let coord = eval_value(&mut stream, LOCATE_NEXT_JS)?;
    log_err(&format!("locate coord: {coord}"));

    let end = coord.get("end").and_then(|v| v.as_bool()).unwrap_or(false);
    if end {
        return Ok(false);
    }
    let x = coord.get("x").and_then(|v| v.as_f64()).ok_or("missing x")?;
    let y = coord.get("y").and_then(|v| v.as_f64()).ok_or("missing y")?;
    if x == 0.0 && y == 0.0 {
        return Err("target chapter rect is zero".to_string());
    }
    mouse_click(&mut stream, x, y)?;
    log_err(&format!("clicked {x},{y}"));
    Ok(true)
}

/// 取阅读内容页的 WebSocket 调试地址。
fn reader_ws_url_inner() -> Result<String, String> {
    let url = format!("http://{}:{}/json/list", cfg().host, cfg().port);
    let client = reqwest::blocking::Client::builder()
        .no_proxy()
        .build()
        .map_err(|e| format!("client: {e}"))?;
    let resp = client.get(&url).send().map_err(|e| format!("send: {e}"))?;
    let text = resp.text().map_err(|e| format!("text: {e}"))?;
    let targets: Vec<CdpTarget> = serde_json::from_str(&text)
        .map_err(|e| format!("parse: {e}; body={}", &text[..text.len().min(300)]))?;
    let total = targets.len();
    targets
        .into_iter()
        .find(|t| t.kind == "page" && t.url.contains("/web/reader/"))
        .map(|t| t.web_socket_debugger_url)
        .ok_or_else(|| format!("no reader page among {total} targets"))
}

/// 连接调试 WebSocket 并完成握手。
fn connect_ws(ws_url: &str) -> std::io::Result<TcpStream> {
    let rest = ws_url.strip_prefix("ws://").unwrap_or(ws_url);
    let mut parts = rest.splitn(2, '/');
    let hostport = parts.next().unwrap_or("");
    let path = "/".to_string() + parts.next().unwrap_or("");
    let fallback = cfg().port;
    let (host, port) = match hostport.rsplit_once(':') {
        Some((h, p)) => (h.to_string(), p.parse::<u16>().unwrap_or(fallback)),
        None => (hostport.to_string(), fallback),
    };

    let addr = (host.as_str(), port)
        .to_socket_addrs()?
        .next()
        .ok_or_else(|| std::io::Error::other("resolve failed"))?;
    let mut stream =
        TcpStream::connect_timeout(&addr, Duration::from_secs(cfg().connect_timeout_secs))?;
    stream.set_read_timeout(Some(Duration::from_secs(cfg().read_timeout_secs)))?;

    let key = handshake_key();
    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: {hostport}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n"
    );
    stream.write_all(req.as_bytes())?;

    let mut buf = [0u8; 1024];
    let n = stream.read(&mut buf)?;
    let head = String::from_utf8_lossy(&buf[..n]);
    if !head.contains("101") {
        return Err(std::io::Error::other("ws handshake rejected"));
    }
    Ok(stream)
}

/// 生成 16 字节随机握手 Key（Base64）。
fn handshake_key() -> String {
    let nanos = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let bytes = nanos.to_le_bytes();
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// 发送一条掩码文本帧。
fn write_text_frame(stream: &mut TcpStream, payload: &[u8]) -> std::io::Result<()> {
    let len = payload.len();
    let mask = [0x12u8, 0x34, 0x56, 0x78];
    let mut header = Vec::with_capacity(16);
    header.push(0x81); // FIN + 文本帧
    match len {
        0..=125 => header.push(0x80 | len as u8),
        126..=65535 => {
            header.push(0x80 | 126);
            header.extend_from_slice(&(len as u16).to_be_bytes());
        }
        _ => {
            header.push(0x80 | 127);
            header.extend_from_slice(&(len as u64).to_be_bytes());
        }
    }
    header.extend_from_slice(&mask);
    let masked: Vec<u8> = payload
        .iter()
        .enumerate()
        .map(|(i, b)| b ^ mask[i % 4])
        .collect();
    stream.write_all(&header)?;
    stream.write_all(&masked)?;
    Ok(())
}

/// 读取一条完整服务端帧并解封装（CDP 服务端不使用掩码）。
fn read_frame(stream: &mut TcpStream) -> Result<Vec<u8>, String> {
    let mut head = [0u8; 2];
    stream
        .read_exact(&mut head)
        .map_err(|e| format!("frame head: {e}"))?;
    let masked = (head[1] & 0x80) != 0;
    let len0 = head[1] & 0x7f;
    let len = match len0 {
        126 => {
            let mut e = [0u8; 2];
            stream
                .read_exact(&mut e)
                .map_err(|e| format!("len16: {e}"))?;
            u16::from_be_bytes(e) as u64
        }
        127 => {
            let mut e = [0u8; 8];
            stream
                .read_exact(&mut e)
                .map_err(|e| format!("len64: {e}"))?;
            u64::from_be_bytes(e)
        }
        n => n as u64,
    };
    let mut mask: Option<[u8; 4]> = None;
    if masked {
        let mut m = [0u8; 4];
        stream
            .read_exact(&mut m)
            .map_err(|e| format!("mask: {e}"))?;
        mask = Some(m);
    }
    let mut payload = vec![0u8; len as usize];
    stream
        .read_exact(&mut payload)
        .map_err(|e| format!("payload: {e}"))?;
    if let Some(m) = mask {
        for (i, b) in payload.iter_mut().enumerate() {
            *b ^= m[i % 4];
        }
    }
    Ok(payload)
}

/// 按消息 id 读取一条 CDP 响应，忽略夹在中间的事件消息。
fn read_message(stream: &mut TcpStream, want_id: i64) -> Result<Value, String> {
    loop {
        let payload = read_frame(stream)?;
        let msg: Value = serde_json::from_slice(&payload).map_err(|e| format!("msg parse: {e}"))?;
        if msg.get("id").and_then(|v| v.as_i64()) == Some(want_id) {
            return Ok(msg);
        }
    }
}

fn send_command(stream: &mut TcpStream, method: &str, params: Value) -> Result<Value, String> {
    let id = next_id();
    let req = json!({ "id": id, "method": method, "params": params });
    let body = serde_json::to_string(&req).map_err(|e| e.to_string())?;
    write_text_frame(stream, body.as_bytes()).map_err(|e| e.to_string())?;
    read_message(stream, id)
}

/// 在页面执行脚本，返回 `returnByValue` 后的结构化值。
fn eval_value(stream: &mut TcpStream, js: &str) -> Result<Value, String> {
    let msg = send_command(
        stream,
        "Runtime.evaluate",
        json!({ "expression": js, "returnByValue": true }),
    )?;
    msg.pointer("/result/result/value")
        .cloned()
        .ok_or_else(|| "evaluate no value".to_string())
}

/// 真实鼠标点击视口坐标（按下 + 抬起）。
fn mouse_click(stream: &mut TcpStream, x: f64, y: f64) -> Result<(), String> {
    mouse(stream, "mouseMoved", x, y, 0, 0)?;
    mouse(stream, "mousePressed", x, y, 1, 1)?;
    std::thread::sleep(Duration::from_millis(cfg().click_interval_ms));
    mouse(stream, "mouseReleased", x, y, 0, 1)?;
    Ok(())
}

fn mouse(
    stream: &mut TcpStream,
    type_: &str,
    x: f64,
    y: f64,
    click_count: u8,
    buttons: u8,
) -> Result<(), String> {
    send_command(
        stream,
        "Input.dispatchMouseEvent",
        json!({
            "type": type_,
            "x": x,
            "y": y,
            "button": "left",
            "clickCount": click_count,
            "buttons": buttons,
        }),
    )?;
    Ok(())
}
