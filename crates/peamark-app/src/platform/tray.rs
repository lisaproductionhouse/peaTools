//! Khay hệ thống Windows (thư viện `tray-icon`).
//!
//! File này CHỈ biên dịch trên Windows (`tray-icon` cần GTK trên Linux). Thiết kế:
//! - Hai bộ xử lý sự kiện của `tray-icon` chỉ đặt được MỘT lần mỗi tiến trình, nên chúng đẩy việc vào một kênh toàn cục
//!   và đánh thức giao diện bằng `request_repaint()`; `App::logic` đọc kênh qua `poll_tray_action()`.
//! - Biểu tượng chỉ tồn tại khi cửa sổ đang ẩn (như `pystray` của bản Python): tạo khi ẩn, thả khi mở lại.
//! - `TrayIcon` phải tạo và thả trên luồng giao diện (luồng chạy vòng lặp sự kiện của cửa sổ).

use std::sync::{
    Mutex, Once, OnceLock,
    mpsc::{self, Receiver, Sender},
};

use eframe::egui;
use tray_icon::{
    Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{Menu, MenuEvent, MenuItem},
};

use super::{TrayAction, TrayLabels, icon};

const ID_OPEN: &str = "peamark.tray.open";
const ID_QUIT: &str = "peamark.tray.quit";
const ICON_SIZE: u32 = 32;

struct Bus {
    tx: Sender<TrayAction>,
    rx: Mutex<Receiver<TrayAction>>,
}

fn bus() -> &'static Bus {
    static BUS: OnceLock<Bus> = OnceLock::new();
    BUS.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        Bus { tx, rx: Mutex::new(rx) }
    })
}

fn install_handlers(ctx: &egui::Context) {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let (tx, ctx_menu) = (bus().tx.clone(), ctx.clone());
        MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
            let action = match event.id.0.as_str() {
                ID_OPEN => Some(TrayAction::Open),
                ID_QUIT => Some(TrayAction::Quit),
                _ => None,
            };
            if let Some(action) = action {
                let _ = tx.send(action);
                ctx_menu.request_repaint();
            }
        }));

        let (tx, ctx_icon) = (bus().tx.clone(), ctx.clone());
        TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
            // Bấm trái (nhả chuột) vào biểu tượng = mở lại cửa sổ, như mục mặc định của pystray.
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                let _ = tx.send(TrayAction::Open);
                ctx_icon.request_repaint();
            }
        }));
    });
}

/// Biểu tượng đang hiện ở khay; thả đi là biểu tượng biến mất.
pub struct Tray {
    _icon: TrayIcon,
}

impl Tray {
    pub fn show(ctx: &egui::Context, labels: &TrayLabels) -> Result<Tray, String> {
        install_handlers(ctx);

        let menu = Menu::new();
        menu.append(&MenuItem::with_id(ID_OPEN, &labels.open, true, None)).map_err(|e| e.to_string())?;
        menu.append(&MenuItem::with_id(ID_QUIT, &labels.quit, true, None)).map_err(|e| e.to_string())?;

        let icon = Icon::from_rgba(icon::rgba(ICON_SIZE), ICON_SIZE, ICON_SIZE).map_err(|e| e.to_string())?;
        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .with_tooltip(&labels.tooltip)
            .with_icon(icon)
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Tray { _icon: tray })
    }
}

/// Lấy việc người dùng vừa chọn ở khay (không chặn).
pub fn poll_tray_action() -> Option<TrayAction> {
    bus().rx.lock().ok()?.try_recv().ok()
}
