//! Đọc và ghi file văn bản đúng như `open(path, 'r' | 'w', encoding='utf-8')` của Python (chế độ text).
//!
//! Khác `std::fs::read_to_string` / `std::fs::write` ở hai điểm mà server và file đầu ra phụ thuộc vào:
//!
//! - Đọc: `\r\n` và `\r` lẻ đều thành `\n` ("universal newlines"), nên nội dung gửi lên server luôn dùng `\n`.
//! - Ghi: mỗi `\n` thành `os.linesep` (trên Windows là `\r\n`).
//!
//! Dấu BOM (nếu có) không bị bỏ: `encoding='utf-8'` giữ nó như một ký tự U+FEFF ở đầu.

use std::{fmt, fs, io, path::Path, str::Utf8Error};

/// `os.linesep`.
pub const OS_NEWLINE: &str = if cfg!(windows) { "\r\n" } else { "\n" };

/// Lỗi đọc file với mã hoá UTF-8 nghiêm ngặt.
#[derive(Debug)]
pub enum ReadError {
    Io(io::Error),
    /// Nội dung không phải UTF-8 hợp lệ; chuỗi là thông báo của `UnicodeDecodeError` trong Python.
    Decode(String),
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReadError::Io(e) => write!(f, "{e}"),
            ReadError::Decode(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for ReadError {}

/// Chế độ text của Python khi đọc (`newline=None`): `\r\n` và `\r` đều thành `\n`.
pub fn universal_newlines(text: &str) -> String {
    if !text.contains('\r') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            out.push('\n');
        } else {
            out.push(c);
        }
    }
    out
}

/// `bytes.decode('utf-8', errors='ignore')`: bỏ hẳn các đoạn byte không hợp lệ (không thay bằng U+FFFD).
pub fn decode_ignore(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len());
    for chunk in bytes.utf8_chunks() {
        out.push_str(chunk.valid());
    }
    out
}

/// `open(path, 'r', encoding='utf-8').read()`: byte không hợp lệ là lỗi (`UnicodeDecodeError`).
pub fn read_text_strict(path: &Path) -> Result<String, ReadError> {
    let bytes = fs::read(path).map_err(ReadError::Io)?;
    match String::from_utf8(bytes) {
        Ok(text) => Ok(universal_newlines(&text)),
        Err(e) => Err(ReadError::Decode(utf8_error_message(e.as_bytes(), &e.utf8_error()))),
    }
}

/// `open(path, 'r', encoding='utf-8', errors='ignore').read()`.
pub fn read_text_ignore(path: &Path) -> io::Result<String> {
    Ok(universal_newlines(&decode_ignore(&fs::read(path)?)))
}

/// `open(path, 'w', encoding='utf-8').write(text)` với dấu xuống dòng tuỳ chọn (kiểm thử được trên mọi hệ điều hành).
pub fn write_text_with(path: &Path, text: &str, newline: &str) -> io::Result<()> {
    if newline == "\n" { fs::write(path, text) } else { fs::write(path, text.replace('\n', newline)) }
}

/// `open(path, 'w', encoding='utf-8').write(text)`: mỗi `\n` thành `os.linesep`.
pub fn write_text(path: &Path, text: &str) -> io::Result<()> {
    write_text_with(path, text, OS_NEWLINE)
}

/// Thông báo của `UnicodeDecodeError` trong Python, ví dụ
/// `'utf-8' codec can't decode byte 0xff in position 0: invalid start byte`. Vị trí tính bằng byte.
fn utf8_error_message(bytes: &[u8], err: &Utf8Error) -> String {
    let start = err.valid_up_to();
    let (len, reason) = match err.error_len() {
        None => (bytes.len() - start, "unexpected end of data"),
        Some(n) => {
            let lead = bytes[start];
            if (0x80..=0xC1).contains(&lead) || lead >= 0xF5 {
                (1, "invalid start byte")
            } else {
                (n, "invalid continuation byte")
            }
        }
    };
    if len == 1 {
        format!("'utf-8' codec can't decode byte 0x{:02x} in position {start}: {reason}", bytes[start])
    } else {
        format!("'utf-8' codec can't decode bytes in position {start}-{}: {reason}", start + len - 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode_message(bytes: &[u8]) -> String {
        let e = std::str::from_utf8(bytes).unwrap_err();
        utf8_error_message(bytes, &e)
    }

    #[test]
    fn universal_newlines_match_python_text_mode() {
        assert_eq!(universal_newlines("a\r\nb\rc\nd"), "a\nb\nc\nd");
        assert_eq!(universal_newlines("x\r"), "x\n");
        assert_eq!(universal_newlines("\r\r\n"), "\n\n");
        assert_eq!(universal_newlines("không có"), "không có");
    }

    #[test]
    fn invalid_bytes_are_dropped_like_errors_ignore() {
        // Kỳ vọng sinh bằng `bytes.decode('utf-8', errors='ignore')` của Python.
        assert_eq!(decode_ignore(b"ab\xffcd\xe2\x82"), "abcd");
        assert_eq!(decode_ignore(b"a\xe2\x82xb\xf0\x9f\x98"), "axb");
        assert_eq!(decode_ignore(b"x\xed\xa0\x80y"), "xy");
        assert_eq!(decode_ignore(b"x\xf0\x9f\x98y\xe0\x80z"), "xyz");
        assert_eq!(decode_ignore("ảnh – 照片".as_bytes()), "ảnh – 照片");
    }

    #[test]
    fn decode_errors_use_the_python_wording() {
        // Mỗi chuỗi dưới đây là đúng thông báo của `bytes.decode('utf-8')` trong Python 3.
        assert_eq!(decode_message(b"\xff"), "'utf-8' codec can't decode byte 0xff in position 0: invalid start byte");
        assert_eq!(
            decode_message(b"ab\xe2\x82x"),
            "'utf-8' codec can't decode bytes in position 2-3: invalid continuation byte"
        );
        assert_eq!(
            decode_message(b"abc\xe2\x82"),
            "'utf-8' codec can't decode bytes in position 3-4: unexpected end of data"
        );
        assert_eq!(
            decode_message(b"a\xc3("),
            "'utf-8' codec can't decode byte 0xc3 in position 1: invalid continuation byte"
        );
        assert_eq!(
            decode_message(b"\xc0\x80"),
            "'utf-8' codec can't decode byte 0xc0 in position 0: invalid start byte"
        );
        assert_eq!(
            decode_message(b"x\xed\xa0\x80"),
            "'utf-8' codec can't decode byte 0xed in position 1: invalid continuation byte"
        );
        assert_eq!(
            decode_message(b"abc\xe2"),
            "'utf-8' codec can't decode byte 0xe2 in position 3: unexpected end of data"
        );
        assert_eq!(
            decode_message(b"\xf0\x9f\x98"),
            "'utf-8' codec can't decode bytes in position 0-2: unexpected end of data"
        );
    }

    #[test]
    fn strict_read_translates_newlines_and_keeps_the_bom() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.xmp");
        fs::write(&path, b"\xef\xbb\xbf<x>\r\n  y\r</x>\n").unwrap();
        let text = read_text_strict(&path).unwrap();
        assert_eq!(text.chars().next(), char::from_u32(0xFEFF), "BOM được giữ như một ký tự");
        assert_eq!(&text[3..], "<x>\n  y\n</x>\n");
    }

    #[test]
    fn strict_read_reports_decode_and_io_errors() {
        let dir = tempfile::tempdir().unwrap();
        let bad = dir.path().join("bad.xmp");
        fs::write(&bad, b"ok\xff").unwrap();
        match read_text_strict(&bad) {
            Err(ReadError::Decode(m)) => {
                assert_eq!(m, "'utf-8' codec can't decode byte 0xff in position 2: invalid start byte")
            }
            other => panic!("unexpected {other:?}"),
        }
        assert!(matches!(read_text_strict(&dir.path().join("missing.xmp")), Err(ReadError::Io(_))));
    }

    #[test]
    fn lenient_read_drops_bad_bytes_and_translates_newlines() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.cos");
        fs::write(&path, b"a\r\nb\xffc\r").unwrap();
        assert_eq!(read_text_ignore(&path).unwrap(), "a\nbc\n");
        assert!(read_text_ignore(&dir.path().join("missing.cos")).is_err());
    }

    #[test]
    fn write_translates_newlines_like_python_on_windows() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("out.xmp");
        write_text_with(&path, "a\nb\n", "\r\n").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"a\r\nb\r\n");
        // `\r\n` có sẵn trong chuỗi cũng bị đổi tiếp: Python ghi "\r\r\n".
        write_text_with(&path, "a\r\nb", "\r\n").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"a\r\r\nb");
        write_text_with(&path, "a\nb", "\n").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"a\nb");
        write_text(&path, "tiếng Việt\n").unwrap();
        let expected = format!("tiếng Việt{OS_NEWLINE}");
        assert_eq!(fs::read(&path).unwrap(), expected.as_bytes());
    }
}
