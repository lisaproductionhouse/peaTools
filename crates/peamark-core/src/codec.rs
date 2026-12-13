//! Mã hoá nhẹ (XOR theo từng ký tự + Base64) cho `peamark_config.json`.
//!
//! Giữ ĐÚNG thuật toán của `_encode_data` / `_decode_data` bên Python để file cấu hình của hai bản đọc lẫn nhau.
//! Lưu ý: Python XOR trên *code point* (không phải byte), rồi mới mã hoá UTF-8 và Base64.
//! Đây chỉ là che giấu (muối nằm cố định trong mã nguồn), không phải mã hoá an toàn.

use base64::{Engine as _, engine::general_purpose::STANDARD};

use crate::consts::SECRET_SALT;

fn xor_chars(text: &str) -> Option<String> {
    let salt: Vec<u32> = SECRET_SALT.chars().map(|c| c as u32).collect();
    let mut out = String::with_capacity(text.len());
    for (i, c) in text.chars().enumerate() {
        let x = (c as u32) ^ salt[i % salt.len()];
        // Python cho phép chr() ra surrogate rồi mới lỗi ở bước encode UTF-8; ở đây coi là lỗi luôn.
        out.push(char::from_u32(x)?);
    }
    Some(out)
}

/// `_encode_data`: chuỗi rỗng -> chuỗi rỗng. `None` khi ký tự sau XOR không hợp lệ (Python báo lỗi ở trường hợp này).
pub fn encode_data(text: &str) -> Option<String> {
    if text.is_empty() {
        return Some(String::new());
    }
    let encoded = xor_chars(text)?;
    Some(STANDARD.encode(encoded.as_bytes()))
}

/// `_decode_data`: mọi lỗi (Base64, UTF-8, ký tự không hợp lệ) đều trả về chuỗi rỗng, giống Python.
pub fn decode_data(b64_text: &str) -> String {
    if b64_text.is_empty() {
        return String::new();
    }
    let Ok(bytes) = STANDARD.decode(b64_text.as_bytes()) else {
        return String::new();
    };
    let Ok(decoded) = String::from_utf8(bytes) else {
        return String::new();
    };
    xor_chars(&decoded).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Vector sinh trực tiếp bằng `_encode_data` của Python.
    const VECTORS: &[(&str, &str)] = &[
        ("user@example.com", "ORoWExMRDQUEHzM2SwAdCA=="),
        (
            "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.abc-_DEF123",
            "KRA5CTEzFg0mBhUaMBk7VDo2e0N7WB5cECIaQjwPGTcJEC9aXAANFUhUZX8lJhooKzkfKVkhCwpWLDYOAxZcABxXLgpePhcxM1VbXA==",
        ),
        ("Nguyễn Văn A", "Ag4GGOG6lhpVMsWqAX8S"),
        ("a", "LQ=="),
        ("日本語テスト", "5pap5p2F6Kut44Kn44Oq44K8"),
        ("emoji😀x", "KQQcCzrwn5m0DQ=="),
        ("tab\there", "OAgRaDsRBwE="),
    ];

    #[test]
    fn encode_matches_python() {
        for (plain, encoded) in VECTORS {
            assert_eq!(encode_data(plain).as_deref(), Some(*encoded), "encode {plain:?}");
        }
    }

    #[test]
    fn decode_matches_python() {
        for (plain, encoded) in VECTORS {
            assert_eq!(decode_data(encoded), *plain, "decode {encoded:?}");
        }
    }

    #[test]
    fn empty_and_garbage() {
        assert_eq!(encode_data("").as_deref(), Some(""));
        assert_eq!(decode_data(""), "");
        assert_eq!(decode_data("!!!not-base64!!!"), "");
    }
}
