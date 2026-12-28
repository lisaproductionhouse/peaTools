//! `AppState` — nguồn dữ liệu duy nhất mà giao diện đọc (ngôn ngữ, giao diện,
//! phiên đăng nhập, bảng giá, thông báo). Dữ liệu đến từ `Backend`.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::*;

use crate::domain::{Appearance, Cost, Lang, Notice, Pricing, Screen, Session};
use crate::platform;
use crate::services::{Backend, LoginError};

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
    /// Lỗi của lần đăng nhập gần nhất.
    login_error: Option<LoginError>,
    /// Máy chủ bắt cập nhật (khoá ứng dụng).
    update_url: Option<String>,
    seen_revision: u64,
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
        let lang = backend.lang();
        let appearance = backend.appearance();
        let minimize_to_tray = backend.minimize_to_tray();
        Self {
            backend,
            lang,
            appearance,
            session: Session::SignedOut,
            login_error: None,
            update_url: None,
            seen_revision: 0,
            pricing: Pricing::default(),
            notices: Vec::new(),
            dismissed: HashSet::new(),
            read: HashSet::new(),
            syncing: false,
            autostart: platform::autostart_enabled(),
            minimize_to_tray,
        }
    }

    /// Đăng nhập lại bằng phiên đã lưu rồi đồng bộ định kỳ. Gọi một lần sau khi tạo.
    pub fn start(&mut self, cx: &mut Context<Self>) {
        self.run_backend(false, |backend| backend.restore(), cx);
        let interval = peamark_core::consts::SYNC_INTERVAL_SECS;
        cx.spawn(async move |this, cx| {
            let mut seconds = 0u64;
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                seconds += 1;
                let Ok(backend) = this.update(cx, |this, cx| {
                    // Số dư đổi sau khi trừ phí.
                    if this.backend.revision() != this.seen_revision && !this.syncing {
                        this.apply(cx);
                    }
                    this.backend.clone()
                }) else {
                    break;
                };
                if seconds.is_multiple_of(interval) {
                    cx.background_spawn(async move { backend.sync() }).await;
                }
            }
        })
        .detach();
    }

    pub fn saved_email(&self) -> String {
        self.backend.saved_email()
    }

    pub fn login_error(&self) -> Option<&LoginError> {
        self.login_error.as_ref()
    }

    pub fn update_url(&self) -> Option<&str> {
        self.update_url.as_deref()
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
            let backend = self.backend.clone();
            cx.background_spawn(async move { backend.set_lang(lang) })
                .detach();
            cx.notify();
        }
    }

    pub fn set_appearance(&mut self, appearance: Appearance, cx: &mut Context<Self>) {
        if self.appearance != appearance {
            self.appearance = appearance;
            self.backend.set_appearance(appearance);
            cx.notify();
        }
    }

    // TODO(nối logic thật): ghi khoá Run trong registry Windows.
    pub fn set_autostart(&mut self, enabled: bool, cx: &mut Context<Self>) {
        // Không ghi được Registry thì công tắc giữ nguyên.
        if self.autostart != enabled && platform::set_autostart(enabled) {
            self.autostart = enabled;
            cx.notify();
        }
    }

    // TODO(nối logic thật): cần tray icon + chặn sự kiện đóng cửa sổ.
    pub fn set_minimize_to_tray(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if self.minimize_to_tray != enabled {
            self.backend.set_minimize_to_tray(enabled);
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
        self.backend.sign_out();
        self.login_error = None;
        self.apply(cx);
    }

    pub fn sign_in(
        &mut self,
        email: String,
        password: String,
        remember: bool,
        cx: &mut Context<Self>,
    ) {
        self.run_backend(
            false,
            move |backend| backend.login(&email, &password, remember),
            cx,
        );
    }

    /// Nút làm mới trong bảng thông báo (có báo kết quả; đồng bộ định kỳ thì im lặng).
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.run_backend(
            true,
            |backend| {
                if backend.sync() {
                    Ok(())
                } else {
                    Err(LoginError::Connection(String::new()))
                }
            },
            cx,
        );
    }

    // ── Nội bộ ───────────────────────────────────────────────────────────

    fn run_backend(
        &mut self,
        announce: bool,
        work: impl FnOnce(Arc<dyn Backend>) -> Result<(), LoginError> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        if self.syncing {
            return;
        }
        self.syncing = true;
        self.login_error = None;
        cx.notify();

        let backend = self.backend.clone();
        cx.spawn(async move |this, cx| {
            let result = cx.background_spawn(async move { work(backend) }).await;
            this.update(cx, |this, cx| {
                this.syncing = false;
                if announce {
                    cx.emit(if result.is_ok() {
                        StateEvent::Synced
                    } else {
                        StateEvent::SyncFailed
                    });
                } else {
                    this.login_error = result.err();
                }
                this.apply(cx);
            })
            .ok();
        })
        .detach();
    }

    /// Lấy trạng thái hiện tại của máy chủ vào giao diện.
    fn apply(&mut self, cx: &mut Context<Self>) {
        self.seen_revision = self.backend.revision();
        let snapshot = self.backend.snapshot();
        self.pricing = snapshot.pricing;
        self.update_url = snapshot.update_url;

        let mut notices = snapshot.notices;
        notices.sort_by_key(|notice| std::cmp::Reverse(notice.published_at));
        self.notices = notices;

        self.session = snapshot
            .account
            .map_or(Session::SignedOut, Session::SignedIn);
        cx.notify();
    }
}
