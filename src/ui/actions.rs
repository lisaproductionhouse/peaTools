//! Hành động dùng chung của giao diện (thanh tiêu đề, sidebar và màn hình Cài đặt
//! đều gọi cùng một nơi, nên không bao giờ lệch nhau).

use gpui_kit::component::WindowExt;
use gpui_kit::component::button::ButtonVariant;
use gpui_kit::*;

use crate::domain::{Appearance, Lang};
use crate::i18n::{self, Strings};
use crate::state::AppState;

use super::theme;

pub fn change_lang(state: &Entity<AppState>, lang: Lang, cx: &mut App) {
    theme::apply_language(lang);
    state.update(cx, |state, cx| state.set_lang(lang, cx));
}

pub fn change_appearance(
    state: &Entity<AppState>,
    appearance: Appearance,
    window: &mut Window,
    cx: &mut App,
) {
    theme::apply_appearance(appearance, Some(window), cx);
    state.update(cx, |state, cx| state.set_appearance(appearance, cx));
}

/// Hộp thoại xác nhận trước khi đăng xuất.
pub fn confirm_sign_out(state: &Entity<AppState>, window: &mut Window, cx: &mut App) {
    let state = state.clone();
    let t = i18n::strings(state.read(cx).lang());

    window.open_alert_dialog(cx, move |alert, _window, _cx| {
        let state = state.clone();
        alert
            .title(t.logout_title)
            .description(t.logout_body)
            .confirm()
            .ok_text(t.logout)
            .ok_variant(ButtonVariant::Danger)
            .cancel_text(t.cancel)
            .on_ok(move |_, _window, cx| {
                state.update(cx, |state, cx| state.sign_out(cx));
                true
            })
    });
}

/// Server báo có bản mới: các chức năng bị khoá, mời tải về.
pub fn show_update_dialog(url: String, t: &'static Strings, window: &mut Window, cx: &mut App) {
    window.open_alert_dialog(cx, move |alert, _window, _cx| {
        let url = url.clone();
        alert
            .title(t.update_title)
            .description(t.update_body)
            .confirm()
            .ok_text(t.update_download)
            .cancel_text(t.update_later)
            .on_ok(move |_, _window, cx| {
                cx.open_url(&url);
                true
            })
    });
}
