//! 6 thông số bù trừ dùng chung cho Preset (C1→C1, LR→LR) và C1 → XMP Mix.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Param {
    Exposure,
    Brightness,
    Wb,
    Tint,
    Shadows,
    Sat,
}

impl Param {
    pub const ALL: [Param; 6] = [
        Param::Exposure,
        Param::Brightness,
        Param::Wb,
        Param::Tint,
        Param::Shadows,
        Param::Sat,
    ];

    /// Tên kỹ thuật, giữ nguyên ở mọi ngôn ngữ.
    pub const fn label(self) -> &'static str {
        match self {
            Param::Exposure => "Exposure",
            Param::Brightness => "Brightness",
            Param::Wb => "WB",
            Param::Tint => "Tint",
            Param::Shadows => "Shadows",
            Param::Sat => "Sat",
        }
    }

    /// Vị trí trong `Adjustments` (trùng thứ tự `ALL`).
    pub const fn slot(self) -> usize {
        self as usize
    }
}

/// Số nấc tối đa theo mỗi chiều (Exposure: 100 nấc × 0.1 = ±10.0; còn lại ±100).
/// Đây là giới hạn tạm — chỉnh lại theo thang đo thật của từng thông số.
const MAX_STEPS: i32 = 100;
/// Giữ Shift khi bấm − / + để nhảy nhiều nấc một lúc.
const BIG_STEP: i32 = 10;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Adjustment {
    enabled: bool,
    steps: i32,
}

/// Trạng thái bật/tắt + giá trị bù trừ của cả 6 thông số.
///
/// Giá trị lưu bằng "số nấc" (số nguyên) nên bước 0.1 của Exposure không bị sai số số thực.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Adjustments {
    items: [Adjustment; 6],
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
        item.steps = (item.steps + direction.signum() * unit).clamp(-MAX_STEPS, MAX_STEPS);
    }

    /// Giá trị thực: Exposure = nấc × 0.1; các thông số còn lại là số nguyên.
    pub fn value(&self, param: Param) -> f64 {
        let steps = f64::from(self.items[param.slot()].steps);
        if param == Param::Exposure {
            steps / 10.0
        } else {
            steps
        }
    }

    /// Chuỗi hiển thị: `+0.3`, `-2`, `0.0`, `0`.
    pub fn display(&self, param: Param) -> String {
        let steps = self.items[param.slot()].steps;
        match (param, steps) {
            (Param::Exposure, 0) => "0.0".to_owned(),
            (Param::Exposure, s) => format!("{:+.1}", f64::from(s) / 10.0),
            (_, 0) => "0".to_owned(),
            (_, s) => format!("{s:+}"),
        }
    }

    /// Các thông số đang bật (trừ thông số bị khoá) kèm giá trị bù trừ.
    pub fn active(&self, locked: Option<Param>) -> Vec<(Param, f64)> {
        Param::ALL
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
        assert_eq!(adjustments.display(Param::Tint), "+100");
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
}
