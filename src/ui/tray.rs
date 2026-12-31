//! Thu xuống khay khi đóng cửa sổ (tuỳ chọn trong Cài đặt), như bản cũ: biểu tượng chỉ hiện trong lúc cửa sổ
//! đang ẩn; bấm biểu tượng (hoặc menu "Mở") để hiện lại, menu "Thoát" để thoát hẳn.

use std::cell::RefCell;
use std::rc::Rc;

use futures::StreamExt;
use futures::channel::mpsc::UnboundedReceiver;
use gpui_kit::*;
use peatools_core::system::{self, Tray, TrayAction, TrayLabels};
use peatools_core::{consts, diag};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use crate::i18n;
use crate::state::AppState;

/// Ảnh 32×32 RGBA của logo (cùng hình với `assets/PeaTools.ico`).
const ICON: &[u8] = include_bytes!("../../assets/tray-32.rgba");
const ICON_SIZE: u32 = 32;
const _: () = assert!(ICON.len() == (ICON_SIZE * ICON_SIZE * 4) as usize);

/// Chặn nút đóng của cửa sổ chính khi bật "Thu nhỏ xuống Traybar" và xử lý thao tác trên biểu tượng khay.
pub fn install(
    state: Entity<AppState>,
    mut actions: UnboundedReceiver<TrayAction>,
    window: &mut Window,
    cx: &mut App,
) {
    let tray: Rc<RefCell<Option<Tray>>> = Rc::default();

    window.on_window_should_close(cx, {
        let tray = tray.clone();
        move |window, cx| {
            let (minimize, lang) = {
                let state = state.read(cx);
                (state.minimize_to_tray(), state.lang())
            };
            if !minimize {
                return true;
            }
            let t = i18n::strings(lang);
            let tooltip = format!("{} {}", i18n::APP_NAME, consts::APP_VERSION);
            let labels = TrayLabels {
                open: t.tray_open,
                quit: t.tray_quit,
                tooltip: &tooltip,
            };
            match Tray::show(&labels, ICON, ICON_SIZE) {
                Ok(icon) => {
                    *tray.borrow_mut() = Some(icon);
                    if let Some(hwnd) = hwnd(window) {
                        system::hide_window(hwnd);
                    }
                }
                Err(e) => {
                    // Không tạo được biểu tượng thì thu xuống thanh tác vụ, không để app mất hút.
                    diag::log(format!("Không tạo được biểu tượng khay: {e}"));
                    window.minimize_window();
                }
            }
            false
        }
    });

    window
        .spawn(cx, async move |cx| {
            while let Some(action) = actions.next().await {
                // Gỡ biểu tượng trước khi mở lại / thoát để không còn biểu tượng "ma" ở khay.
                tray.borrow_mut().take();
                let result = cx.update(|window, cx| match action {
                    TrayAction::Open => {
                        if let Some(hwnd) = hwnd(window) {
                            system::show_window(hwnd);
                        }
                        window.activate_window();
                    }
                    TrayAction::Quit => cx.quit(),
                });
                if result.is_err() {
                    break;
                }
            }
        })
        .detach();
}

fn hwnd(window: &Window) -> Option<isize> {
    // `Window::window_handle` của GPUI trùng tên nên gọi thẳng qua trait.
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(handle.hwnd.get()),
        _ => None,
    }
}
