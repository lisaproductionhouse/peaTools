//! Tích hợp hệ điều hành (không thuộc giao diện): một bản chạy duy nhất, khởi động cùng Windows,
//! hộp thoại cảnh báo trước khi có cửa sổ, và kiểm tra liên kết web trước khi mở.

// Feature `check-windows` kéo mã Windows vào cả trên Linux để kiểm tra kiểu (`cargo check`), không chạy được.
#[cfg(any(windows, feature = "check-windows"))]
mod windows;
#[cfg(any(windows, feature = "check-windows"))]
pub use windows::{
    AlreadyRunning, InstanceGuard, acquire_single_instance, autostart_enabled, set_autostart, show_message_box,
};
#[cfg(any(windows, feature = "check-windows"))]
mod explorer;
#[cfg(any(windows, feature = "check-windows"))]
pub use explorer::reveal_in_explorer;

#[cfg(not(any(windows, feature = "check-windows")))]
mod stub;
#[cfg(not(any(windows, feature = "check-windows")))]
pub use stub::{
    AlreadyRunning, InstanceGuard, acquire_single_instance, autostart_enabled, reveal_in_explorer, set_autostart,
    show_message_box,
};

/// Chỉ mở liên kết web: liên kết do server gửi không được kích hoạt `file:`, `ms-msdt:`… trên máy người dùng.
pub fn is_web_url(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_links_are_opened() {
        assert!(is_web_url("https://peamark.com/x"));
        assert!(is_web_url("  HTTP://example.com "));
        assert!(!is_web_url("file:///C:/Windows/System32/calc.exe"));
        assert!(!is_web_url("ms-msdt:/id PCWDiagnostic"));
        assert!(!is_web_url("javascript:alert(1)"));
        assert!(!is_web_url(""));
    }
}
