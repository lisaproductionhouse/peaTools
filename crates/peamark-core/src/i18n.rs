//! Ngôn ngữ lưu trong `peamark_config.json` và gửi lên máy chủ (`lang`). Chữ giao diện nằm ở app.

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

    /// Mã lạ thì về tiếng Việt (như `lang_map.get(self.lang, "Tiếng Việt")`).
    pub fn from_code(s: &str) -> Lang {
        match s {
            "EN" => Lang::En,
            "CN" => Lang::Cn,
            _ => Lang::Vi,
        }
    }
}
