//! Chu kỳ hiển thị và hiệu ứng của banner thông báo (`NotificationBanner` bên Python).
//!
//! Thuần logic, không có đồng hồ riêng: người gọi đưa vào "thời gian hiện tại" tính bằng giây (đồng hồ đơn điệu,
//! bắt đầu ở 0 lúc mở app) nên kiểm thử được. Giao diện chỉ việc vẽ theo kết quả.
//!
//! Hành vi giữ từ Python:
//! - Hiện lần lượt từng thông báo; mỗi thông báo hiện `duration` giây rồi sang thông báo kế tiếp (vòng tròn).
//! - `delay` > 0: banner ẩn trong `delay` giây rồi mới hiện (lặp lại ở mỗi vòng).
//! - Kiểu hiệu ứng: `marquee`, `flash` (nháy 0,6 giây), `typewriter` (0,1 giây/ký tự, dừng 2 giây rồi gõ lại),
//!   `pulse` (đổi màu chữ mỗi 0,4 giây qua màu gốc, đỏ, cam, xanh lá, xanh dương).
//!
//! Khác biệt có chủ ý: bản Python gọi lại `show_next()` mỗi lần đồng bộ 60 giây mà không huỷ vòng cũ, nên số vòng lặp
//! chồng nhau tăng dần và hiệu ứng bị khởi động lại liên tục. Ở đây danh sách không đổi thì chu kỳ chạy tiếp.

use crate::models::Notification;

/// Nháy: hiện 0,6 giây rồi ẩn 0,6 giây.
const FLASH_HALF_SECS: f64 = 0.6;
/// Gõ chữ: 0,1 giây mỗi ký tự.
const TYPE_STEP_SECS: f64 = 0.1;
/// Gõ xong thì đợi 2 giây rồi gõ lại từ đầu.
const TYPE_PAUSE_SECS: f64 = 2.0;
/// Đổi màu chữ mỗi 0,4 giây.
const PULSE_STEP_SECS: f64 = 0.4;
/// Màu pulse sau màu gốc.
pub const PULSE_COLORS: [&str; 4] = ["#ff4757", "#ffa502", "#2ed573", "#1e90ff"];
/// Tốc độ chữ chạy của kiểu marquee (điểm ảnh/giây), xấp xỉ 10 ký tự mỗi giây của bản Python.
pub const MARQUEE_SPEED_PX: f64 = 80.0;
/// Chặn vòng lặp vô hạn khi đồng hồ nhảy rất xa (máy ngủ dậy).
const MAX_ADVANCE_STEPS: usize = 1000;
/// Thời gian hiện tối thiểu, tránh quay vòng không nghỉ nếu server gửi `duration` bằng 0.
const MIN_DURATION_SECS: f64 = 0.1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Marquee,
    Flash,
    Typewriter,
    Pulse,
    /// Kiểu lạ: chữ đứng yên (Python không chạy hiệu ứng nào).
    Static,
}

impl Style {
    pub fn parse(s: &str) -> Style {
        match s {
            "marquee" => Style::Marquee,
            "flash" => Style::Flash,
            "typewriter" => Style::Typewriter,
            "pulse" => Style::Pulse,
            _ => Style::Static,
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum State {
    Idle,
    /// Đang chờ `delay`: banner ẩn.
    Delay {
        idx: usize,
        until: f64,
    },
    /// Đang hiện thông báo `idx` từ `started` tới `until`.
    Show {
        idx: usize,
        started: f64,
        until: f64,
    },
}

#[derive(Debug)]
pub struct Banner {
    items: Vec<Notification>,
    state: State,
}

/// Thông báo đang hiện và thời gian đã hiện (giây), để giao diện tính hiệu ứng.
#[derive(Debug)]
pub struct Current<'a> {
    pub notification: &'a Notification,
    pub elapsed: f64,
}

impl Default for Banner {
    fn default() -> Self {
        Banner::new()
    }
}

impl Banner {
    pub fn new() -> Banner {
        Banner { items: Vec::new(), state: State::Idle }
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// `load_notifications`: thay danh sách (đã lọc `is_active`). Giống danh sách cũ thì giữ nguyên chu kỳ.
    pub fn set_items(&mut self, items: Vec<Notification>, now: f64) {
        if items == self.items {
            return;
        }
        self.items = items;
        if self.items.is_empty() {
            self.state = State::Idle;
        } else {
            self.begin(0, now);
        }
    }

    fn duration_secs(&self, idx: usize) -> f64 {
        (self.items[idx].duration_ms() as f64 / 1000.0).max(MIN_DURATION_SECS)
    }

    /// `show_next()` cho thông báo `idx` tại thời điểm `at`.
    fn begin(&mut self, idx: usize, at: f64) {
        let delay = self.items[idx].delay_ms() as f64 / 1000.0;
        if delay > 0.0 {
            self.state = State::Delay { idx, until: at + delay };
        } else {
            self.state = State::Show { idx, started: at, until: at + self.duration_secs(idx) };
        }
    }

    fn advance(&mut self, now: f64) {
        for _ in 0..MAX_ADVANCE_STEPS {
            match self.state {
                State::Idle => return,
                State::Delay { idx, until } if now >= until => {
                    self.state = State::Show { idx, started: until, until: until + self.duration_secs(idx) };
                }
                State::Show { idx, until, .. } if now >= until => {
                    let next = (idx + 1) % self.items.len();
                    self.begin(next, until);
                }
                _ => return,
            }
        }
        // Đồng hồ nhảy quá xa: bắt đầu lại từ thời điểm hiện tại cho thông báo kế tiếp.
        if let State::Delay { idx, .. } | State::Show { idx, .. } = self.state {
            let next = (idx + 1) % self.items.len();
            self.begin(next, now);
        }
    }

    /// Cập nhật theo thời gian và trả về thông báo cần vẽ (`None` khi không có gì hoặc đang trong thời gian `delay`).
    pub fn tick(&mut self, now: f64) -> Option<Current<'_>> {
        if self.items.is_empty() {
            return None;
        }
        self.advance(now);
        match self.state {
            State::Show { idx, started, .. } => {
                Some(Current { notification: &self.items[idx], elapsed: (now - started).max(0.0) })
            }
            _ => None,
        }
    }

    /// Thời điểm trạng thái sẽ đổi (hết `delay` hoặc hết `duration`), để giao diện lên lịch vẽ lại.
    pub fn next_change(&self) -> Option<f64> {
        match self.state {
            State::Idle => None,
            State::Delay { until, .. } | State::Show { until, .. } => Some(until),
        }
    }
}

/// Số bước đã qua sau `elapsed` giây. Cộng thêm một lượng rất nhỏ để sai số số thực (0,3 / 0,1 = 2,9999...) không làm
/// lệch một bước đúng tại mốc.
fn steps(elapsed: f64, step: f64) -> i64 {
    (elapsed / step + 1e-9).floor() as i64
}

/// Kiểu `flash`: hiện/ẩn luân phiên, bắt đầu bằng hiện.
pub fn flash_visible(elapsed: f64) -> bool {
    steps(elapsed, FLASH_HALF_SECS) % 2 == 0
}

/// Kiểu `typewriter`: số ký tự (theo ký tự Unicode) đang hiện sau `elapsed` giây.
pub fn typewriter_len(text_chars: usize, elapsed: f64) -> usize {
    let typing = (text_chars as f64 + 1.0) * TYPE_STEP_SECS;
    let t = elapsed.rem_euclid(typing + TYPE_PAUSE_SECS);
    if t < typing - 1e-9 { (steps(t, TYPE_STEP_SECS).max(0) as usize).min(text_chars) } else { text_chars }
}

/// Kiểu `pulse`: màu chữ hiện tại (màu gốc rồi tới `PULSE_COLORS`, lặp lại).
pub fn pulse_color(original: &str, elapsed: f64) -> &str {
    let step = steps(elapsed, PULSE_STEP_SECS).max(0) as usize;
    match step % (PULSE_COLORS.len() + 1) {
        0 => original,
        n => PULSE_COLORS[n - 1],
    }
}

/// Kiểu `marquee`: toạ độ x (điểm ảnh, tính từ mép trái khung) của mép trái chữ. Chữ vào từ mép phải, chạy sang
/// trái tới khi ra khỏi khung rồi quay lại.
pub fn marquee_x(elapsed: f64, text_width: f64, box_width: f64) -> f64 {
    let period = (text_width + box_width).max(1.0);
    box_width - (elapsed * MARQUEE_SPEED_PX).rem_euclid(period)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notif(text: &str, duration: f64, delay: f64) -> Notification {
        Notification {
            text: text.into(),
            link: String::new(),
            bg_image: String::new(),
            bg_color: "#2c3e50".into(),
            text_color: "#ffffff".into(),
            style: "marquee".into(),
            duration_secs: duration,
            delay_secs: delay,
        }
    }

    fn shown(b: &mut Banner, now: f64) -> Option<(String, f64)> {
        // làm tròn để so sánh số thực không bị sai số
        b.tick(now).map(|c| (c.notification.text.clone(), (c.elapsed * 1e6).round() / 1e6))
    }

    #[test]
    fn cycles_through_notifications() {
        let mut b = Banner::new();
        assert!(shown(&mut b, 0.0).is_none());
        b.set_items(vec![notif("A", 5.0, 0.0), notif("B", 3.0, 0.0)], 10.0);

        assert_eq!(shown(&mut b, 10.0), Some(("A".into(), 0.0)));
        assert_eq!(shown(&mut b, 12.5), Some(("A".into(), 2.5)));
        assert_eq!(shown(&mut b, 15.0), Some(("B".into(), 0.0)));
        assert_eq!(shown(&mut b, 17.9), Some(("B".into(), 2.9)));
        // quay lại thông báo đầu
        let (text, elapsed) = shown(&mut b, 18.5).unwrap();
        assert_eq!(text, "A");
        assert!((elapsed - 0.5).abs() < 1e-9);
    }

    #[test]
    fn delay_hides_banner_before_each_showing() {
        let mut b = Banner::new();
        b.set_items(vec![notif("A", 4.0, 2.0)], 0.0);
        assert!(shown(&mut b, 0.0).is_none());
        assert!(shown(&mut b, 1.9).is_none());
        assert_eq!(shown(&mut b, 2.0), Some(("A".into(), 0.0)));
        assert_eq!(shown(&mut b, 5.9).map(|x| x.0), Some("A".into()));
        // hết 4 giây hiện thì lại ẩn 2 giây chờ (một thông báo duy nhất vẫn có delay ở mỗi vòng)
        assert!(shown(&mut b, 6.0).is_none());
        assert!(shown(&mut b, 7.9).is_none());
        assert_eq!(shown(&mut b, 8.0), Some(("A".into(), 0.0)));
    }

    #[test]
    fn same_list_does_not_restart_but_changed_list_does() {
        let mut b = Banner::new();
        let list = vec![notif("A", 5.0, 0.0), notif("B", 5.0, 0.0)];
        b.set_items(list.clone(), 0.0);
        assert_eq!(shown(&mut b, 6.0).map(|x| x.0), Some("B".into()));
        // Đồng bộ 60 giây trả cùng danh sách: không khởi động lại.
        b.set_items(list.clone(), 6.0);
        assert_eq!(shown(&mut b, 6.5), Some(("B".into(), 1.5)));
        // Danh sách khác: bắt đầu lại từ đầu.
        b.set_items(vec![notif("C", 5.0, 0.0)], 7.0);
        assert_eq!(shown(&mut b, 7.0), Some(("C".into(), 0.0)));
        // Danh sách rỗng: ẩn.
        b.set_items(vec![], 8.0);
        assert!(shown(&mut b, 8.0).is_none());
        assert!(b.next_change().is_none());
    }

    #[test]
    fn zero_duration_does_not_spin_and_big_clock_jumps_are_safe() {
        let mut b = Banner::new();
        b.set_items(vec![notif("A", 0.0, 0.0), notif("B", 0.0, 0.0)], 0.0);
        assert!(b.next_change().unwrap() >= 0.1);
        // Máy ngủ một ngày rồi dậy
        assert!(shown(&mut b, 86_400.0).is_some());
    }

    #[test]
    fn next_change_reports_the_deadline() {
        let mut b = Banner::new();
        b.set_items(vec![notif("A", 5.0, 2.0)], 1.0);
        assert_eq!(b.next_change(), Some(3.0));
        b.tick(3.0);
        assert_eq!(b.next_change(), Some(8.0));
    }

    #[test]
    fn style_parsing() {
        assert_eq!(Style::parse("marquee"), Style::Marquee);
        assert_eq!(Style::parse("flash"), Style::Flash);
        assert_eq!(Style::parse("typewriter"), Style::Typewriter);
        assert_eq!(Style::parse("pulse"), Style::Pulse);
        assert_eq!(Style::parse("zzz"), Style::Static);
    }

    #[test]
    fn flash_toggles_every_600ms() {
        assert!(flash_visible(0.0));
        assert!(flash_visible(0.59));
        assert!(!flash_visible(0.6));
        assert!(!flash_visible(1.19));
        assert!(flash_visible(1.2));
    }

    #[test]
    fn typewriter_types_then_pauses_then_restarts() {
        // "abc": gõ 0,4 giây (4 bước: 0..=3 ký tự), dừng 2 giây, chu kỳ 2,4 giây.
        assert_eq!(typewriter_len(3, 0.0), 0);
        assert_eq!(typewriter_len(3, 0.1), 1);
        assert_eq!(typewriter_len(3, 0.25), 2);
        assert_eq!(typewriter_len(3, 0.3), 3);
        assert_eq!(typewriter_len(3, 1.0), 3);
        assert_eq!(typewriter_len(3, 2.39), 3);
        assert_eq!(typewriter_len(3, 2.4), 0);
        assert_eq!(typewriter_len(0, 5.0), 0);
    }

    #[test]
    fn pulse_cycles_through_colors() {
        assert_eq!(pulse_color("#ffffff", 0.0), "#ffffff");
        assert_eq!(pulse_color("#ffffff", 0.4), "#ff4757");
        assert_eq!(pulse_color("#ffffff", 0.8), "#ffa502");
        assert_eq!(pulse_color("#ffffff", 1.2), "#2ed573");
        assert_eq!(pulse_color("#ffffff", 1.6), "#1e90ff");
        assert_eq!(pulse_color("#ffffff", 2.0), "#ffffff");
    }

    #[test]
    fn marquee_enters_from_right_and_loops() {
        let (text_w, box_w) = (200.0, 600.0);
        assert_eq!(marquee_x(0.0, text_w, box_w), 600.0);
        assert!(marquee_x(1.0, text_w, box_w) < 600.0);
        // Hết một chu kỳ (800 px / 80 px/s = 10 giây) thì quay lại mép phải.
        assert!((marquee_x(10.0, text_w, box_w) - 600.0).abs() < 1e-6);
    }
}
