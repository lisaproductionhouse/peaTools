//! Màn đăng nhập (khi chưa đăng nhập) và màn bắt cập nhật.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputContentType, InputEvent, InputState};
use gpui_kit::component::{ActiveTheme, Sizable, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use peamark_core::consts::ACCOUNT_URL;

use crate::i18n::{self, Strings, fill};
use crate::services::LoginError;
use crate::state::AppState;

use super::brand::logo_tile;

pub struct LoginView {
    state: Entity<AppState>,
    email: Entity<InputState>,
    password: Entity<InputState>,
    remember: bool,
    _subscriptions: Vec<Subscription>,
}

impl LoginView {
    pub fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let saved_email = state.read(cx).saved_email();
        let email = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("email@example.com")
                .default_value(saved_email)
        });
        let password = cx.new(|cx| InputState::new(window, cx).masked(true));
        let submit_on_enter = |this: &mut Self, event: &InputEvent, cx: &mut Context<Self>| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.submit(cx);
            }
        };
        let subscriptions = vec![
            cx.observe(&state, |_, _, cx| cx.notify()),
            cx.subscribe(&email, move |this, _, event, cx| {
                submit_on_enter(this, event, cx)
            }),
            cx.subscribe(&password, move |this, _, event, cx| {
                submit_on_enter(this, event, cx)
            }),
        ];
        Self {
            state,
            email,
            password,
            remember: true,
            _subscriptions: subscriptions,
        }
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        let email = self.email.read(cx).value().to_string();
        let password = self.password.read(cx).value().to_string();
        let remember = self.remember;
        self.state
            .update(cx, |state, cx| state.sign_in(email, password, remember, cx));
    }
}

fn error_message(error: &LoginError, t: &'static Strings) -> String {
    match error {
        LoginError::Missing => t.login_missing.to_owned(),
        LoginError::Rejected(Some(message)) => message.clone(),
        LoginError::Rejected(None) | LoginError::BadResponse => t.login_failed.to_owned(),
        LoginError::Connection(error) => fill(t.login_connection, &[("e", error.clone())]),
    }
}

fn field(label: &'static str, input: Input) -> Div {
    v_flex()
        .w_full()
        .gap_1()
        .child(div().text_sm().font_weight(FontWeight::MEDIUM).child(label))
        .child(input)
}

impl Render for LoginView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (lang, busy, error) = {
            let state = self.state.read(cx);
            (
                state.lang(),
                state.is_syncing(),
                state.login_error().cloned(),
            )
        };
        let t = i18n::strings(lang);

        v_flex()
            .flex_1()
            .w_full()
            .items_center()
            .justify_center()
            .gap_3()
            .child(logo_tile(px(56.), cx))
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
                v_flex()
                    .w(px(320.))
                    .gap_3()
                    .child(field(
                        t.login_email,
                        Input::new(&self.email).content_type(InputContentType::EmailAddress),
                    ))
                    .child(field(
                        t.login_password,
                        Input::new(&self.password)
                            .content_type(InputContentType::Password)
                            .mask_toggle(),
                    ))
                    .child(
                        Checkbox::new("remember")
                            .label(t.login_remember)
                            .checked(self.remember)
                            .on_click(cx.listener(|this, checked: &bool, _, cx| {
                                this.remember = *checked;
                                cx.notify();
                            })),
                    )
                    .when_some(error, |this, error| {
                        this.child(
                            div()
                                .text_sm()
                                .text_color(cx.theme().danger)
                                .child(error_message(&error, t)),
                        )
                    })
                    .child(
                        h_flex()
                            .w_full()
                            .gap_2()
                            .child(
                                Button::new("sign-in")
                                    .primary()
                                    .flex_1()
                                    .label(t.signed_out_cta)
                                    .loading(busy)
                                    .on_click(cx.listener(|this, _, _, cx| this.submit(cx))),
                            )
                            .child(
                                Button::new("register")
                                    .outline()
                                    .label(t.login_register)
                                    .on_click(|_, _, cx| cx.open_url(ACCOUNT_URL)),
                            ),
                    ),
            )
    }
}

/// Màn khoá khi máy chủ yêu cầu bản mới.
pub fn update_screen(url: String, t: &'static Strings, cx: &App) -> AnyElement {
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
                .child(t.update_title),
        )
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(t.update_body),
        )
        .child(
            Button::new("update")
                .primary()
                .large()
                .icon(Lucide::Download)
                .label(t.update_cta)
                .on_click(move |_, _, cx| cx.open_url(&url)),
        )
        .into_any_element()
}
