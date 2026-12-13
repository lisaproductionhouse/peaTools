//! Bản không phải Windows: cùng giao diện với `win.rs` + `tray.rs` nhưng chỉ để biên dịch và chạy test.

use std::path::PathBuf;

use eframe::egui;
use peamark_core::tools::space::ExplorerTask;

use super::{FileType, TrayAction, TrayLabels, WorkArea};

/// Giữ chỗ cho "đã có bản khác đang chạy" (không bao giờ xảy ra ngoài Windows).
#[derive(Debug)]
pub struct AlreadyRunning;

pub struct InstanceGuard;

pub fn acquire_single_instance() -> Result<InstanceGuard, AlreadyRunning> {
    Ok(InstanceGuard)
}

pub fn show_message_box(title: &str, text: &str) {
    eprintln!("[{title}] {text}");
}

pub fn init_dpi_awareness() {}

/// Ngoài Windows không hỏi được vùng làm việc: cửa sổ dùng kích thước mặc định, hệ thống tự đặt vị trí.
pub fn primary_work_area() -> Option<WorkArea> {
    None
}

pub fn autostart_supported() -> bool {
    false
}

pub fn autostart_enabled() -> bool {
    false
}

pub fn set_autostart(_enable: bool) -> Result<(), String> {
    Err("Khởi động cùng hệ thống chỉ hỗ trợ trên Windows".to_string())
}

/// Ngoài Windows không có khay: `show` luôn lỗi nên app chỉ thu nhỏ cửa sổ (không ẩn mất).
pub struct Tray;

impl Tray {
    pub fn show(_ctx: &egui::Context, _labels: &TrayLabels) -> Result<Tray, String> {
        Err("Khay hệ thống chỉ hỗ trợ trên Windows".to_string())
    }
}

pub fn poll_tray_action() -> Option<TrayAction> {
    None
}

/// Ngoài Windows không có hộp chọn: coi như người dùng huỷ.
pub fn pick_folder(_title: &str, _start: &str) -> Option<PathBuf> {
    None
}

pub fn pick_file(_title: Option<&str>, _file_name: Option<&str>, _types: &[FileType<'_>]) -> Option<PathBuf> {
    None
}

pub fn pick_save(_dir: &str, _file_name: &str, _types: &[FileType<'_>]) -> Option<PathBuf> {
    None
}

pub fn reveal(_tasks: &[ExplorerTask]) -> Result<(), String> {
    Err("Mở Explorer chỉ hỗ trợ trên Windows".to_string())
}
