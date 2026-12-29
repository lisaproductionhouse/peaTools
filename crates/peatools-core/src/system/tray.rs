//! Biểu tượng khay hệ thống (thư viện `tray-icon`) và ẩn / hiện cửa sổ theo handle Win32.

use std::sync::{Arc, Once};

use tray_icon::{
    Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{Menu, MenuEvent, MenuItem},
};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{IsIconic, SW_HIDE, SW_RESTORE, SW_SHOW, SetForegroundWindow, ShowWindow},
};

use super::{TrayAction, TrayLabels};

const OPEN_ID: &str = "peatools-open";
const QUIT_ID: &str = "peatools-quit";

/// Đăng ký nơi nhận sự kiện của biểu tượng khay (bấm trái = mở). Chỉ lần gọi đầu tiên có hiệu lực.
pub fn on_tray_action(handler: impl Fn(TrayAction) + Send + Sync + 'static) {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let handler = Arc::new(handler);
        let clicks = handler.clone();
        TrayIconEvent::set_event_handler(Some(move |event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                clicks(TrayAction::Open);
            }
        }));
        MenuEvent::set_event_handler(Some(move |event: MenuEvent| match event.id().as_ref() {
            OPEN_ID => handler(TrayAction::Open),
            QUIT_ID => handler(TrayAction::Quit),
            _ => {}
        }));
    });
}

/// Biểu tượng đang ở khay; thả giá trị này thì biểu tượng biến mất.
pub struct Tray {
    _icon: TrayIcon,
}

impl Tray {
    /// `rgba`: ảnh vuông `size`×`size`, 4 byte mỗi điểm.
    pub fn show(labels: &TrayLabels, rgba: &[u8], size: u32) -> Result<Tray, String> {
        let menu = Menu::new();
        for (id, text) in [(OPEN_ID, labels.open), (QUIT_ID, labels.quit)] {
            menu.append(&MenuItem::with_id(id, text, true, None)).map_err(|e| e.to_string())?;
        }
        let icon = Icon::from_rgba(rgba.to_vec(), size, size).map_err(|e| e.to_string())?;
        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .with_tooltip(labels.tooltip)
            .with_icon(icon)
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Tray { _icon: tray })
    }
}

/// Ẩn cửa sổ (biến mất khỏi thanh tác vụ).
pub fn hide_window(hwnd: isize) {
    // SAFETY: handle của cửa sổ chính còn sống trong suốt tiến trình; handle sai thì Windows bỏ qua.
    unsafe {
        ShowWindow(hwnd as HWND, SW_HIDE);
    }
}

/// Hiện lại cửa sổ đã ẩn và đưa lên trước.
pub fn show_window(hwnd: isize) {
    let hwnd = hwnd as HWND;
    // SAFETY: như `hide_window`.
    unsafe {
        ShowWindow(hwnd, if IsIconic(hwnd) != 0 { SW_RESTORE } else { SW_SHOW });
        SetForegroundWindow(hwnd);
    }
}
