//! 读完通知：GET 请求与提示音。

/// 判断字符串是否为合法 http/https 地址。
pub fn is_valid_url(url: &str) -> bool {
    let u = url.trim();
    u.starts_with("http://") || u.starts_with("https://")
}

/// 发送一次 GET 请求，返回是否成功（网络可达且响应完成）。
///
/// 在独立线程中调用，避免阻塞 UI 事件循环。`user_agent` 为空时不主动设置。
pub fn http_get(url: &str, user_agent: &str) -> bool {
    if !is_valid_url(url) {
        return false;
    }
    let mut client_builder = reqwest::blocking::Client::builder();
    if !user_agent.is_empty() {
        client_builder = client_builder.user_agent(user_agent);
    }
    let client = match client_builder.build() {
        Ok(c) => c,
        Err(_) => return false,
    };
    match client.get(url.trim()).send() {
        Ok(resp) => resp.status().is_success() || resp.status().is_redirection(),
        Err(_) => false,
    }
}

/// 播放系统提示音（对齐原项目 `playBeep`）。
pub fn beep() {
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::System::Diagnostics::Debug::MessageBeep;
        use windows::Win32::UI::WindowsAndMessaging::MB_OK;
        let _ = unsafe { MessageBeep(MB_OK) };
    }
    #[cfg(not(target_os = "windows"))]
    {
        // 非 Windows 平台预留：可接入各平台系统提示音。
        let _ = ();
    }
}
