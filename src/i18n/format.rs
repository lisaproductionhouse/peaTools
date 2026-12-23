//! Định dạng số và thời gian theo ngôn ngữ.

use std::time::Duration;

use super::strings;
use crate::domain::Lang;

/// `1250` → `"1,250"`.
pub fn format_amount(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, ch) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// Giá một lượt chạy: `5.0` → `"5"`, `1.5` → `"1.5"`.
pub fn format_cost(amount: f64) -> String {
    peatools_core::session::format_cost_number(amount)
}

/// Thời gian tương đối: "Vừa xong", "5 phút trước", "3 giờ trước", "2 ngày trước"...
pub fn time_ago(lang: Lang, age: Duration) -> String {
    let t = strings(lang);
    let secs = age.as_secs();
    let (pattern, n) = match secs {
        0..=59 => return t.ago_now.to_owned(),
        60..=3_599 => (t.ago_minutes, secs / 60),
        3_600..=86_399 => (t.ago_hours, secs / 3_600),
        _ => (t.ago_days, secs / 86_400),
    };
    pattern.replace("{n}", &n.to_string())
}

/// Dung lượng dễ đọc: `0 B`, `12 KB`, `340 MB`, `1.50 GB` (1 KB = 1024 B).
pub fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    match unit {
        0 => format!("{bytes} B"),
        _ if value >= 100.0 => format!("{value:.0} {}", UNITS[unit]),
        _ if value >= 10.0 => format!("{value:.1} {}", UNITS[unit]),
        _ => format!("{value:.2} {}", UNITS[unit]),
    }
}

/// Điền các chỗ trống `{khoá}` trong chuỗi giao diện: `fill("{n} mục", &[("n", "3".into())])`.
pub fn fill(pattern: &str, values: &[(&str, String)]) -> String {
    values
        .iter()
        .fold(pattern.to_owned(), |text, (key, value)| {
            text.replace(&format!("{{{key}}}"), value)
        })
}

/// Thời lượng xử lý: `2.3 s` hoặc `1:05`.
pub fn format_duration(elapsed: Duration) -> String {
    if elapsed < Duration::from_secs(60) {
        format!("{:.1} s", elapsed.as_secs_f64())
    } else {
        let total = elapsed.as_secs();
        format!("{}:{:02}", total / 60, total % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_thousands_separators() {
        assert_eq!(format_amount(0), "0");
        assert_eq!(format_amount(999), "999");
        assert_eq!(format_amount(1_250), "1,250");
        assert_eq!(format_amount(48_600), "48,600");
        assert_eq!(format_amount(1_234_567), "1,234,567");
    }

    #[test]
    fn relative_time_in_three_languages() {
        assert_eq!(time_ago(Lang::Vi, Duration::from_secs(10)), "Vừa xong");
        assert_eq!(
            time_ago(Lang::Vi, Duration::from_secs(5 * 60)),
            "5 phút trước"
        );
        assert_eq!(time_ago(Lang::En, Duration::from_secs(5 * 60)), "5 min ago");
        assert_eq!(
            time_ago(Lang::Zh, Duration::from_secs(3 * 3_600)),
            "3 小时前"
        );
        assert_eq!(
            time_ago(Lang::En, Duration::from_secs(2 * 86_400)),
            "2 d ago"
        );
    }

    #[test]
    fn formats_sizes_with_sensible_precision() {
        assert_eq!(format_size(0), "0 B");
        assert_eq!(format_size(512), "512 B");
        assert_eq!(format_size(12 * 1024), "12.0 KB");
        assert_eq!(format_size(340 * 1024 * 1024), "340 MB");
        assert_eq!(format_size(1_610_612_736), "1.50 GB");
    }

    #[test]
    fn fills_named_placeholders() {
        let text = fill(
            "Tổng {used} / {limit}",
            &[("used", "3 GB".into()), ("limit", "4 GB".into())],
        );
        assert_eq!(text, "Tổng 3 GB / 4 GB");
        assert_eq!(fill("{n} mục", &[("n", "7".into())]), "7 mục");
    }

    #[test]
    fn durations_switch_to_minutes_after_one_minute() {
        assert_eq!(format_duration(Duration::from_millis(2_340)), "2.3 s");
        assert_eq!(format_duration(Duration::from_secs(65)), "1:05");
    }
}
