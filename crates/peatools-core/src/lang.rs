//! Ngôn ngữ người dùng chọn, theo mã lưu trong config và gửi lên server.

/// VI / EN / CN. Chuỗi giao diện nằm ở crate giao diện; ở đây chỉ cần mã ngôn ngữ.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Lang {
    #[default]
    Vi,
    En,
    Cn,
}

impl Lang {
    /// Mã lưu trong config và gửi lên server (`lang`): "VI" / "EN" / "CN".
    pub fn code(self) -> &'static str {
        match self {
            Lang::Vi => "VI",
            Lang::En => "EN",
            Lang::Cn => "CN",
        }
    }

    /// Mã lạ thì về tiếng Việt (như `lang_map.get(self.lang, "Tiếng Việt")` bên Python).
    pub fn from_code(s: &str) -> Lang {
        match s {
            "EN" => Lang::En,
            "CN" => Lang::Cn,
            _ => Lang::Vi,
        }
    }
}
