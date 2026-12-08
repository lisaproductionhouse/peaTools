//! Khung ứng dụng (App Shell): thanh tiêu đề + thanh điều hướng + vùng nội dung.

use gpui_kit::component::button::ButtonVariant;
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme, WindowExt, v_flex};
use gpui_kit::*;

use crate::domain::{Appearance, Lang, Screen};
use crate::i18n;
use crate::state::{AppState, StateEvent};

use super::theme;

pub struct AppShell {
    pub(super) state: Entity<AppState>,
    pub(super) current: Screen,
    pub(super) sidebar_collapsed: bool,
    pub(super) notices_open: bool,
    _subscriptions: Vec<Subscription>,
}

impl AppShell {
    pub fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        // Vẽ lại khi dữ liệu đổi.
        let observe_state = cx.observe(&state, |_, _, cx| cx.notify());

        // Hiện toast khi đồng bộ xong / thất bại.
        let toast_on_sync = cx.subscribe_in(
            &state,
            window,
            |_this, state, event: &StateEvent, window, cx| {
                let t = i18n::strings(state.read(cx).lang());
                let note = match event {
                    StateEvent::Synced => Notification::success(t.toast_synced),
                    StateEvent::SyncFailed => Notification::error(t.toast_sync_failed),
                };
                window.push_notification(note, cx);
            },
        );

        Self {
            state,
            current: Screen::default(),
            sidebar_collapsed: false,
            notices_open: true,
            _subscriptions: vec![observe_state, toast_on_sync],
        }
    }

    // ── Hành động từ giao diện ───────────────────────────────────────────

    pub(super) fn set_lang(&mut self, lang: Lang, cx: &mut Context<Self>) {
        theme::apply_language(lang);
        self.state.update(cx, |state, cx| state.set_lang(lang, cx));
    }

    pub(super) fn set_appearance(
        &mut self,
        appearance: Appearance,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        theme::apply_appearance(appearance, Some(window), cx);
        self.state
            .update(cx, |state, cx| state.set_appearance(appearance, cx));
    }

    pub(super) fn select_screen(&mut self, screen: Screen, cx: &mut Context<Self>) {
        self.current = screen;
        cx.notify();
    }

    pub(super) fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.sidebar_collapsed = !self.sidebar_collapsed;
        cx.notify();
    }

    pub(super) fn toggle_notices(&mut self, cx: &mut Context<Self>) {
        self.notices_open = !self.notices_open;
        cx.notify();
    }

    pub(super) fn refresh(&mut self, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| state.refresh(cx));
    }

    pub(super) fn dismiss_notice(&mut self, id: u64, cx: &mut Context<Self>) {
        self.state
            .update(cx, |state, cx| state.dismiss_notice(id, cx));
    }

    pub(super) fn sign_in(&mut self, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| state.sign_in(cx));
    }

    /// Hộp thoại xác nhận trước khi đăng xuất.
    pub(super) fn confirm_sign_out(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = self.state.clone();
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
}

impl Render for AppShell {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let signed_in = self.state.read(cx).session().is_signed_in();

        let body = if signed_in {
            self.render_workspace(cx)
        } else {
            self.render_signed_out(cx)
        };

        v_flex()
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(self.render_title_bar(cx))
            .child(body)
    }
}
