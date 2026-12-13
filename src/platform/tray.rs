//! 系统托盘：图标、右键菜单与点击激活主窗口。
//!
//! 托盘事件通过 [`EventLoopProxy`](tao::event_loop::EventLoopProxy) 转发回主线程，
//! 避免在托盘回调里直接触碰窗口与 WebView。

use std::sync::Arc;

use tao::event_loop::EventLoopProxy;
use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::app::AppEvent;
use crate::core::i18n::text;
use crate::web::assets;

/// 菜单动作标识：打开帮助。
pub const MENU_HELP: &str = "tray-help";
/// 菜单动作标识：退出。
pub const MENU_QUIT: &str = "tray-quit";

/// 构造托盘图标并注册事件转发。
///
/// 返回的 [`TrayIcon`] 必须由应用持有；最后一个实例被 drop 后托盘图标随之移除。
pub fn build(proxy: EventLoopProxy<AppEvent>) -> Option<TrayIcon> {
    // 托盘左键点击：激活并聚焦主窗口。
    let click_proxy = proxy.clone();
    TrayIconEvent::set_event_handler(Some(move |_event| {
        let _ = click_proxy.send_event(AppEvent::TrayActivate);
    }));

    // 右键菜单：菜单项点击事件转发到主线程。
    let menu_proxy = proxy.clone();
    MenuEvent::set_event_handler(Some(Arc::new(move |event| {
        let _ = menu_proxy.send_event(AppEvent::TrayMenuAction(event.id.0.clone()));
    })));

    let t = text();
    let menu = Menu::new();
    let help_item = MenuItem::with_id(MENU_HELP, t.toolbar_help, true, None);
    let quit_item = MenuItem::with_id(MENU_QUIT, t.toolbar_quit, true, None);
    let _ = menu.append(&help_item);
    let _ = menu.append(&quit_item);

    let icon = assets::app_icon_rgba()
        .and_then(|(rgba, w, h)| tray_icon::Icon::from_rgba(rgba, w, h).ok());

    let mut builder = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip(t.app_name)
        // 左键激活窗口，右键弹出菜单。
        .with_menu_on_left_click(false);
    if let Some(icon) = icon {
        builder = builder.with_icon(icon);
    }

    builder.build().ok()
}
