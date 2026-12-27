//! Dịch vụ thật: nối `peatools-core` (phiên đăng nhập, server, công cụ) vào các kiểu dữ liệu của giao diện.
//!
//! `Session` nằm sau một `Mutex` dùng chung cho `LiveBackend` và `LiveProcessor`. Quy tắc: KHÔNG giữ khoá
//! trong lúc gọi mạng (lấy dữ liệu cần gửi, thả khoá, gọi, khoá lại để áp kết quả).

mod backend;
mod capacity;
mod cleanup;
mod convert;
mod files;
mod nle;
mod processor;

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use peatools_core::api::ApiClient;
use peatools_core::models::Notification;
use peatools_core::service::{PayError, Service, SyncEvent, SyncRequest};
use peatools_core::session::{
    BalanceSync, ConfigOutcome, Deduction, LoginRequest, RunBlocked, Session,
};
use peatools_core::{diag, lang::Lang as CoreLang, session, system};
use serde_json::Value;

use crate::domain::{
    Account, Cost, JobError, Lang, LocalizedText, Notice, NoticeLevel, Pricing, Screen, Wallet,
    XuExpiry,
};
use crate::i18n::{self, Strings};
use crate::services::{LoginError, Snapshot, SyncOutcome};

pub use backend::LiveBackend;
pub use processor::LiveProcessor;

/// Máy chủ PeaTools. Bản debug cho phép trỏ sang máy chủ thử bằng biến `PEATOOLS_API_BASE`.
pub fn default_service() -> Service {
    #[cfg(debug_assertions)]
    if let Ok(base) = std::env::var("PEATOOLS_API_BASE") {
        return Service::with_api(ApiClient::new_no_proxy(base));
    }
    Service::new()
}

/// Số Gold/Xu đã trừ cho một lượt chạy, kèm phiên đã trả tiền (để ghi log sử dụng).
pub struct Charge {
    token: String,
    gold: i64,
    coin: i64,
}

pub struct LiveCore {
    session: Mutex<Session>,
    service: Service,
    /// Thông báo đang bật của lần đồng bộ cấu hình gần nhất.
    notices: Mutex<Vec<Notification>>,
    changes_tx: UnboundedSender<()>,
    changes_rx: Mutex<Option<UnboundedReceiver<()>>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    // Luồng nào đó panic khi đang giữ khoá thì dữ liệu vẫn nhất quán đủ để dùng tiếp.
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

pub(super) fn domain_lang(lang: CoreLang) -> Lang {
    match lang {
        CoreLang::Vi => Lang::Vi,
        CoreLang::En => Lang::En,
        CoreLang::Cn => Lang::Zh,
    }
}

pub(super) fn core_lang(lang: Lang) -> CoreLang {
    match lang {
        Lang::Vi => CoreLang::Vi,
        Lang::En => CoreLang::En,
        Lang::Zh => CoreLang::Cn,
    }
}

impl LiveCore {
    pub fn new(config_path: PathBuf, legacy: Option<PathBuf>, service: Service) -> Self {
        let (changes_tx, changes_rx) = unbounded();
        Self {
            session: Mutex::new(Session::load(config_path, legacy)),
            service,
            notices: Mutex::new(Vec::new()),
            changes_tx,
            changes_rx: Mutex::new(Some(changes_rx)),
        }
    }

    fn session(&self) -> MutexGuard<'_, Session> {
        lock(&self.session)
    }

    /// Chuỗi theo ngôn ngữ đang chọn (cho thông điệp lỗi từ luồng nền).
    fn strings(&self) -> &'static Strings {
        i18n::strings(domain_lang(self.session().lang()))
    }

    fn notify_changed(&self) {
        // Giao diện đã đóng thì thôi.
        let _ = self.changes_tx.unbounded_send(());
    }

    // ── Trạng thái cho giao diện ─────────────────────────────────────────

    pub fn snapshot(&self) -> Snapshot {
        let notices = lock(&self.notices).clone();
        let session = self.session();
        let update_url = session
            .must_update()
            .then(|| session.update_url().to_string())
            .filter(|url| system::is_web_url(url));
        Snapshot {
            account: account(&session),
            pricing: pricing(&session),
            notices: match &update_url {
                // Đang bị khoá thì chỉ hiện thông báo "có bản mới" (như bản cũ).
                Some(url) => vec![update_notice(url)],
                None => notices.iter().filter_map(server_notice).collect(),
            },
            update_url,
        }
    }

    // ── Đăng nhập ────────────────────────────────────────────────────────

    pub fn login(&self, email: &str, password: &str, remember: bool) -> Result<(), LoginError> {
        let request = self
            .session()
            .password_login_request(email, password)
            .ok_or(LoginError::MissingInput)?;
        self.perform_login(request, remember)
    }

    pub fn resume_login(&self) -> Result<(), LoginError> {
        let request = self
            .session()
            .autologin_request()
            .ok_or(LoginError::MissingInput)?;
        self.perform_login(request, true)
    }

    fn perform_login(&self, request: LoginRequest, remember: bool) -> Result<(), LoginError> {
        let response = self.service.login(&request).map_err(|e| {
            diag::log(format!("Lỗi đăng nhập: {e}"));
            LoginError::Network
        })?;
        let outcome = self.session().finish_login(&request, remember, &response);
        match outcome {
            session::LoginOutcome::LoggedIn => Ok(()),
            session::LoginOutcome::Rejected { message } => Err(LoginError::Rejected(message)),
            session::LoginOutcome::BadResponse => Err(LoginError::Network),
        }
    }

    // ── Đồng bộ ──────────────────────────────────────────────────────────

    pub fn sync(&self) -> SyncOutcome {
        let request = {
            let session = self.session();
            SyncRequest {
                token: session.token().to_owned(),
                lang: session.lang(),
                logged_in: session.is_logged_in(),
            }
        };
        let mut reached_server = false;
        let mut session_expired = false;
        self.service.run_sync(&request, |event| match event {
            SyncEvent::Config(config) => {
                reached_server = true;
                self.apply_config(&config);
            }
            SyncEvent::Balance { token, response } => {
                let result = self.session().apply_balance_sync(&token, &response);
                session_expired |= result == BalanceSync::LoggedOut;
            }
        });
        SyncOutcome {
            reached_server,
            session_expired,
        }
    }

    fn apply_config(&self, config: &Value) {
        // Lấy kết quả ra biến trước để không giữ khoá `session` khi khoá `notices`.
        let outcome = self.session().apply_app_config(config);
        if let ConfigOutcome::Notifications(list) = outcome
            && !self.session().must_update()
        {
            *lock(&self.notices) = list;
        }
    }

    // ── Chạy công cụ ─────────────────────────────────────────────────────

    /// Mọi công cụ đều cần đăng nhập và không bị khoá cập nhật (`check_login_and_redirect`).
    pub fn ensure_can_run(&self) -> Result<(), JobError> {
        let result = self.session().check_can_run();
        match result {
            Ok(()) => Ok(()),
            Err(RunBlocked::LoginRequired) => {
                Err(JobError::Failed(self.strings().err_login_required.into()))
            }
            Err(RunBlocked::UpdateRequired { .. }) => {
                Err(JobError::Failed(self.strings().err_update_required.into()))
            }
        }
    }

    /// Trừ phí trước khi làm (đúng thứ tự của bản cũ). Giá bằng 0 thì không gọi server.
    pub fn charge(&self, tool_key: &str) -> Result<Charge, JobError> {
        let (token, paid) = {
            let session = self.session();
            (
                session.token().to_owned(),
                session.costs().is_paid(tool_key),
            )
        };
        if !paid {
            return Ok(Charge {
                token,
                gold: 0,
                coin: 0,
            });
        }
        match self.service.charge(&token, tool_key) {
            Ok(deduction) => Ok(self.apply_deduction(&token, &deduction)),
            Err(PayError::Rejected(message)) => {
                let t = self.strings();
                let reason = message.unwrap_or_else(|| t.err_unknown.to_string());
                Err(JobError::Failed(format!(
                    "{}: {reason}",
                    t.err_payment_failed
                )))
            }
            Err(PayError::Connection(e)) => Err(JobError::Failed(format!(
                "{}: {e}",
                self.strings().err_network
            ))),
        }
    }

    /// Áp số dư server vừa trả (kể cả khi server tự trừ trong request chuyển đổi).
    fn apply_deduction(&self, token: &str, deduction: &Deduction) -> Charge {
        {
            let mut session = self.session();
            // Đã đăng xuất / đổi tài khoản trong lúc chờ thì không áp số dư cũ.
            if session.token() == token {
                session.apply_deduction(deduction);
            }
        }
        self.notify_changed();
        Charge {
            token: token.to_owned(),
            gold: deduction.gold_deducted,
            coin: deduction.coin_deducted,
        }
    }

    /// Ghi lịch sử sử dụng lên server; lỗi mạng chỉ ghi vào nhật ký (như bản cũ).
    pub fn log_usage(&self, tool_name: &str, details: &Value, charge: &Charge) {
        if let Err(e) =
            self.service
                .log_usage(&charge.token, tool_name, details, charge.gold, charge.coin)
        {
            diag::log(format!("Lỗi ghi log sử dụng ({tool_name}): {e}"));
        }
    }
}

fn account(session: &Session) -> Option<Account> {
    let email = session.logged_in_user()?.to_string();
    let wallet = session.account();
    let coin = session.coin_view(chrono::Local::now().naive_local());
    let xu_expiry = coin
        .expiry_text
        .as_deref()
        .and_then(session::expiry_date)
        .map_or(XuExpiry::Never, |(year, month, day)| XuExpiry::On {
            year,
            month,
            day,
        });
    Some(Account {
        email,
        wallet: Wallet {
            gold: u64::try_from(wallet.gold).unwrap_or(0),
            xu: u64::try_from(coin.coin).unwrap_or(0),
        },
        xu_expiry,
    })
}

/// Khoá giá của từng màn hình. Trang Preset lấy giá của chế độ mặc định (LR → C1).
fn pricing(session: &Session) -> Pricing {
    let costs = session.costs();
    let cost = |key: &str| {
        let amount = costs.cost(key);
        if amount <= 0.0 {
            Cost::Free
        } else if costs.mode(key) == "mixed" {
            Cost::PerUse(amount)
        } else {
            Cost::PerUseGold(amount)
        }
    };
    Pricing::new()
        .with(Screen::NleConvert, cost("nle"))
        .with(Screen::Preset, cost("lr_c1"))
        .with(Screen::C1XmpMix, cost("c1_xmp"))
        .with(Screen::List, cost("tools"))
        .with(Screen::Files, Cost::Free)
        .with(Screen::Cleanup, cost("clean"))
        .with(Screen::Storage, cost("opt"))
}

fn notice_id(text: &str, link: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    (text, link).hash(&mut hasher);
    hasher.finish()
}

/// Server chỉ gửi một đoạn chữ (không có tiêu đề, không dịch sẵn): dòng đầu làm tiêu đề.
fn server_notice(item: &Notification) -> Option<Notice> {
    let text = item.text.trim();
    if text.is_empty() {
        return None;
    }
    let (title, body) = text.split_once('\n').unwrap_or((text, ""));
    let (title, body) = (title.trim(), body.trim());
    let link = system::is_web_url(&item.link).then(|| item.link.trim().to_string());
    Some(Notice {
        id: notice_id(text, &item.link),
        level: NoticeLevel::Info,
        title: LocalizedText::new(title, title, title),
        body: LocalizedText::new(body, body, body),
        published_at: None,
        link,
    })
}

fn update_notice(url: &str) -> Notice {
    let text = |pick: fn(&Strings) -> &'static str| {
        LocalizedText::new(
            pick(i18n::strings(Lang::Vi)),
            pick(i18n::strings(Lang::En)),
            pick(i18n::strings(Lang::Zh)),
        )
    };
    Notice {
        id: notice_id("update", url),
        level: NoticeLevel::Critical,
        title: text(|t| t.update_title),
        body: text(|t| t.update_body),
        published_at: None,
        link: Some(url.to_string()),
    }
}

#[cfg(test)]
mod tests;
