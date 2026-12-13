//! 系统剪贴板写入（Windows 原生 API；非 Windows 平台预留）。

/// 把文本写入系统剪贴板；成功返回 `true`。
#[cfg(target_os = "windows")]
pub fn set_text(text: &str) -> bool {
    use windows::Win32::Foundation::{GlobalFree, HANDLE};
    use windows::Win32::System::DataExchange::{CloseClipboard, OpenClipboard, SetClipboardData};
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    use windows::Win32::System::Ole::CF_UNICODETEXT;

    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let byte_size = wide.len() * std::mem::size_of::<u16>();

    unsafe {
        if OpenClipboard(None).is_err() {
            return false;
        }

        let hglobal = match GlobalAlloc(GMEM_MOVEABLE, byte_size) {
            Ok(h) => h,
            Err(_) => {
                let _ = CloseClipboard();
                return false;
            }
        };

        let dst = GlobalLock(hglobal);
        if dst.is_null() {
            let _ = GlobalFree(Some(hglobal));
            let _ = CloseClipboard();
            return false;
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), dst as *mut u16, wide.len());
        let _ = GlobalUnlock(hglobal);

        // 成功后系统接管内存句柄；失败才自行释放。
        let result = SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(hglobal.0)));
        if result.is_err() {
            let _ = GlobalFree(Some(hglobal));
        }

        let _ = CloseClipboard();
        result.is_ok()
    }
}

/// 非 Windows 平台预留：暂不写入系统剪贴板。
#[cfg(not(target_os = "windows"))]
pub fn set_text(_text: &str) -> bool {
    false
}
