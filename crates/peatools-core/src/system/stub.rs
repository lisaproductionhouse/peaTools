//! Hệ điều hành khác Windows (chỉ dùng khi phát triển): không có khoá Registry hay mutex.

/// Có bản khác của PeaTools đang chạy (không bao giờ xảy ra ngoài Windows).
#[derive(Debug)]
pub struct AlreadyRunning;

pub struct InstanceGuard;

pub fn acquire_single_instance() -> Result<InstanceGuard, AlreadyRunning> {
    Ok(InstanceGuard)
}

pub fn show_message_box(title: &str, text: &str) {
    eprintln!("{title}: {text}");
}

pub fn autostart_enabled() -> bool {
    false
}

pub fn set_autostart(_enable: bool) -> Result<(), String> {
    Err("Khởi động cùng Windows chỉ hỗ trợ trên Windows.".into())
}

/// Mở và chọn file trong Explorer chỉ có trên Windows.
pub fn reveal_in_explorer(_folders: &[(std::path::PathBuf, Vec<String>)]) -> Result<(), String> {
    Err("Chọn trong Explorer chỉ hỗ trợ trên Windows.".into())
}
