//! Các hành vi "giống Python" mà luồng server đang dựa vào.
//!
//! Server PHP đã quen nhận dữ liệu do `urllib.parse.urlencode` / `json.dumps` sinh ra, và đọc phản hồi JSON bằng
//! `int()`, `float()`, `if x:` của Python. Gom lại một chỗ để bản Rust cho kết quả y hệt thay vì mỗi nơi tự đoán.

use std::io;

use serde::Serialize;
use serde_json::{Value, ser::Formatter};

// ---------------------------------------------------------------------------
// urllib.parse.urlencode
// ---------------------------------------------------------------------------

const HEX_UPPER: &[u8; 16] = b"0123456789ABCDEF";

/// `urllib.parse.quote_plus`: chỉ giữ `A-Za-z0-9_.-~`, khoảng trắng thành `+`, còn lại `%XX` (UTF-8, chữ hoa).
pub fn quote_plus(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + s.len() / 4);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'_' | b'.' | b'-' | b'~' => out.push(b as char),
            b' ' => out.push('+'),
            _ => {
                out.push('%');
                out.push(HEX_UPPER[(b >> 4) as usize] as char);
                out.push(HEX_UPPER[(b & 0x0F) as usize] as char);
            }
        }
    }
    out
}

/// Số byte của `form_urlencode(pairs)` mà không phải dựng chuỗi (để biết trước cỡ thân request trước khi gửi).
pub fn form_urlencode_len(pairs: &[(&str, &str)]) -> usize {
    let quoted_len = |s: &str| {
        s.bytes()
            .map(|b| match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'_' | b'.' | b'-' | b'~' | b' ' => 1,
                _ => 3,
            })
            .sum::<usize>()
    };
    let fields: usize = pairs.iter().map(|(k, v)| quoted_len(k) + 1 + quoted_len(v)).sum();
    fields + pairs.len().saturating_sub(1)
}

/// `urllib.parse.urlencode(payload)` cho danh sách cặp (khoá, giá trị) kiểu chuỗi.
pub fn form_urlencode(pairs: &[(&str, &str)]) -> String {
    let mut out = String::new();
    for (i, (k, v)) in pairs.iter().enumerate() {
        if i > 0 {
            out.push('&');
        }
        out.push_str(&quote_plus(k));
        out.push('=');
        out.push_str(&quote_plus(v));
    }
    out
}

// ---------------------------------------------------------------------------
// json.dumps (mặc định: dấu phân cách ", " và ": ", ensure_ascii=True)
// ---------------------------------------------------------------------------

struct PyFormatter;

impl Formatter for PyFormatter {
    fn begin_array_value<W: ?Sized + io::Write>(&mut self, w: &mut W, first: bool) -> io::Result<()> {
        if first { Ok(()) } else { w.write_all(b", ") }
    }

    fn begin_object_key<W: ?Sized + io::Write>(&mut self, w: &mut W, first: bool) -> io::Result<()> {
        if first { Ok(()) } else { w.write_all(b", ") }
    }

    fn begin_object_value<W: ?Sized + io::Write>(&mut self, w: &mut W) -> io::Result<()> {
        w.write_all(b": ")
    }

    /// `ensure_ascii=True`: mọi ký tự ngoài ' '..='~' thành `\uXXXX` (chữ thường, cặp surrogate cho ký tự ngoài BMP).
    fn write_string_fragment<W: ?Sized + io::Write>(&mut self, w: &mut W, fragment: &str) -> io::Result<()> {
        let mut units = [0u16; 2];
        for c in fragment.chars() {
            if (' '..='~').contains(&c) {
                w.write_all(&[c as u8])?;
            } else {
                for u in c.encode_utf16(&mut units) {
                    write!(w, "\\u{:04x}", u)?;
                }
            }
        }
        Ok(())
    }
}

/// `json.dumps(value)` của Python (giữ thứ tự khoá nhờ feature `preserve_order` của serde_json).
pub fn json_dumps(value: &Value) -> String {
    let mut buf = Vec::new();
    let mut ser = serde_json::Serializer::with_formatter(&mut buf, PyFormatter);
    value.serialize(&mut ser).expect("serialize serde_json::Value");
    String::from_utf8(buf).expect("json output is valid utf-8")
}

// ---------------------------------------------------------------------------
// Ép kiểu như Python
// ---------------------------------------------------------------------------

/// Truthiness của Python: null, false, 0, "", [], {} là sai.
pub fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map(|f| f != 0.0).unwrap_or(true),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

fn parse_py_int(s: &str) -> Option<i64> {
    let s = s.trim();
    let (neg, digits) = match s.as_bytes().first()? {
        b'-' => (true, &s[1..]),
        b'+' => (false, &s[1..]),
        _ => (false, s),
    };
    if digits.is_empty() || digits.starts_with('_') || digits.ends_with('_') || digits.contains("__") {
        return None;
    }
    let cleaned: String = digits.chars().filter(|c| *c != '_').collect();
    if !cleaned.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n: i64 = cleaned.parse().ok()?;
    Some(if neg { -n } else { n })
}

/// `int(x)` của Python cho giá trị JSON (số, chuỗi số nguyên, bool). `None` ứng với việc Python ném lỗi.
pub fn to_int(v: &Value) -> Option<i64> {
    match v {
        Value::Bool(b) => Some(*b as i64),
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().filter(|f| f.is_finite()).map(|f| f.trunc() as i64)),
        Value::String(s) => parse_py_int(s),
        _ => None,
    }
}

/// `float(s)` của Python cho một chuỗi (ô nhập của người dùng): bỏ khoảng trắng hai đầu; chấp nhận dấu `+`/`-`,
/// "5.", ".5", "1e3", "inf", "infinity", "nan" và dấu gạch dưới giữa hai chữ số ("1_000"). Dấu phẩy ("14,8") là lỗi.
/// `None` ứng với việc Python ném `ValueError`. Chữ số Unicode không phải ASCII (vd. Ả Rập) chưa được hỗ trợ.
pub fn py_float(s: &str) -> Option<f64> {
    let s = s.trim();
    let bytes = s.as_bytes();
    for (i, b) in bytes.iter().enumerate() {
        if *b == b'_' {
            let digit_before = i > 0 && bytes[i - 1].is_ascii_digit();
            let digit_after = bytes.get(i + 1).is_some_and(u8::is_ascii_digit);
            if !(digit_before && digit_after) {
                return None;
            }
        }
    }
    let cleaned: String = s.chars().filter(|c| *c != '_').collect();
    // Sau khi bỏ dấu gạch dưới, Rust và Python nhận cùng tập: số thập phân (có mũ), inf, infinity, nan.
    cleaned.parse::<f64>().ok()
}

/// `float(x)` của Python cho giá trị JSON (số, chuỗi số, bool). `None` ứng với việc Python ném lỗi.
pub fn to_float(v: &Value) -> Option<f64> {
    match v {
        Value::Bool(b) => Some(*b as i64 as f64),
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
}

/// Ký tự `str.isspace()` của Python: thêm bốn mã điều khiển `\x1c`-`\x1f` so với `char::is_whitespace`.
fn is_py_space(c: char) -> bool {
    c.is_whitespace() || matches!(c, '\u{1c}'..='\u{1f}')
}

/// `str.strip()` của Python (không đối số).
pub fn py_strip(s: &str) -> &str {
    s.trim_matches(is_py_space)
}

/// Ký tự mà `repr()` của Python viết dạng thoát (`str.isprintable()` là sai). Gần đúng: mã điều khiển, khoảng trắng
/// khác dấu cách và các ký tự định dạng thường gặp (không có bảng Unicode đầy đủ trong thư viện chuẩn).
fn is_unprintable(c: char) -> bool {
    c.is_control()
        || (c.is_whitespace() && c != ' ')
        || matches!(c, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
}

/// `repr(s)` của một chuỗi Python: dấu nháy đơn (nháy kép nếu chuỗi chứa `'` mà không chứa `"`), dấu `\` được nhân đôi.
/// Dùng trong thông báo lỗi hệ điều hành kiểu Python (`[Errno 2] No such file or directory: 'C:\\x'`).
pub fn py_repr_str(s: &str) -> String {
    let quote = if s.contains('\'') && !s.contains('"') { '"' } else { '\'' };
    let mut out = String::with_capacity(s.len() + 2);
    out.push(quote);
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c if is_unprintable(c) => {
                let code = c as u32;
                if code <= 0xff {
                    out.push_str(&format!("\\x{code:02x}"));
                } else if code <= 0xffff {
                    out.push_str(&format!("\\u{code:04x}"));
                } else {
                    out.push_str(&format!("\\U{code:08x}"));
                }
            }
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn strip_follows_python_str_strip() {
        assert_eq!(py_strip("  a b \t\n"), "a b");
        assert_eq!(py_strip("\u{1c}\u{a0}x\u{3000}\u{85}"), "x");
        // U+200B (không phải khoảng trắng) được giữ.
        assert_eq!(py_strip("\u{200b}x"), "\u{200b}x");
        assert_eq!(py_strip(""), "");
    }

    /// Kỳ vọng là kết quả `repr()` chạy thật trong Python 3.13.
    #[test]
    fn repr_of_strings_matches_python() {
        for (input, expected) in [
            ("C:\\Users\\x\\draft.json", r"'C:\\Users\\x\\draft.json'"),
            ("it's", r#""it's""#),
            ("it's \"q\"", r#"'it\'s "q"'"#),
            ("tab\t", r"'tab\t'"),
            ("é", "'é'"),
            ("\0", r"'\x00'"),
            ("\u{7f}", r"'\x7f'"),
            ("\u{200b}", r"'\u200b'"),
            ("\u{a0}", r"'\xa0'"),
            ("😀", "'😀'"),
            ("Dự án", "'Dự án'"),
            ("a\nb", r"'a\nb'"),
            ("a\\'b", r#""a\\'b""#),
            ("\"only double\"", r#"'"only double"'"#),
            ("\u{ad}", r"'\xad'"),
            ("\u{feff}", r"'\ufeff'"),
            ("\u{2028}", r"'\u2028'"),
            ("\u{85}", r"'\x85'"),
            ("\u{3000}", r"'\u3000'"),
        ] {
            assert_eq!(py_repr_str(input), expected, "{input:?}");
        }
    }

    /// `form_urlencode_len` phải đúng từng byte với chuỗi mà `form_urlencode` thật sự dựng (tính trước cỡ thân request).
    #[test]
    fn urlencode_len_is_the_exact_length_of_the_encoded_body() {
        let every_ascii: String = (0u8..128).map(char::from).collect();
        let cases: [&[(&str, &str)]; 6] = [
            &[],
            &[("batch_json", "")],
            &[("batch_json", "{\"a\": [1, 2.5, \"x y\"], \"u\": \"\\u1ea3\"}")],
            &[("email", "a+b@x.com"), ("password", "p@ss w0rd!&=é~*'()"), ("lang", "VI")],
            &[("file_data", "<?xml version=\"1.0\"?>\n<a>日本 Việt 😀</a>\r\n"), ("filename", "Ảnh đẹp (1).xmp")],
            &[("tất cả ASCII", every_ascii.as_str())],
        ];
        for pairs in cases {
            assert_eq!(form_urlencode_len(pairs), form_urlencode(pairs).len(), "{pairs:?}");
        }
    }

    /// Chuỗi kỳ vọng sinh bằng `urllib.parse.urlencode` của Python.
    #[test]
    fn urlencode_matches_python() {
        assert_eq!(
            form_urlencode(&[("email", "a+b@x.com"), ("password", "p@ss w0rd!&=é~*'()"), ("lang", "VI")]),
            "email=a%2Bb%40x.com&password=p%40ss+w0rd%21%26%3D%C3%A9~%2A%27%28%29&lang=VI"
        );
        assert_eq!(
            form_urlencode(&[
                ("file_data", "<?xml version=\"1.0\"?>\n<a b='c'>日本 Việt</a>\r\n"),
                ("filename", "Ảnh đẹp (1).xmp"),
            ]),
            "file_data=%3C%3Fxml+version%3D%221.0%22%3F%3E%0A%3Ca+b%3D%27c%27%3E%E6%97%A5%E6%9C%AC+Vi%E1%BB%87t%3C%2Fa%3E%0D%0A\
             &filename=%E1%BA%A2nh+%C4%91%E1%BA%B9p+%281%29.xmp"
        );
    }

    #[test]
    fn py_float_follows_python() {
        for (input, expected) in [
            ("14.8", 14.8),
            (" 14.8 ", 14.8),
            ("+1", 1.0),
            ("-1.5", -1.5),
            (".5", 0.5),
            ("5.", 5.0),
            ("1e3", 1000.0),
            ("1E-3", 0.001),
            ("1_000.5", 1000.5),
            ("1_0e1_0", 10e10),
            ("0", 0.0),
        ] {
            assert_eq!(py_float(input), Some(expected), "{input:?}");
        }
        assert_eq!(py_float("inf"), Some(f64::INFINITY));
        assert_eq!(py_float("-Infinity"), Some(f64::NEG_INFINITY));
        assert!(py_float("NaN").unwrap().is_nan());
        for bad in [
            "", " ", "abc", "1,5", "14,8", "1 2", "_1", "1_", "1__0", "1_.5", "1._5", ".", "e5", "1e", "1e+", "0x10",
            "1f", "--1", "+-1", "inf_", "in_f", "1.5.2",
        ] {
            assert_eq!(py_float(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn json_dumps_matches_python() {
        // json.dumps({"extensions": [".JPG", ".ARW"]})
        assert_eq!(json_dumps(&json!({"extensions": [".JPG", ".ARW"]})), r#"{"extensions": [".JPG", ".ARW"]}"#);
        // json.dumps({"mode": "c1_to_lr", "exp_offset": 0.1, "items": [{"filename": "a.cos", "cos_data": "x\ny"}]})
        assert_eq!(
            json_dumps(
                &json!({"mode": "c1_to_lr", "exp_offset": 0.1, "items": [{"filename": "a.cos", "cos_data": "x\ny"}]})
            ),
            r#"{"mode": "c1_to_lr", "exp_offset": 0.1, "items": [{"filename": "a.cos", "cos_data": "x\ny"}]}"#
        );
        // ensure_ascii (mặc định của Python): json.dumps({"a": "Việt 😀 \"q\" \\ \x7f"}) cho đúng chuỗi dưới đây:
        // ký tự ngoài ASCII thành mã escape 4 chữ số hex (emoji thành cặp surrogate) và DEL (0x7f) cũng bị escape.
        let bs = '\\';
        let expected = format!("{{\"a\": \"Vi{bs}u1ec7t {bs}ud83d{bs}ude00 \\\"q\\\" \\\\ {bs}u007f\"}}");
        assert_eq!(json_dumps(&json!({"a": "Việt 😀 \"q\" \\ \u{7f}"})), expected);
        assert_eq!(json_dumps(&json!({})), "{}");
        assert_eq!(json_dumps(&json!([])), "[]");
        assert_eq!(json_dumps(&json!({"k": null, "t": true, "n": -3})), r#"{"k": null, "t": true, "n": -3}"#);
    }

    #[test]
    fn python_truthiness() {
        assert!(!truthy(&json!(null)));
        assert!(!truthy(&json!(false)));
        assert!(!truthy(&json!(0)));
        assert!(!truthy(&json!("")));
        assert!(!truthy(&json!([])));
        assert!(truthy(&json!(1)));
        assert!(truthy(&json!("0"))); // chuỗi "0" trong Python là truthy
        assert!(truthy(&json!(true)));
        assert!(truthy(&json!({"a": 1})));
    }

    #[test]
    fn python_int_and_float() {
        assert_eq!(to_int(&json!(12)), Some(12));
        assert_eq!(to_int(&json!(12.9)), Some(12));
        assert_eq!(to_int(&json!(-12.9)), Some(-12));
        assert_eq!(to_int(&json!(" 42 ")), Some(42));
        assert_eq!(to_int(&json!("1_000")), Some(1000));
        assert_eq!(to_int(&json!("12.5")), None);
        assert_eq!(to_int(&json!("")), None);
        assert_eq!(to_int(&json!(null)), None);
        assert_eq!(to_int(&json!(true)), Some(1));
        assert_eq!(to_float(&json!("5")), Some(5.0));
        assert_eq!(to_float(&json!(2.5)), Some(2.5));
        assert_eq!(to_float(&json!(null)), None);
    }
}
