//! Mô hình dữ liệu đọc từ `app_config.json`.

use serde_json::{Map, Value};

use crate::pycompat;

/// Một thông báo trên banner (`notifications[]` trong `app_config.json`).
///
/// Tên khoá lấy từ `NotificationBanner` bên Python (contract API chưa mô tả schema này).
#[derive(Clone, Debug, PartialEq)]
pub struct Notification {
    pub text: String,
    pub link: String,
    pub bg_image: String,
    pub bg_color: String,
    pub text_color: String,
    /// "marquee" | "flash" | "typewriter" | "pulse" (kiểu lạ thì coi như đứng yên).
    pub style: String,
    /// Thời gian hiển thị, đơn vị giây. Giá trị > 1000 được hiểu là mili giây (như bản Python).
    pub duration_secs: f64,
    /// Chờ bao lâu rồi mới hiện, đơn vị giây.
    pub delay_secs: f64,
}

impl Notification {
    pub fn duration_ms(&self) -> u64 {
        (self.duration_secs * 1000.0).max(0.0) as u64
    }

    pub fn delay_ms(&self) -> u64 {
        (self.delay_secs * 1000.0).max(0.0) as u64
    }

    /// Thông báo "có bản mới" mà app tự dựng khi bị khoá cập nhật (chữ do giao diện chọn theo ngôn ngữ).
    pub fn update_prompt(text: String, link: String) -> Notification {
        Notification {
            text,
            link,
            bg_image: String::new(),
            bg_color: "#e74c3c".into(),
            text_color: "#ffffff".into(),
            style: "flash".into(),
            // Python: duration 9999999 -> (> 1000) chia 1000.
            duration_secs: 9999999.0 / 1000.0,
            delay_secs: 0.0,
        }
    }

    fn from_object(o: &Map<String, Value>) -> Notification {
        let s = |key: &str, default: &str| -> String {
            match o.get(key) {
                Some(Value::String(s)) => s.clone(),
                Some(Value::Number(n)) => n.to_string(),
                Some(Value::Bool(b)) => if *b { "True" } else { "False" }.to_string(),
                _ => default.to_string(),
            }
        };
        let mut duration = o.get("duration").and_then(pycompat::to_float).unwrap_or(5.0);
        if duration > 1000.0 {
            duration /= 1000.0;
        }
        let delay = o.get("delay").and_then(pycompat::to_float).unwrap_or(0.0);
        Notification {
            text: s("text", ""),
            link: s("link", ""),
            bg_image: s("bg_image", ""),
            bg_color: s("bg_color", "#2c3e50"),
            text_color: s("text_color", "#ffffff"),
            style: s("style", "marquee"),
            duration_secs: duration,
            delay_secs: delay,
        }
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
    fn keeps_only_active_notifications_with_defaults() {
        let v = json!([
            {"is_active": 1, "text": "Xin chào", "style": "pulse", "duration": 8, "delay": 2},
            {"is_active": 0, "text": "ẩn"},
            {"text": "không có cờ is_active"},
            "không phải object",
            {"is_active": true}
        ]);
        let list = parse_notifications(&v);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].text, "Xin chào");
        assert_eq!(list[0].style, "pulse");
        assert_eq!(list[0].duration_ms(), 8000);
        assert_eq!(list[0].delay_ms(), 2000);
        // Mặc định như Python
        assert_eq!(list[1].bg_color, "#2c3e50");
        assert_eq!(list[1].text_color, "#ffffff");
        assert_eq!(list[1].style, "marquee");
        assert_eq!(list[1].duration_ms(), 5000);
        assert_eq!(list[1].delay_ms(), 0);
    }

    #[test]
    fn duration_above_1000_is_milliseconds() {
        let v = json!([{"is_active": true, "duration": 7000}]);
        assert_eq!(parse_notifications(&v)[0].duration_ms(), 7000);
    }

    #[test]
    fn non_list_gives_empty() {
        assert!(parse_notifications(&json!({"a": 1})).is_empty());
        assert!(parse_notifications(&json!(null)).is_empty());
    }
}
