//! Nhật ký chẩn đoán.
//!
//! Bản Python in lỗi bằng `print` (chỉ thấy khi chạy có console). Bản phát hành Rust trên Windows không có console, nên
//! mỗi dòng còn được nối vào file `peatools.log` cạnh file cấu hình: khi có sự cố (không tạo được khay, ghi Registry lỗi,
//! ghi log sử dụng lỗi, panic…) chỉ cần gửi file này là biết chuyện gì đã xảy ra. File chỉ chứa nội dung thông báo lỗi
//! (không có mật khẩu hay token) và tự quay vòng khi vượt chừng 256 KiB.

use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::OnceLock,
};

/// File nhật ký lớn hơn mức này (byte) thì lúc khởi động được đổi tên thành `peatools.log.old` và bắt đầu file mới.
const MAX_LOG_BYTES: u64 = 256 * 1024;

static LOG_PATH: OnceLock<PathBuf> = OnceLock::new();

/// Chọn file nhật ký (gọi một lần lúc khởi động; các lần gọi sau bị bỏ qua).
pub fn init(path: PathBuf) {
    rotate_if_large(&path, MAX_LOG_BYTES);
    let _ = LOG_PATH.set(path);
}

/// File nhật ký đang dùng (để báo cho người dùng biết chỗ tìm), `None` nếu chưa gọi `init`.
pub fn path() -> Option<&'static Path> {
    LOG_PATH.get().map(PathBuf::as_path)
}

/// Ghi một dòng nhật ký: ra stderr (bản debug có console) và vào file nếu đã `init`. Không bao giờ panic hay báo lỗi
/// (không ghi được file thì thôi: nhật ký không được làm hỏng việc đang làm).
pub fn log(message: impl AsRef<str>) {
    let message = message.as_ref();
    eprintln!("{message}");
    if let Some(path) = LOG_PATH.get() {
        let stamp = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        let _ = append(path, &format_entry(&stamp, message));
    }
}

/// Một bản ghi: dòng đầu có dấu thời gian, các dòng sau của thông báo nhiều dòng được thụt vào cho dễ đọc.
fn format_entry(stamp: &str, message: &str) -> String {
    let mut lines = message.trim_end().lines();
    let mut out = format!("{stamp} | {}\n", lines.next().unwrap_or(""));
    for line in lines {
        out.push_str("    ");
        out.push_str(line);
        out.push('\n');
    }
    out
}

fn append(path: &Path, entry: &str) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    OpenOptions::new().create(true).append(true).open(path)?.write_all(entry.as_bytes())
}

/// File vượt `max_bytes` thì đổi tên thành `<tên>.old` (ghi đè bản `.old` cũ), nên nhật ký không bao giờ phình to.
fn rotate_if_large(path: &Path, max_bytes: u64) {
    if fs::metadata(path).is_ok_and(|meta| meta.len() > max_bytes) {
        let mut old = path.as_os_str().to_owned();
        old.push(".old");
        let _ = fs::rename(path, PathBuf::from(old));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_are_timestamped_and_indented() {
        assert_eq!(format_entry("T", "một dòng"), "T | một dòng\n");
        assert_eq!(format_entry("T", "a\nb\r\nc\n"), "T | a\n    b\n    c\n");
        assert_eq!(format_entry("T", ""), "T | \n");
    }

    #[test]
    fn append_creates_folders_and_keeps_order() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a").join("b").join("peatools.log");
        append(&path, "một\n").unwrap();
        append(&path, "hai\n").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "một\nhai\n");
    }

    #[test]
    fn only_large_logs_are_rotated_and_old_copy_is_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("peatools.log");
        let old = dir.path().join("peatools.log.old");

        rotate_if_large(&path, 10); // chưa có file: không làm gì, không lỗi
        assert!(!path.exists() && !old.exists());

        fs::write(&path, "0123456789").unwrap(); // đúng bằng mức: giữ nguyên
        rotate_if_large(&path, 10);
        assert!(path.exists() && !old.exists());

        fs::write(&old, "bản cũ hơn").unwrap();
        fs::write(&path, "0123456789A").unwrap(); // vượt mức: quay vòng
        rotate_if_large(&path, 10);
        assert!(!path.exists());
        assert_eq!(fs::read_to_string(&old).unwrap(), "0123456789A");
    }
}
