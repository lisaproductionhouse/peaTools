//! 8 màn hình chức năng của PeaTools.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Screen {
    #[default]
    NleConvert,
    Preset,
    C1XmpMix,
    List,
    Files,
    Cleanup,
    Storage,
    Settings,
}

impl Screen {
    /// Thứ tự hiển thị trên thanh điều hướng.
    pub const ALL: [Screen; 8] = [
        Screen::NleConvert,
        Screen::Preset,
        Screen::C1XmpMix,
        Screen::List,
        Screen::Files,
        Screen::Cleanup,
        Screen::Storage,
        Screen::Settings,
    ];

    /// Màn hình cấu hình hệ thống (Cài đặt) không tính phí nên không hiện badge chi phí.
    pub const fn shows_cost(self) -> bool {
        !matches!(self, Screen::Settings)
    }
}
