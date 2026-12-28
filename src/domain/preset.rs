//! Chế độ và phạm vi xử lý của màn hình Preset.

use peamark_core::tools::convert::{C1Mode, LR_PRESET_EXTS};

use super::Param;

/// Xử lý đúng một file hay mọi file trong một thư mục.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PresetScope {
    #[default]
    Single,
    Batch,
}

impl PresetScope {
    pub const ALL: [PresetScope; 2] = [PresetScope::Single, PresetScope::Batch];

    pub fn index(self) -> usize {
        Self::ALL
            .iter()
            .position(|scope| *scope == self)
            .unwrap_or(0)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PresetMode {
    /// Lightroom/Photoshop → Capture One.
    #[default]
    LrToC1,
    /// Chỉnh bù trừ trực tiếp style `.costyle`.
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

    /// Tên file có đúng loại preset của chế độ này không (cùng quy tắc với lúc quét thư mục).
    pub fn accepts(self, file_name: &str) -> bool {
        let name = file_name.to_lowercase();
        match self {
            PresetMode::LrToC1 => LR_PRESET_EXTS.iter().any(|ext| name.ends_with(ext)),
            PresetMode::C1ToC1 => name.ends_with(C1Mode::C1ToC1.source_ext()),
            PresetMode::LrToLr => name.ends_with(C1Mode::LrToLr.source_ext()),
        }
    }

    /// Thông số không áp dụng được ở chế độ này (tự động khoá).
    pub const fn locked_param(self) -> Option<Param> {
        match self {
            PresetMode::LrToC1 => None,
            PresetMode::C1ToC1 => Some(Param::Wb),
            PresetMode::LrToLr => Some(Param::Brightness),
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
    fn each_mode_accepts_only_its_own_preset_files() {
        let names = ["a.xmp", "b.LrTemplate", "c.CoStyle", "d.cos"];
        let accepted = |mode: PresetMode| names.map(|name| mode.accepts(name));
        assert_eq!(accepted(PresetMode::LrToC1), [true, true, false, false]);
        assert_eq!(accepted(PresetMode::C1ToC1), [false, false, true, false]);
        assert_eq!(accepted(PresetMode::LrToLr), [true, false, false, false]);
    }

    #[test]
    fn locks_wb_for_c1_and_brightness_for_lr() {
        assert_eq!(PresetMode::LrToC1.locked_param(), None);
        assert_eq!(PresetMode::C1ToC1.locked_param(), Some(Param::Wb));
        assert_eq!(PresetMode::LrToLr.locked_param(), Some(Param::Brightness));
    }
}
