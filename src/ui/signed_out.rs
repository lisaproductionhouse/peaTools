//! Màn hình "đã đăng xuất" (mock): nút đăng nhập lại để thử luồng dữ liệu.

use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::{ActiveTheme, Sizable, v_flex};
use gpui_kit::*;

use crate::i18n;

use super::brand::logo_tile;
use super::shell::AppShell;

impl AppShell {
    pub(super) fn render_signed_out(&self, cx: &Context<Self>) -> AnyElement {
        let (lang, syncing) = {
            let state = self.state.read(cx);
            (state.lang(), state.is_syncing())
        };
        let t = i18n::strings(lang);

        v_flex()
            .flex_1()
            .w_full()
            .items_center()
            .justify_center()
            .gap_4()
            .child(logo_tile(px(64.), cx))
            .child(
                div()
                    .text_2xl()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(t.signed_out_title),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(t.signed_out_body),
            )
            .child(
                Button::new("sign-in")
                    .primary()
                    .large()
                    .label(t.signed_out_cta)
                    .loading(syncing)
                    .on_click(cx.listener(|this, _, _, cx| this.sign_in(cx))),
            )
            .into_any_element()
    }
}
