//! Chế độ của màn hình Preset.

use super::Param;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PresetMode {
    /// Lightroom/Photoshop → Capture One.
    #[default]
    LrToC1,
    /// Chỉnh bù trừ trực tiếp file `.cos`.
    C1ToC1,
    /// Chỉnh bù trừ trực tiếp file `.xmp`.
    LrToLr,
}

impl PresetMode {
    pub const ALL: [PresetMode; 3] = [PresetMode::LrToC1, PresetMode::C1ToC1, PresetMode::LrToLr];

    pub const fn label(self) -> &'static str {
        match self {
            PresetMode::LrToC1 => "LR → C1",
            PresetMode::C1ToC1 => "C1 → C1",
            PresetMode::LrToLr => "LR → LR",
        }
    }

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|mode| *mode == self).unwrap_or(0)
    }

    /// Chỉ hai chế độ chỉnh trực tiếp mới có bảng thông số bù trừ.
    pub const fn has_offsets(self) -> bool {
        !matches!(self, PresetMode::LrToC1)
    }

    /// Thông số không áp dụng được ở chế độ này (tự động khoá).
    pub const fn locked_params(self) -> &'static [Param] {
        match self {
            PresetMode::LrToC1 => &[],
            // File `.cos` không bao giờ bị sửa White Balance (cả nhiệt độ màu lẫn tint).
            PresetMode::C1ToC1 => &[Param::Wb, Param::Tint],
            PresetMode::LrToLr => &[Param::Brightness],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets_table_only_in_direct_edit_modes() {
        assert!(!PresetMode::LrToC1.has_offsets());
        assert!(PresetMode::C1ToC1.has_offsets());
        assert!(PresetMode::LrToLr.has_offsets());
    }

    #[test]
    fn locks_wb_for_c1_and_brightness_for_lr() {
        assert!(PresetMode::LrToC1.locked_params().is_empty());
        assert_eq!(PresetMode::C1ToC1.locked_params(), [Param::Wb, Param::Tint]);
        assert_eq!(PresetMode::LrToLr.locked_params(), [Param::Brightness]);
    }
}
