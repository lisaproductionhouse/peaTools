//! Thông báo hệ thống do server gửi xuống (kèm đủ 3 ngôn ngữ).

use std::time::SystemTime;

use super::Lang;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeLevel {
    Info,
    /// Server hiện chưa gửi mức độ nên chưa dùng.
    #[allow(dead_code)]
    Success,
    #[allow(dead_code)]
    Warning,
    Critical,
}

/// Một đoạn văn bản có sẵn bản dịch VI / EN / 中文.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalizedText {
    vi: String,
    en: String,
    zh: String,
}

impl LocalizedText {
    pub fn new(vi: impl Into<String>, en: impl Into<String>, zh: impl Into<String>) -> Self {
        Self {
            vi: vi.into(),
            en: en.into(),
            zh: zh.into(),
        }
    }

    pub fn get(&self, lang: Lang) -> &str {
        match lang {
            Lang::Vi => &self.vi,
            Lang::En => &self.en,
            Lang::Zh => &self.zh,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub id: u64,
    pub level: NoticeLevel,
    pub title: LocalizedText,
    /// Rỗng thì không hiện dòng nội dung.
    pub body: LocalizedText,
    /// `None` = server không gửi thời điểm đăng.
    pub published_at: Option<SystemTime>,
    /// Liên kết web kèm theo (đã kiểm tra là http/https).
    pub link: Option<String>,
}
