//! 6 thông số bù trừ dùng chung cho Preset (C1→C1, LR→LR) và C1 → XMP Mix.

use peatools_core::tools::convert::{self, Stepper};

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

    /// Bước và khoảng của thông số theo thang đo thật (bản cũ). WB là nhiệt độ màu Kelvin.
    fn scale(self) -> Stepper {
        match self {
            Param::Exposure => convert::STEP_EXPOSURE,
            Param::Brightness => convert::STEP_BRIGHTNESS,
            Param::Wb => convert::STEP_TEMP,
            Param::Tint => convert::STEP_TINT,
            Param::Shadows => convert::STEP_SHADOWS,
            Param::Sat => convert::STEP_SATURATION,
        }
    }

    /// Số nấc tối đa theo mỗi chiều.
    fn max_steps(self) -> i32 {
        (self.scale().max / self.scale().step).round() as i32
    }
}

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
        item.steps =
            (item.steps + direction.signum() * unit).clamp(-param.max_steps(), param.max_steps());
    }

    /// Giá trị thực = số nấc × bước (làm tròn 2 số lẻ để không sinh `0.30000000000000004`).
    pub fn value(&self, param: Param) -> f64 {
        let steps = f64::from(self.items[param.slot()].steps);
        (steps * param.scale().step * 100.0).round() / 100.0
    }

    /// Chuỗi hiển thị: `+0.3`, `-2`, `0.0`, `0`.
    pub fn display(&self, param: Param) -> String {
        let value = self.value(param);
        match param {
            Param::Exposure if value == 0.0 => "0.0".to_owned(),
            Param::Exposure => format!("{value:+.1}"),
            _ if value == 0.0 => "0".to_owned(),
            _ => format!("{value:+}"),
        }
    }

    /// Các thông số đang bật (trừ thông số bị khoá) kèm giá trị bù trừ.
    pub fn active(&self, locked: &[Param]) -> Vec<(Param, f64)> {
        Param::ALL
            .into_iter()
            .filter(|param| !locked.contains(param) && self.is_enabled(*param))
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
        assert_eq!(adjustments.display(Param::Tint), "+150");
    }

    #[test]
    fn scales_follow_the_real_sliders() {
        let mut adjustments = Adjustments::default();
        // WB là nhiệt độ màu: mỗi nấc 50 K.
        adjustments.nudge(Param::Wb, 1, false);
        assert_eq!(adjustments.display(Param::Wb), "+50");
        for _ in 0..100 {
            adjustments.nudge(Param::Exposure, -1, true);
            adjustments.nudge(Param::Brightness, 1, true);
        }
        assert_eq!(adjustments.display(Param::Exposure), "-5.0");
        assert_eq!(adjustments.display(Param::Brightness), "+50");
    }

    #[test]
    fn active_skips_disabled_and_locked_params() {
        let mut adjustments = Adjustments::default();
        adjustments.set_enabled(Param::Exposure, true);
        adjustments.set_enabled(Param::Wb, true);
        adjustments.nudge(Param::Wb, 1, false);

        let active = adjustments.active(&[Param::Wb]);
        assert_eq!(active, vec![(Param::Exposure, 0.0)]);
        assert_eq!(adjustments.active(&[]).len(), 2);
    }
}
