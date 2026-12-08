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
}
