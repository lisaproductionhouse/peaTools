//! Thông báo hệ thống do server gửi xuống (kèm đủ 3 ngôn ngữ).

use std::time::SystemTime;

use super::Lang;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeLevel {
    Info,
    #[allow(dead_code)]
    Success,
    Warning,
    /// Chưa có thông báo mock nào dùng mức này; server thật sẽ dùng.
    #[allow(dead_code)]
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
    pub body: LocalizedText,
    /// Địa chỉ mở khi bấm (rỗng nếu không có).
    pub link: String,
    pub published_at: SystemTime,
}
