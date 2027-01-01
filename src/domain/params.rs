//! Thông số bù trừ: 6 thông số dùng chung cho Preset (C1→C1, LR→LR) và C1 → XMP Mix, thêm 5 thông
//! số của C1 → XMP Mix mới có điều khiển trên giao diện, chưa nối vào phần xử lý.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Param {
    Exposure,
    Brightness,
    Wb,
    Tint,
    Shadows,
    Sat,
    Highlight,
    Black,
    White,
    Contrast,
    Angle,
}

impl Param {
    /// Các thông số đã nối vào phần xử lý: chỉ những thông số này được gửi đi.
    pub const APPLIED: [Param; 6] = [
        Param::Exposure,
        Param::Brightness,
        Param::Wb,
        Param::Tint,
        Param::Shadows,
        Param::Sat,
    ];

    /// Bảng của C1 → XMP Mix, theo thứ tự hiện trên giao diện.
    pub const MIX: [Param; 11] = [
        Param::Wb,
        Param::Tint,
        Param::Exposure,
        Param::Contrast,
        Param::Brightness,
        Param::Sat,
        Param::Highlight,
        Param::Shadows,
        Param::White,
        Param::Black,
        Param::Angle,
    ];

    /// Mới có điều khiển, chưa áp dụng khi xuất.
    pub const fn is_pending(self) -> bool {
        matches!(
            self,
            Param::Contrast | Param::Highlight | Param::Black | Param::White | Param::Angle
        )
    }

    /// Tên hiện trên bảng của C1 → XMP Mix.
    pub const fn mix_label(self) -> &'static str {
        match self {
            Param::Wb => "Kelvin",
            Param::Sat => "Saturation",
            Param::Shadows => "Shadow",
            other => other.label(),
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Param::Exposure => "Exposure",
            Param::Brightness => "Brightness",
            Param::Wb => "WB",
            Param::Tint => "Tint",
            Param::Shadows => "Shadows",
            Param::Sat => "Sat",
            Param::Highlight => "Highlight",
            Param::Black => "Black",
            Param::White => "White",
            Param::Contrast => "Contrast",
            Param::Angle => "Angle",
        }
    }

    /// Vị trí trong `Adjustments` (thứ tự khai báo).
    pub const fn slot(self) -> usize {
        self as usize
    }
}

/// Số nấc tối đa theo mỗi chiều (Exposure: 100 nấc × 0.1 = ±10.0; còn lại ±100).
/// Đây là giới hạn tạm — chỉnh lại theo thang đo thật của từng thông số.
/// Bấm nhảy nhanh (giữ Shift) = bằng 10 bước.
const BIG_STEP: i32 = 10;

impl Param {
    /// Giá trị của một bước và giới hạn, theo bản cũ: `(đơn vị, số bước tối đa mỗi chiều)`.
    const fn step_and_limit(self) -> (f64, i32) {
        match self {
            Param::Exposure => (0.1, 50),
            Param::Brightness => (1.0, 50),
            Param::Wb => (50.0, 400),
            Param::Tint => (1.0, 150),
            // Góc chỉnh thẳng: bước 0.1°, tối đa ±45°.
            Param::Angle => (0.1, 450),
            Param::Shadows
            | Param::Sat
            | Param::Highlight
            | Param::Black
            | Param::White
            | Param::Contrast => (1.0, 100),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Adjustment {
    enabled: bool,
    steps: i32,
}

/// Trạng thái bật/tắt + giá trị bù trừ của mọi thông số.
///
/// Giá trị lưu bằng "số nấc" (số nguyên) nên bước 0.1 của Exposure không bị sai số số thực.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Adjustments {
    items: [Adjustment; Param::MIX.len()],
}

impl Adjustments {
    pub fn is_enabled(&self, param: Param) -> bool {
        self.items[param.slot()].enabled
    }

    pub fn set_enabled(&mut self, param: Param, enabled: bool) {
        self.items[param.slot()].enabled = enabled;
    }

    /// Tăng (`direction > 0`) hoặc giảm (`direction < 0`) một nấc; `big` nhảy 10 nấc.
    pub fn nudge(&mut self, param: Param, direction: i32, big: bool) {
        let unit = if big { BIG_STEP } else { 1 };
        let item = &mut self.items[param.slot()];
        let (_, limit) = param.step_and_limit();
        item.steps = (item.steps + direction.signum() * unit).clamp(-limit, limit);
    }

    /// Giá trị thực: Exposure, Angle = nấc × 0.1; các thông số còn lại là số nguyên.
    pub fn value(&self, param: Param) -> f64 {
        let steps = self.items[param.slot()].steps;
        if matches!(param, Param::Exposure | Param::Angle) {
            // Chia thay vì nhân 0.1 để 3 bước đúng bằng 0.3.
            f64::from(steps) / 10.0
        } else {
            f64::from(steps) * param.step_and_limit().0
        }
    }

    pub fn display(&self, param: Param) -> String {
        let value = self.value(param);
        match param {
            Param::Exposure | Param::Angle if value == 0.0 => "0.0".to_owned(),
            Param::Exposure | Param::Angle => format!("{value:+.1}"),
            _ if value == 0.0 => "0".to_owned(),
            _ => format!("{value:+.0}"),
        }
    }

    pub fn active(&self, locked: Option<Param>) -> Vec<(Param, f64)> {
        Param::APPLIED
            .into_iter()
            .filter(|param| Some(*param) != locked && self.is_enabled(*param))
            .map(|param| (param, self.value(param)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exposure_moves_by_a_tenth_and_others_by_one() {
        let mut adjustments = Adjustments::default();
        for _ in 0..3 {
            adjustments.nudge(Param::Exposure, 1, false);
            adjustments.nudge(Param::Sat, -1, false);
        }
        assert_eq!(adjustments.display(Param::Exposure), "+0.3");
        assert!((adjustments.value(Param::Exposure) - 0.3).abs() < 1e-9);
        assert_eq!(adjustments.display(Param::Sat), "-3");
    }

    #[test]
    fn angle_moves_by_a_tenth_of_a_degree_up_to_45() {
        let mut adjustments = Adjustments::default();
        assert_eq!(adjustments.display(Param::Angle), "0.0");
        adjustments.nudge(Param::Angle, 1, false);
        assert_eq!(adjustments.display(Param::Angle), "+0.1");
        adjustments.nudge(Param::Angle, -1, true);
        assert_eq!(adjustments.display(Param::Angle), "-0.9");
        for _ in 0..60 {
            adjustments.nudge(Param::Angle, 1, true);
        }
        assert_eq!(adjustments.display(Param::Angle), "+45.0");
    }

    #[test]
    fn zero_has_no_sign_and_defaults_are_zero() {
        let adjustments = Adjustments::default();
        assert_eq!(adjustments.display(Param::Exposure), "0.0");
        assert_eq!(adjustments.display(Param::Tint), "0");
    }

    #[test]
    fn big_step_jumps_ten_and_values_are_clamped() {
        let mut adjustments = Adjustments::default();
        adjustments.nudge(Param::Tint, 1, true);
        assert_eq!(adjustments.display(Param::Tint), "+10");
        for _ in 0..30 {
            adjustments.nudge(Param::Tint, 1, true);
        }
        assert_eq!(adjustments.display(Param::Tint), "+150");

        // WB mỗi bước 50K như bản cũ.
        adjustments.nudge(Param::Wb, -1, false);
        assert_eq!(adjustments.value(Param::Wb), -50.0);
        assert_eq!(adjustments.display(Param::Wb), "-50");
    }

    #[test]
    fn active_skips_disabled_and_locked_params() {
        let mut adjustments = Adjustments::default();
        adjustments.set_enabled(Param::Exposure, true);
        adjustments.set_enabled(Param::Wb, true);
        adjustments.nudge(Param::Wb, 1, false);

        let active = adjustments.active(Some(Param::Wb));
        assert_eq!(active, vec![(Param::Exposure, 0.0)]);
        assert_eq!(adjustments.active(None).len(), 2);
    }

    #[test]
    fn pending_params_keep_their_value_but_are_never_sent() {
        let mut adjustments = Adjustments::default();
        for param in Param::MIX {
            adjustments.set_enabled(param, true);
        }
        adjustments.nudge(Param::Highlight, -1, true);
        adjustments.nudge(Param::White, 1, false);
        assert_eq!(adjustments.display(Param::Highlight), "-10");
        assert_eq!(adjustments.display(Param::White), "+1");

        let sent: Vec<Param> = adjustments
            .active(None)
            .into_iter()
            .map(|(p, _)| p)
            .collect();
        assert_eq!(sent, Param::APPLIED);
        assert!(Param::APPLIED.iter().all(|param| !param.is_pending()));
        // Mỗi thông số một chỗ riêng trong `Adjustments`.
        let mut slots: Vec<usize> = Param::MIX.iter().map(|param| param.slot()).collect();
        slots.sort_unstable();
        assert_eq!(slots, (0..Param::MIX.len()).collect::<Vec<_>>());
        assert!(Param::APPLIED.iter().all(|p| Param::MIX.contains(p)));
    }
}
