//! `AppState` — nguồn dữ liệu duy nhất mà giao diện đọc (ngôn ngữ, giao diện,
//! phiên đăng nhập, bảng giá, thông báo). Dữ liệu đến từ `Backend`.

use std::collections::HashSet;
use std::sync::Arc;

use gpui_kit::*;

use crate::domain::{Appearance, Cost, Lang, Notice, Pricing, Screen, Session};
use crate::services::{Backend, Snapshot};

/// Sự kiện `AppState` phát ra để giao diện hiện toast.
pub enum StateEvent {
    Synced,
    SyncFailed,
}

pub struct AppState {
    backend: Arc<dyn Backend>,
    lang: Lang,
    appearance: Appearance,
    session: Session,
    pricing: Pricing,
    notices: Vec<Notice>,
    dismissed: HashSet<u64>,
    read: HashSet<u64>,
    syncing: bool,
    autostart: bool,
    minimize_to_tray: bool,
}

impl EventEmitter<StateEvent> for AppState {}

impl AppState {
    pub fn new(backend: Arc<dyn Backend>) -> Self {
        let mut state = Self {
            backend,
            lang: Lang::default(),
            appearance: Appearance::default(),
            session: Session::SignedOut,
            pricing: Pricing::default(),
            notices: Vec::new(),
            dismissed: HashSet::new(),
            read: HashSet::new(),
            syncing: false,
            autostart: false,
            minimize_to_tray: false,
        };
        // Lần tải đầu chạy đồng bộ (mock trả về ngay).
        // TODO(phần sau): chuyển sang bất đồng bộ khi nối server thật.
        if let Ok(snapshot) = state.backend.fetch_snapshot() {
            state.apply_snapshot(snapshot, true);
        }
        state
    }

    // ── Đọc ──────────────────────────────────────────────────────────────

    pub fn lang(&self) -> Lang {
        self.lang
    }

    pub fn appearance(&self) -> Appearance {
        self.appearance
    }

    pub fn session(&self) -> &Session {
        &self.session
    }

    pub fn cost_of(&self, screen: Screen) -> Cost {
        self.pricing.cost_of(screen)
    }

    pub fn is_syncing(&self) -> bool {
        self.syncing
    }

    /// Tuỳ chọn "Khởi động cùng Windows" (mới lưu trong ứng dụng).
    pub fn autostart(&self) -> bool {
        self.autostart
    }

    /// Tuỳ chọn "Thu nhỏ xuống Traybar khi bấm tắt" (mới lưu trong ứng dụng).
    pub fn minimize_to_tray(&self) -> bool {
        self.minimize_to_tray
    }

    /// Thông báo chưa bị người dùng ẩn, mới nhất trước.
    pub fn visible_notices(&self) -> Vec<Notice> {
        self.notices
            .iter()
            .filter(|notice| !self.dismissed.contains(&notice.id))
            .cloned()
            .collect()
    }

    /// Số thông báo chưa ẩn và chưa đọc (hiện trên chuông).
    pub fn unread_count(&self) -> usize {
        self.notices
            .iter()
            .filter(|notice| {
                !self.dismissed.contains(&notice.id) && !self.read.contains(&notice.id)
            })
            .count()
    }

    pub fn is_read(&self, id: u64) -> bool {
        self.read.contains(&id)
    }

    // ── Ghi ──────────────────────────────────────────────────────────────

    pub fn set_lang(&mut self, lang: Lang, cx: &mut Context<Self>) {
        if self.lang != lang {
            self.lang = lang;
            cx.notify();
        }
    }

    pub fn set_appearance(&mut self, appearance: Appearance, cx: &mut Context<Self>) {
        if self.appearance != appearance {
            self.appearance = appearance;
            cx.notify();
        }
    }

    // TODO(nối logic thật): ghi khoá Run trong registry Windows.
    pub fn set_autostart(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if self.autostart != enabled {
            self.autostart = enabled;
            cx.notify();
        }
    }

    // TODO(nối logic thật): cần tray icon + chặn sự kiện đóng cửa sổ.
    pub fn set_minimize_to_tray(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if self.minimize_to_tray != enabled {
            self.minimize_to_tray = enabled;
            cx.notify();
        }
    }

    /// Đánh dấu mọi thông báo hiện có là đã đọc (gọi khi đóng bảng thông báo).
    pub fn mark_all_read(&mut self, cx: &mut Context<Self>) {
        let before = self.read.len();
        self.read
            .extend(self.notices.iter().map(|notice| notice.id));
        if self.read.len() != before {
            cx.notify();
        }
    }

    pub fn dismiss_notice(&mut self, id: u64, cx: &mut Context<Self>) {
        if self.dismissed.insert(id) {
            cx.notify();
        }
    }

    pub fn sign_out(&mut self, cx: &mut Context<Self>) {
        self.session = Session::SignedOut;
        cx.notify();
    }

    /// Đăng nhập (mock): lấy lại snapshot và vào phiên đăng nhập.
    pub fn sign_in(&mut self, cx: &mut Context<Self>) {
        self.fetch(true, cx);
    }

    /// Làm mới bảng giá + thông báo từ server.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.fetch(false, cx);
    }

    // ── Nội bộ ───────────────────────────────────────────────────────────

    fn fetch(&mut self, sign_in: bool, cx: &mut Context<Self>) {
        if self.syncing {
            return;
        }
        self.syncing = true;
        cx.notify();

        let backend = self.backend.clone();
        cx.spawn(async move |this, cx| {
            // Việc nặng chạy trên luồng nền, kết quả quay về luồng giao diện.
            let result = cx
                .background_spawn(async move { backend.fetch_snapshot() })
                .await;
            this.update(cx, |this, cx| {
                this.syncing = false;
                match result {
                    Ok(snapshot) => {
                        this.apply_snapshot(snapshot, sign_in);
                        cx.emit(StateEvent::Synced);
                    }
                    Err(_) => cx.emit(StateEvent::SyncFailed),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn apply_snapshot(&mut self, snapshot: Snapshot, sign_in: bool) {
        self.pricing = snapshot.pricing;

        let mut notices = snapshot.notices;
        notices.sort_by_key(|notice| std::cmp::Reverse(notice.published_at));
        self.notices = notices;

        // Đang đăng xuất thì chỉ đăng nhập lại khi người dùng chủ động yêu cầu.
        if sign_in || self.session.is_signed_in() {
            self.session = Session::SignedIn(snapshot.account);
        }
    }
}
