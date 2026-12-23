//! `AppState` — nguồn dữ liệu duy nhất mà giao diện đọc (ngôn ngữ, giao diện,
//! phiên đăng nhập, bảng giá, thông báo). Dữ liệu đến từ `Backend`.
//!
//! Mọi việc gọi mạng chạy trên luồng nền; kết quả quay về đây rồi mới cập nhật giao diện.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use futures::StreamExt;
use gpui_kit::*;

use crate::domain::{Appearance, Cost, Lang, Notice, Pricing, Screen, Session};
use crate::services::{Backend, LoginError, Snapshot};

/// Chu kỳ đồng bộ cấu hình và số dư với server (như bản cũ).
const SYNC_INTERVAL: Duration = Duration::from_secs(peatools_core::consts::SYNC_INTERVAL_SECS);

/// Sự kiện `AppState` phát ra để giao diện hiện toast / hộp thoại.
pub enum StateEvent {
    /// Người dùng bấm làm mới và đã lấy được dữ liệu.
    Synced,
    SyncFailed,
    /// Server báo phiên không còn hiệu lực, vừa đăng xuất.
    SessionExpired,
    /// Có bản mới, các chức năng bị khoá (phát một lần).
    UpdateRequired {
        url: String,
    },
    AutostartFailed(String),
}

/// Tiến trình đăng nhập, màn hình đăng xuất đọc.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoginStatus {
    Idle,
    /// Đang đăng nhập (`auto` = tự đăng nhập bằng token đã nhớ).
    Busy {
        auto: bool,
    },
    Failed {
        error: LoginError,
        auto: bool,
    },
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
    /// Người dùng đang chờ kết quả làm mới (nút quay).
    syncing: bool,
    /// Đang có một vòng đồng bộ chạy nền (kể cả tự động).
    sync_running: bool,
    autostart: bool,
    minimize_to_tray: bool,
    login: LoginStatus,
    saved_email: String,
    update_announced: bool,
}

impl EventEmitter<StateEvent> for AppState {}

impl AppState {
    pub fn new(backend: Arc<dyn Backend>) -> Self {
        let preferences = backend.preferences();
        let snapshot = backend.snapshot();
        let autostart = backend.autostart_enabled();
        let session = match snapshot.account {
            Some(account) => Session::SignedIn(account),
            None => Session::SignedOut,
        };
        Self {
            backend,
            lang: preferences.lang,
            appearance: preferences.appearance,
            session,
            pricing: snapshot.pricing,
            notices: snapshot.notices,
            dismissed: HashSet::new(),
            read: HashSet::new(),
            syncing: false,
            sync_running: false,
            autostart,
            minimize_to_tray: preferences.minimize_to_tray,
            login: LoginStatus::Idle,
            saved_email: preferences.saved_email,
            update_announced: false,
        }
    }

    /// Gọi một lần sau khi tạo: tự đăng nhập nếu đã nhớ, rồi đồng bộ định kỳ.
    pub fn start(&mut self, cx: &mut Context<Self>) {
        if let Some(mut changes) = self.backend.changes() {
            cx.spawn(async move |this, cx| {
                while changes.next().await.is_some() {
                    let alive = this.update(cx, |this, cx| {
                        let snapshot = this.backend.snapshot();
                        this.apply_snapshot(snapshot, cx);
                        cx.notify();
                    });
                    if alive.is_err() {
                        break;
                    }
                }
            })
            .detach();
        }

        if self.backend.has_saved_login() {
            self.resume_login(cx);
        } else {
            self.run_sync(cx);
        }

        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(SYNC_INTERVAL).await;
                if this.update(cx, |this, cx| this.run_sync(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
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

    pub fn login_status(&self) -> &LoginStatus {
        &self.login
    }

    /// Email đã nhớ, để điền sẵn ô đăng nhập.
    pub fn saved_email(&self) -> &str {
        &self.saved_email
    }

    /// Tuỳ chọn "Khởi động cùng Windows" (đọc từ Registry).
    pub fn autostart(&self) -> bool {
        self.autostart
    }

    /// Tuỳ chọn "Thu nhỏ xuống Traybar khi bấm tắt" (đã lưu; khay hệ thống ghép ở chặng sau).
    pub fn minimize_to_tray(&self) -> bool {
        self.minimize_to_tray
    }

    /// Thông báo chưa bị người dùng ẩn, theo thứ tự server gửi.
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
            self.backend.set_lang(lang);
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

    pub fn set_autostart(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if let Err(message) = self.backend.set_autostart(enabled) {
            cx.emit(StateEvent::AutostartFailed(message));
        }
        self.autostart = self.backend.autostart_enabled();
        cx.notify();
    }

    pub fn set_minimize_to_tray(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if self.minimize_to_tray != enabled {
            self.minimize_to_tray = enabled;
            self.backend.set_minimize_to_tray(enabled);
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

    pub fn login(
        &mut self,
        email: String,
        password: String,
        remember: bool,
        cx: &mut Context<Self>,
    ) {
        if matches!(self.login, LoginStatus::Busy { .. }) {
            return;
        }
        self.login = LoginStatus::Busy { auto: false };
        cx.notify();
        let backend = self.backend.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { backend.login(&email, &password, remember) })
                .await;
            this.update(cx, |this, cx| this.finish_login(result, false, cx))
                .ok();
        })
        .detach();
    }

    /// Đăng nhập lại bằng token đã nhớ.
    pub fn resume_login(&mut self, cx: &mut Context<Self>) {
        if matches!(self.login, LoginStatus::Busy { .. }) {
            return;
        }
        self.login = LoginStatus::Busy { auto: true };
        cx.notify();
        let backend = self.backend.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { backend.resume_login() })
                .await;
            this.update(cx, |this, cx| this.finish_login(result, true, cx))
                .ok();
        })
        .detach();
    }

    pub fn sign_out(&mut self, cx: &mut Context<Self>) {
        self.backend.logout();
        self.saved_email = self.backend.preferences().saved_email;
        self.login = LoginStatus::Idle;
        let snapshot = self.backend.snapshot();
        self.apply_snapshot(snapshot, cx);
        cx.notify();
    }

    /// Làm mới bảng giá + thông báo + số dư theo yêu cầu người dùng.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.syncing = true;
        cx.notify();
        self.run_sync(cx);
    }

    // ── Nội bộ ───────────────────────────────────────────────────────────

    fn finish_login(&mut self, result: Result<(), LoginError>, auto: bool, cx: &mut Context<Self>) {
        self.login = match result {
            Ok(()) => LoginStatus::Idle,
            Err(error) => LoginStatus::Failed { error, auto },
        };
        self.saved_email = self.backend.preferences().saved_email;
        let snapshot = self.backend.snapshot();
        self.apply_snapshot(snapshot, cx);
        cx.notify();
        // Lấy giá / thông báo / số dư mới nhất (kể cả khi đăng nhập hỏng: khoá cập nhật vẫn phải áp).
        self.run_sync(cx);
    }

    /// Một vòng đồng bộ nền; đang chạy thì không chồng thêm.
    fn run_sync(&mut self, cx: &mut Context<Self>) {
        if self.sync_running {
            return;
        }
        self.sync_running = true;
        let backend = self.backend.clone();
        cx.spawn(async move |this, cx| {
            let outcome = cx.background_spawn(async move { backend.sync() }).await;
            this.update(cx, |this, cx| {
                this.sync_running = false;
                // Đọc trạng thái hiện tại, không dùng bản chụp từ luồng nền (người dùng có thể vừa đăng xuất).
                let snapshot = this.backend.snapshot();
                this.apply_snapshot(snapshot, cx);
                if outcome.session_expired {
                    cx.emit(StateEvent::SessionExpired);
                }
                if std::mem::take(&mut this.syncing) {
                    cx.emit(if outcome.reached_server {
                        StateEvent::Synced
                    } else {
                        StateEvent::SyncFailed
                    });
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn apply_snapshot(&mut self, snapshot: Snapshot, cx: &mut Context<Self>) {
        self.pricing = snapshot.pricing;
        self.notices = snapshot.notices;
        self.session = match snapshot.account {
            Some(account) => Session::SignedIn(account),
            None => Session::SignedOut,
        };
        if let Some(url) = snapshot.update_url
            && !self.update_announced
        {
            self.update_announced = true;
            cx.emit(StateEvent::UpdateRequired { url });
        }
    }
}
