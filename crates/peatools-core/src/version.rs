//! So sánh phiên bản cho cơ chế "bản mới thì khoá app" (`latest_version` > phiên bản đang chạy).
//!
//! Bản Python so `float(latest_version) > float(APP_VERSION)`. Bản Rust có phiên bản dạng 0.0.1 nên `float()` không dùng
//! được; ở đây so theo từng số cách nhau bằng dấu chấm, thiếu thì coi là 0 ("1.00" == "1.0.0").
//!
//! Hai cách so cho cùng kết quả khi các chuỗi có cùng số chữ số thập phân ("1.00", "1.05", "1.10", "2.00"). Chúng khác
//! nhau khi số chữ số không đều: `float("1.10") > float("1.5")` là sai (1.1 < 1.5) còn so theo từng số thì
//! 10 > 5 là đúng. Nếu máy chủ muốn báo "1.10" là bản sau "1.9" thì cách so này đúng ý hơn; hãy giữ `latest_version`
//! luôn viết cùng một kiểu để tránh nhầm.

use serde_json::Value;

/// "0.0.1" -> [0, 0, 1]. Chỉ nhận chữ số và dấu chấm (tự bỏ khoảng trắng hai đầu, như `float()`).
pub fn parse_version(s: &str) -> Option<Vec<u64>> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    s.split('.')
        .map(
            |part| {
                if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
                    None
                } else {
                    part.parse::<u64>().ok()
                }
            },
        )
        .collect()
}

/// `latest` > `current`? `None` nếu một trong hai không đọc được (Python: `float()` ném lỗi).
pub fn is_newer(latest: &str, current: &str) -> Option<bool> {
    let a = parse_version(latest)?;
    let b = parse_version(current)?;
    let n = a.len().max(b.len());
    for i in 0..n {
        let x = a.get(i).copied().unwrap_or(0);
        let y = b.get(i).copied().unwrap_or(0);
        if x != y {
            return Some(x > y);
        }
    }
    Some(false)
}

/// Server có thể gửi `latest_version` dạng chuỗi ("1.05") hoặc số JSON (1.05); `float()` của Python nhận cả hai.
pub fn version_text(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn compares_dotted_versions() {
        assert_eq!(is_newer("1.00", "0.0.1"), Some(true));
        assert_eq!(is_newer("0.0.1", "0.0.1"), Some(false));
        assert_eq!(is_newer("0.0.2", "0.0.1"), Some(true));
        assert_eq!(is_newer("0.0.1", "0.0.2"), Some(false));
        assert_eq!(is_newer("1.00", "1.0.0"), Some(false));
        assert_eq!(is_newer("1.05", "1.00"), Some(true));
        assert_eq!(is_newer(" 2 ", "1.99"), Some(true));
    }

    #[test]
    fn agrees_with_python_float_for_even_decimals() {
        // Cùng hai chữ số thập phân: so từng số == so `float` của Python.
        for (latest, current, python_float) in
            [("1.05", "1.00", true), ("1.10", "1.05", true), ("1.00", "1.10", false), ("2.00", "1.99", true)]
        {
            assert_eq!(is_newer(latest, current), Some(python_float), "{latest} vs {current}");
        }
    }

    #[test]
    fn differs_from_python_float_for_uneven_decimals() {
        // Python: float("1.10") > float("1.5") là False; ở đây coi 10 > 5 nên là True (đã ghi trong chú thích đầu tệp).
        assert_eq!(is_newer("1.10", "1.5"), Some(true));
        assert_eq!(is_newer("1.5", "1.10"), Some(false));
    }

    #[test]
    fn unparsable_is_none() {
        assert_eq!(is_newer("abc", "0.0.1"), None);
        assert_eq!(is_newer("", "0.0.1"), None);
        assert_eq!(is_newer("1..2", "0.0.1"), None);
        assert_eq!(is_newer("v1.0", "0.0.1"), None);
    }

    #[test]
    fn json_number_version() {
        assert_eq!(version_text(&json!(1.05)).as_deref(), Some("1.05"));
        assert_eq!(version_text(&json!(2)).as_deref(), Some("2"));
        assert_eq!(version_text(&json!("0.0.1")).as_deref(), Some("0.0.1"));
        assert_eq!(version_text(&json!(null)), None);
    }
}
