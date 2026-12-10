//! Ghi kết quả ra đĩa (xuất .txt...). Đây là phần xuất thật, không phải mock.

use std::fs;
use std::io;
use std::path::Path;

/// Ghi `text` (UTF-8) ra `path`, ghi đè nếu file đã tồn tại.
pub fn write_text(path: &Path, text: &str) -> io::Result<()> {
    fs::write(path, text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_utf8_text_and_overwrites() {
        let path = std::env::temp_dir().join(format!("peatools-export-{}.txt", std::process::id()));
        write_text(&path, "Ảnh_001.ARW\nảnh_002.ARW").unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "Ảnh_001.ARW\nảnh_002.ARW"
        );

        write_text(&path, "x").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "x");
        let _ = fs::remove_file(&path);
    }
}
