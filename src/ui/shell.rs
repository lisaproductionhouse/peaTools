//! Khung ứng dụng (App Shell): thanh tiêu đề + thanh điều hướng + vùng nội dung.

use std::sync::Arc;

use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme, WindowExt, v_flex};
use gpui_kit::*;

use crate::domain::{Appearance, Lang, Screen};
use crate::i18n;
use crate::services::Processor;
use crate::state::{AppState, StateEvent};

use super::actions;
use super::notices::NoticePanel;
use super::signed_out::{LoginView, update_screen};
use super::views::{
    C1XmpMixView, CapacityView, CleanupView, FilesView, ListView, NleConvertView, PresetView,
    SettingsView,
};

pub struct AppShell {
    pub(super) state: Entity<AppState>,
    pub(super) current: Screen,
    pub(super) sidebar_collapsed: bool,
    pub(super) notices_open: bool,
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
    login_view: Entity<LoginView>,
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

        let nle_view =
            cx.new(|cx| NleConvertView::new(state.clone(), processor.clone(), window, cx));
        let preset_view = cx.new(|cx| PresetView::new(state.clone(), processor.clone(), cx));
        let mix_view = cx.new(|cx| C1XmpMixView::new(state.clone(), processor.clone(), cx));
        let list_view = cx.new(|cx| ListView::new(state.clone(), processor.clone(), window, cx));
        let files_view = cx.new(|cx| FilesView::new(state.clone(), processor.clone(), window, cx));
        let cleanup_view = cx.new(|cx| CleanupView::new(state.clone(), processor.clone(), cx));
        let capacity_view = cx.new(|cx| CapacityView::new(state.clone(), processor, window, cx));
        let settings_view = cx.new(|cx| SettingsView::new(state.clone(), cx));
        let notice_panel = cx.new(|cx| NoticePanel::new(state.clone(), cx));
        let login_view = cx.new(|cx| LoginView::new(state.clone(), window, cx));

        Self {
            state,
            current: Screen::default(),
            sidebar_collapsed: false,
            notices_open: false,
            nle_view,
            preset_view,
            mix_view,
            list_view,
            files_view,
            cleanup_view,
            capacity_view,
            settings_view,
            notice_panel,
            login_view,
            _subscriptions: vec![observe_state, toast_on_sync],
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

    /// Hộp thoại xác nhận trước khi đăng xuất.
    pub(super) fn confirm_sign_out(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        actions::confirm_sign_out(&self.state, window, cx);
    }
}

impl Render for AppShell {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state.read(cx);
        let (lang, signed_in, update_url) = (
            state.lang(),
            state.session().is_signed_in(),
            state.update_url().map(str::to_owned),
        );

        let body = if let Some(url) = update_url {
            update_screen(url, i18n::strings(lang), cx)
        } else if signed_in {
            self.render_workspace(cx)
        } else {
            self.login_view.clone().into_any_element()
        };

        v_flex()
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(self.render_title_bar(cx))
            .child(body)
    }
}
