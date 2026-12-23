//! Màn hình chưa đăng nhập: form email / mật khẩu nối với máy chủ PeaTools.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::Input;
use gpui_kit::component::{ActiveTheme, Sizable, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::i18n::{self, Strings};
use crate::services::LoginError;
use crate::state::LoginStatus;

use super::brand::logo_tile;
use super::shell::AppShell;

/// Bề rộng cột form đăng nhập.
const FORM_WIDTH: Pixels = px(320.);

impl AppShell {
    pub(super) fn render_signed_out(&self, cx: &Context<Self>) -> AnyElement {
        let (lang, status) = {
            let state = self.state.read(cx);
            (state.lang(), state.login_status().clone())
        };
        let t = i18n::strings(lang);
        let theme = cx.theme();
        let busy = matches!(status, LoginStatus::Busy { .. });
        let can_retry = matches!(
            status,
            LoginStatus::Failed {
                error: LoginError::Network,
                auto: true
            }
        );
        let message = match &status {
            LoginStatus::Idle => None,
            LoginStatus::Busy { auto: true } => Some((t.login_auto.to_string(), false)),
            LoginStatus::Busy { auto: false } => None,
            LoginStatus::Failed { error, .. } => Some((login_error_text(error, t), true)),
        };

        v_flex()
            .flex_1()
            .w_full()
            .items_center()
            .justify_center()
            .gap_3()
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
                    .text_color(theme.muted_foreground)
                    .child(t.signed_out_body),
            )
            .child(
                v_flex()
                    .w(FORM_WIDTH)
                    .gap_2()
                    .pt_2()
                    .child(Input::new(&self.login_email).disabled(busy))
                    .child(
                        Input::new(&self.login_password)
                            .mask_toggle()
                            .disabled(busy),
                    )
                    .child(
                        h_flex()
                            .justify_between()
                            .items_center()
                            .child(
                                Checkbox::new("login-remember")
                                    .label(t.login_remember)
                                    .checked(self.login_remember)
                                    .on_click(cx.listener(|this, checked: &bool, _, cx| {
                                        this.login_remember = *checked;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("register")
                                    .link()
                                    .small()
                                    .icon(Lucide::ExternalLink)
                                    .label(t.login_register)
                                    .on_click(|_, _, cx| {
                                        cx.open_url(peatools_core::consts::ACCOUNT_URL)
                                    }),
                            ),
                    )
                    .child(
                        Button::new("sign-in")
                            .primary()
                            .large()
                            .w_full()
                            .label(t.signed_out_cta)
                            .loading(busy)
                            .on_click(cx.listener(|this, _, _, cx| this.submit_login(cx))),
                    )
                    .when(can_retry, |this| {
                        this.child(
                            Button::new("retry-login")
                                .outline()
                                .w_full()
                                .icon(Lucide::RefreshCw)
                                .label(t.login_retry)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |state, cx| state.resume_login(cx));
                                })),
                        )
                    })
                    .when_some(message, |this, (text, is_error)| {
                        this.child(
                            div()
                                .w_full()
                                .text_center()
                                .text_sm()
                                .text_color(if is_error {
                                    theme.danger
                                } else {
                                    theme.muted_foreground
                                })
                                .child(text),
                        )
                    }),
            )
            .into_any_element()
    }
}

/// Ưu tiên lời nhắn của server; không có thì dùng câu mặc định như bản cũ.
fn login_error_text(error: &LoginError, t: &'static Strings) -> String {
    match error {
        LoginError::MissingInput => t.login_missing.to_string(),
        LoginError::Rejected(Some(message)) if !message.trim().is_empty() => message.clone(),
        LoginError::Rejected(_) => t.login_rejected.to_string(),
        LoginError::Network => t.err_network.to_string(),
    }
}
