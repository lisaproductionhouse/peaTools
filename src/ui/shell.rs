//! Khung ứng dụng (App Shell): thanh tiêu đề + thanh điều hướng + vùng nội dung.

use std::sync::Arc;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme, WindowExt, v_flex};
use gpui_kit::*;

use crate::domain::{Appearance, Lang, Screen};
use crate::i18n;
use crate::services::Processor;
use crate::state::{AppState, StateEvent};

use super::actions;
use super::notices::NoticePanel;
use super::views::{
    C1XmpMixView, CapacityView, CleanupView, FilesView, ListView, NleConvertView, PresetView,
    SettingsView,
};

pub struct AppShell {
    pub(super) state: Entity<AppState>,
    pub(super) current: Screen,
    pub(super) sidebar_collapsed: bool,
    pub(super) notices_open: bool,
    // Form đăng nhập (hiện khi chưa đăng nhập).
    pub(super) login_email: Entity<InputState>,
    pub(super) login_password: Entity<InputState>,
    pub(super) login_remember: bool,
    // Các màn hình chức năng — mỗi màn hình tự giữ state của nó.
    pub(super) nle_view: Entity<NleConvertView>,
    pub(super) preset_view: Entity<PresetView>,
    pub(super) mix_view: Entity<C1XmpMixView>,
    pub(super) list_view: Entity<ListView>,
    pub(super) files_view: Entity<FilesView>,
    pub(super) cleanup_view: Entity<CleanupView>,
    pub(super) capacity_view: Entity<CapacityView>,
    pub(super) settings_view: Entity<SettingsView>,
    /// Nội dung bảng thông báo (hiện trong popover của chuông).
    pub(super) notice_panel: Entity<NoticePanel>,
    _subscriptions: Vec<Subscription>,
}

impl AppShell {
    pub fn new(
        state: Entity<AppState>,
        processor: Arc<dyn Processor>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        // Vẽ lại khi dữ liệu đổi.
        let observe_state = cx.observe(&state, |_, _, cx| cx.notify());

        // Toast / hộp thoại theo sự kiện của AppState.
        let on_state_event = cx.subscribe_in(
            &state,
            window,
            |_this, state, event: &StateEvent, window, cx| {
                let t = i18n::strings(state.read(cx).lang());
                let note = match event {
                    StateEvent::Synced => Notification::success(t.toast_synced),
                    StateEvent::SyncFailed => Notification::error(t.toast_sync_failed),
                    StateEvent::SessionExpired => Notification::warning(t.toast_session_expired),
                    StateEvent::AutostartFailed(message) => {
                        Notification::error(format!("{}: {message}", t.toast_autostart_failed))
                    }
                    StateEvent::UpdateRequired { url } => {
                        actions::show_update_dialog(url.clone(), t, window, cx);
                        return;
                    }
                };
                window.push_notification(note, cx);
            },
        );

        let saved_email = state.read(cx).saved_email().to_string();
        let t = i18n::strings(state.read(cx).lang());
        let login_email = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(t.login_email_placeholder)
                .default_value(saved_email.clone())
        });
        let login_password = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(t.login_password_placeholder)
                .masked(true)
        });
        // Enter trong ô email / mật khẩu = bấm Đăng nhập.
        let submit_on_enter = [&login_email, &login_password].map(|input| {
            cx.subscribe_in(input, window, |this, _, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.submit_login(cx);
                }
            })
        });
        // Đã đăng nhập thì không giữ mật khẩu lại trong ô nhập; đổi ngôn ngữ thì đổi chữ gợi ý.
        let sync_login_form = cx.observe_in(&state, window, |this, state, window, cx| {
            let t = i18n::strings(state.read(cx).lang());
            let signed_in = state.read(cx).session().is_signed_in();
            this.login_email.update(cx, |input, cx| {
                input.set_placeholder(t.login_email_placeholder, window, cx)
            });
            this.login_password.update(cx, |input, cx| {
                input.set_placeholder(t.login_password_placeholder, window, cx);
                if signed_in && !input.value().is_empty() {
                    input.set_value("", window, cx);
                }
            });
        });
        // Mặc định ghi nhớ như lần trước (đã có email nhớ thì tick sẵn).
        let login_remember = !saved_email.is_empty();

        let nle_view =
            cx.new(|cx| NleConvertView::new(state.clone(), processor.clone(), window, cx));
        let preset_view = cx.new(|cx| PresetView::new(state.clone(), processor.clone(), cx));
        // Giá ở đầu trang đổi theo chế độ Preset đang chọn.
        let observe_preset = cx.observe(&preset_view, |_, _, cx| cx.notify());
        let mix_view = cx.new(|cx| C1XmpMixView::new(state.clone(), processor.clone(), cx));
        let list_view = cx.new(|cx| ListView::new(state.clone(), processor.clone(), window, cx));
        let files_view = cx.new(|cx| FilesView::new(state.clone(), processor.clone(), window, cx));
        let cleanup_view = cx.new(|cx| CleanupView::new(state.clone(), processor.clone(), cx));
        let capacity_view = cx.new(|cx| CapacityView::new(state.clone(), processor, window, cx));
        let settings_view = cx.new(|cx| SettingsView::new(state.clone(), cx));
        let notice_panel = cx.new(|cx| NoticePanel::new(state.clone(), cx));

        Self {
            state,
            current: Screen::default(),
            sidebar_collapsed: false,
            notices_open: false,
            login_email,
            login_password,
            login_remember,
            nle_view,
            preset_view,
            mix_view,
            list_view,
            files_view,
            cleanup_view,
            capacity_view,
            settings_view,
            notice_panel,
            _subscriptions: {
                let mut subscriptions = vec![
                    observe_state,
                    on_state_event,
                    sync_login_form,
                    observe_preset,
                ];
                subscriptions.extend(submit_on_enter);
                subscriptions
            },
        }
    }

    // ── Hành động từ giao diện ───────────────────────────────────────────

    pub(super) fn set_lang(&mut self, lang: Lang, cx: &mut Context<Self>) {
        actions::change_lang(&self.state, lang, cx);
    }

    pub(super) fn set_appearance(
        &mut self,
        appearance: Appearance,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        actions::change_appearance(&self.state, appearance, window, cx);
    }

    pub(super) fn select_screen(&mut self, screen: Screen, cx: &mut Context<Self>) {
        self.current = screen;
        cx.notify();
    }

    pub(super) fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.sidebar_collapsed = !self.sidebar_collapsed;
        cx.notify();
    }

    /// Mở / đóng bảng thông báo. Đóng bảng = coi như đã đọc hết → chuông hết số.
    pub(super) fn set_notices_open(&mut self, open: bool, cx: &mut Context<Self>) {
        if self.notices_open == open {
            return;
        }
        self.notices_open = open;
        if !open {
            self.state.update(cx, |state, cx| state.mark_all_read(cx));
        }
        cx.notify();
    }

    /// Gửi email / mật khẩu đang nhập.
    pub(super) fn submit_login(&mut self, cx: &mut Context<Self>) {
        let email = self.login_email.read(cx).value().to_string();
        let password = self.login_password.read(cx).value().to_string();
        let remember = self.login_remember;
        self.state
            .update(cx, |state, cx| state.login(email, password, remember, cx));
    }

    /// Hộp thoại xác nhận trước khi đăng xuất.
    pub(super) fn confirm_sign_out(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        actions::confirm_sign_out(&self.state, window, cx);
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
