//! Phần phụ thuộc hệ điều hành: chạy một bản duy nhất, khởi động cùng Windows, khay hệ thống, hộp chọn thư mục/file
//! và mở Explorer để chọn file.
//!
//! Bản Windows nằm ở `win.rs` và `explorer.rs` (API Win32 qua `windows-sys`), `tray.rs` (thư viện `tray-icon`) và
//! `pick.rs` (thư viện `rfd`). Hệ điều hành khác dùng
//! `stub.rs`, cùng giao diện nhưng gần như không làm gì, để test chạy được trên Linux.
//!
//! `win.rs` và `explorer.rs` còn biên dịch được trên Linux khi bật feature `check-windows` (chỉ để kiểm tra kiểu, xem
//! `Cargo.toml`).

pub mod icon;

#[cfg(any(windows, feature = "check-windows"))]
#[cfg_attr(not(windows), allow(dead_code))]
mod win;

#[cfg(any(windows, feature = "check-windows"))]
#[cfg_attr(not(windows), allow(dead_code))]
mod explorer;

#[cfg(windows)]
mod pick;

#[cfg(windows)]
mod tray;

#[cfg(not(windows))]
mod stub;

#[cfg(windows)]
pub use explorer::reveal;
#[cfg(windows)]
pub use pick::{pick_file, pick_folder, pick_save};
#[cfg(windows)]
pub use tray::{Tray, poll_tray_action};
#[cfg(windows)]
pub use win::{
    AlreadyRunning, acquire_single_instance, autostart_enabled, autostart_supported, init_dpi_awareness,
    primary_work_area, set_autostart, show_message_box,
};

#[cfg(not(windows))]
pub use stub::{
    AlreadyRunning, Tray, acquire_single_instance, autostart_enabled, autostart_supported, init_dpi_awareness,
    pick_file, pick_folder, pick_save, poll_tray_action, primary_work_area, reveal, set_autostart, show_message_box,
};

/// Vùng làm việc của màn hình chính (phần không bị thanh tác vụ che), tính bằng điểm logic của egui, tức là điểm ảnh
/// chia cho hệ số thu phóng của màn hình.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorkArea {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl WorkArea {
    /// Đổi hình chữ nhật theo điểm ảnh (`rcWork`: trái, trên, phải, dưới) sang điểm logic. Hình chữ nhật rỗng/ngược hoặc
    /// hệ số thu phóng không hợp lệ thì trả `None`, để người gọi quay về kích thước mặc định.
    #[cfg_attr(not(windows), allow(dead_code))] // chỉ `win.rs` (Windows) gọi, ngoài ra là test
    pub fn from_pixels(left: i32, top: i32, right: i32, bottom: i32, scale: f32) -> Option<WorkArea> {
        if !(scale.is_finite() && scale > 0.0) || right <= left || bottom <= top {
            return None;
        }
        Some(WorkArea {
            x: left as f32 / scale,
            y: top as f32 / scale,
            width: (right - left) as f32 / scale,
            height: (bottom - top) as f32 / scale,
        })
    }
}

/// Một dòng của ô "loại file" trong hộp mở/lưu file: (tên hiển thị, các đuôi viết không có dấu chấm; `"*"` là mọi file).
/// Dòng đầu tiên được chọn sẵn, như tham số `filetypes` của `filedialog` bên Tkinter.
pub type FileType<'a> = (&'a str, &'a [&'a str]);

/// Việc người dùng chọn ở biểu tượng khay.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))] // chỉ `tray.rs` (Windows) tạo ra giá trị này
pub enum TrayAction {
    /// Mở lại cửa sổ (bấm trái vào biểu tượng hoặc chọn "Mở PeaTools").
    Open,
    /// Thoát hẳn.
    Quit,
}

/// Chữ trên menu và gợi ý của biểu tượng khay.
#[derive(Clone, Debug)]
#[cfg_attr(not(windows), allow(dead_code))] // bản không phải Windows không có khay nên không đọc các trường này
pub struct TrayLabels {
    pub open: String,
    pub quit: String,
    pub tooltip: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn work_area_converts_pixels_to_logical_points() {
        // Full HD thu phóng 150%: rcWork 1920×1040 điểm ảnh là 1280×693,3 điểm logic.
        let area = WorkArea::from_pixels(0, 0, 1920, 1040, 1.5).unwrap();
        assert_eq!((area.x, area.y), (0.0, 0.0));
        assert!((area.width - 1280.0).abs() < 1e-3 && (area.height - 693.333).abs() < 1e-2);
        // Thanh tác vụ ở trên và bên trái: gốc dịch đi, thu phóng 200%.
        let area = WorkArea::from_pixels(100, 60, 1100, 860, 2.0).unwrap();
        assert_eq!(area, WorkArea { x: 50.0, y: 30.0, width: 500.0, height: 400.0 });
    }

    #[test]
    fn work_area_rejects_nonsense() {
        assert_eq!(WorkArea::from_pixels(0, 0, 0, 100, 1.0), None); // rộng 0
        assert_eq!(WorkArea::from_pixels(0, 0, 100, 0, 1.0), None); // cao 0
        assert_eq!(WorkArea::from_pixels(100, 0, 50, 100, 1.0), None); // ngược
        assert_eq!(WorkArea::from_pixels(0, 0, 100, 100, 0.0), None);
        assert_eq!(WorkArea::from_pixels(0, 0, 100, 100, -1.0), None);
        assert_eq!(WorkArea::from_pixels(0, 0, 100, 100, f32::NAN), None);
        assert_eq!(WorkArea::from_pixels(0, 0, 100, 100, f32::INFINITY), None);
    }
}
