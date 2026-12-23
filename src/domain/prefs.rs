//! Tuỳ chọn người dùng: ngôn ngữ và giao diện Tối / Sáng.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Lang {
    En,
    #[default]
    Vi,
    Zh,
}

impl Lang {
    /// Thứ tự hiển thị trên bộ chuyển nhanh: EN | VI | 中文.
    pub const ALL: [Lang; 3] = [Lang::En, Lang::Vi, Lang::Zh];

    /// Nhãn ngắn trên nút chuyển ngôn ngữ.
    pub const fn tag(self) -> &'static str {
        match self {
            Lang::En => "EN",
            Lang::Vi => "VI",
            Lang::Zh => "中文",
        }
    }

    /// Tên ngôn ngữ viết bằng chính ngôn ngữ đó (dùng ở màn hình Cài đặt).
    pub const fn native_name(self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::Vi => "Tiếng Việt",
            Lang::Zh => "中文",
        }
    }

    /// Mã locale cho các thành phần dựng sẵn của gpui-component
    /// (bộ đó chưa có tiếng Việt nên VI dùng tạm "en").
    pub const fn component_locale(self) -> &'static str {
        match self {
            Lang::En | Lang::Vi => "en",
            Lang::Zh => "zh-CN",
        }
    }

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|lang| *lang == self).unwrap_or(0)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Appearance {
    #[default]
    Dark,
    Light,
}

impl Appearance {
    /// Thứ tự hiển thị: Tối | Sáng.
    pub const ALL: [Appearance; 2] = [Appearance::Dark, Appearance::Light];

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|a| *a == self).unwrap_or(0)
    }
}
