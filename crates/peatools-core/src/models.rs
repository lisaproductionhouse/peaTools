//! Mô hình dữ liệu đọc từ `app_config.json`.

use serde_json::{Map, Value};

use crate::pycompat;

/// Một thông báo của server (`notifications[]` trong `app_config.json`). Server còn gửi kiểu trình bày của banner
/// bản cũ (màu, ảnh nền, hiệu ứng…); giao diện mới không dùng nên bỏ qua.
#[derive(Clone, Debug, PartialEq)]
pub struct Notification {
    pub text: String,
    pub link: String,
}

impl Notification {
    fn from_object(o: &Map<String, Value>) -> Notification {
        let text = |key: &str| -> String {
            match o.get(key) {
                Some(Value::String(s)) => s.clone(),
                Some(Value::Number(n)) => n.to_string(),
                Some(Value::Bool(b)) => if *b { "True" } else { "False" }.to_string(),
                _ => String::new(),
            }
        };
        Notification { text: text("text"), link: text("link") }
    }
}

/// `[n for n in notif_list if n.get('is_active')]`: chỉ giữ thông báo đang bật (truthiness của Python).
pub fn parse_notifications(v: &Value) -> Vec<Notification> {
    let Some(list) = v.as_array() else {
        return Vec::new();
    };
    list.iter()
        .filter_map(Value::as_object)
        .filter(|o| o.get("is_active").map(pycompat::truthy).unwrap_or(false))
        .map(Notification::from_object)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn keeps_only_active_notifications() {
        let v = json!([
            {"is_active": 1, "text": "Xin chào", "link": "https://x.vn", "style": "pulse"},
            {"is_active": 0, "text": "ẩn"},
            {"text": "không có cờ is_active"},
            "không phải object",
            {"is_active": true}
        ]);
        let list = parse_notifications(&v);
        assert_eq!(list.len(), 2);
        assert_eq!((list[0].text.as_str(), list[0].link.as_str()), ("Xin chào", "https://x.vn"));
        assert_eq!((list[1].text.as_str(), list[1].link.as_str()), ("", ""));
    }

    #[test]
    fn non_list_gives_empty() {
        assert!(parse_notifications(&json!({"a": 1})).is_empty());
        assert!(parse_notifications(&json!(null)).is_empty());
    }
}
