//! Cầu nối giữa tuỳ chọn người dùng và theme / locale của gpui-component.

use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::{App, Window};

use crate::domain::{Appearance, Lang};

/// Áp dụng giao diện Tối / Sáng cho toàn ứng dụng.
pub fn apply_appearance(appearance: Appearance, window: Option<&mut Window>, cx: &mut App) {
    let mode = match appearance {
        Appearance::Dark => ThemeMode::Dark,
        Appearance::Light => ThemeMode::Light,
    };
    Theme::change(mode, window, cx);
}

/// Đồng bộ ngôn ngữ cho các thành phần dựng sẵn của gpui-component.
pub fn apply_language(lang: Lang) {
    gpui_kit::component::set_locale(lang.component_locale());
}
