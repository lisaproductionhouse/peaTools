//! Khay hệ thống chỉ có trên Windows; hệ khác (chỉ khi phát triển) báo lỗi để app thu nhỏ thay thế.

use super::{TrayAction, TrayLabels};

pub fn on_tray_action(_handler: impl Fn(TrayAction) + Send + Sync + 'static) {}

pub struct Tray;

impl Tray {
    pub fn show(_labels: &TrayLabels, _rgba: &[u8], _size: u32) -> Result<Tray, String> {
        Err("Khay hệ thống chỉ hỗ trợ trên Windows.".into())
    }
}

pub fn hide_window(_hwnd: isize) {}

pub fn show_window(_hwnd: isize) {}
