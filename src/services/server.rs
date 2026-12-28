//! Máy chủ thật (`app-api`): phiên đăng nhập, số dư, giá, thông báo, trừ phí và log sử dụng.
//! Quy tắc nằm trong `peamark_core::session`; ở đây chỉ gọi mạng và đổi sang kiểu của giao diện.
//! Mọi hàm có gọi mạng đều chặn — chỉ gọi ở luồng nền. Không giữ khoá phiên trong lúc chờ mạng.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::thread;
use std::time::SystemTime;

use chrono::Local;
use peamark_core::config::{self, Theme};
use peamark_core::models::Notification;
use peamark_core::service::{PayError, Service};
use peamark_core::session::{ConfigOutcome, Deduction, LoginOutcome, RunBlocked, Session};
use serde_json::Value;

use super::{Backend, LoginError, Snapshot};
use crate::domain::{
    Account, Appearance, Cost, JobError, Lang, LocalizedText, Notice, NoticeLevel, Price, Pricing,
    Reason, Screen, Wallet, XuExpiry,
};

/// Số Gold / Xu vừa trừ của một lần chạy (gửi kèm log sử dụng).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Amounts {
    pub gold: i64,
    pub coin: i64,
}

pub struct Server {
    service: Service,
    session: Mutex<Session>,
    notices: Mutex<Vec<Notice>>,
    revision: AtomicU64,
}

impl Server {
    pub fn new() -> Self {
        Self::with(
            Service::new(),
            config::default_config_path(),
            config::legacy_config_path(),
        )
    }

    pub fn with(service: Service, config_path: PathBuf, legacy: Option<PathBuf>) -> Self {
        Self {
            service,
            session: Mutex::new(Session::load(config_path, legacy)),
            notices: Mutex::new(Vec::new()),
            revision: AtomicU64::new(0),
        }
    }

    fn session(&self) -> MutexGuard<'_, Session> {
        lock(&self.session)
    }

    fn changed(&self) {
        self.revision.fetch_add(1, Ordering::Relaxed);
    }

    /// Đọc `app_config.json`: giá, thông báo, yêu cầu cập nhật. `false` nếu không lấy được.
    fn sync_config(&self) -> bool {
        let Ok(config) = self.service.fetch_config() else {
            return false;
        };
        let outcome = self.session().apply_app_config(&config);
        if let ConfigOutcome::Notifications(list) = outcome {
            self.set_notices(list);
        }
        true
    }

    fn set_notices(&self, list: Vec<Notification>) {
        let mut notices = lock(&self.notices);
        // Giữ thời điểm thấy lần đầu để "x phút trước" không nhảy sau mỗi lần đồng bộ.
        let seen: HashMap<u64, SystemTime> =
            notices.iter().map(|n| (n.id, n.published_at)).collect();
        *notices = list
            .into_iter()
            .filter(|n| !n.text.trim().is_empty())
            .map(|n| {
                let mut hasher = DefaultHasher::new();
                (&n.text, &n.link).hash(&mut hasher);
                let id = hasher.finish();
                Notice {
                    id,
                    level: if n.style == "flash" {
                        NoticeLevel::Warning
                    } else {
                        NoticeLevel::Info
                    },
                    title: LocalizedText::new(n.text.clone(), n.text.clone(), n.text),
                    body: LocalizedText::new(n.link.clone(), n.link.clone(), n.link.clone()),
                    link: n.link,
                    published_at: seen.get(&id).copied().unwrap_or_else(SystemTime::now),
                }
            })
            .collect();
    }

    fn finish(&self, outcome: LoginOutcome) -> Result<(), LoginError> {
        let result = match outcome {
            LoginOutcome::LoggedIn => {
                self.sync_config();
                Ok(())
            }
            LoginOutcome::Rejected { message } => Err(LoginError::Rejected(message)),
            LoginOutcome::BadResponse => Err(LoginError::BadResponse),
        };
        self.changed();
        result
    }

    pub fn token(&self) -> String {
        self.session().token().to_owned()
    }

    pub fn service(&self) -> &Service {
        &self.service
    }

    /// Máy chủ đã trừ phí trong lúc chuyển đổi: cập nhật số dư.
    pub fn deducted(&self, deduction: &Deduction) -> Amounts {
        self.session().apply_deduction(deduction);
        self.changed();
        Amounts {
            gold: deduction.gold_deducted,
            coin: deduction.coin_deducted,
        }
    }

    /// Điều kiện chạy công cụ: đã đăng nhập và không bị bắt cập nhật.
    pub fn guard(&self) -> Result<(), JobError> {
        self.session().check_can_run().map_err(|blocked| {
            JobError::Known(match blocked {
                RunBlocked::UpdateRequired { .. } => Reason::UpdateRequired,
                RunBlocked::LoginRequired => Reason::NotSignedIn,
            })
        })
    }

    /// Trừ phí theo khoá giá ("opt", "clean", "tools"...). Giá 0 thì không gọi máy chủ.
    pub fn charge(&self, key: &str) -> Result<Amounts, JobError> {
        self.guard()?;
        let (token, paid) = {
            let session = self.session();
            (session.token().to_owned(), session.costs().is_paid(key))
        };
        if !paid {
            return Ok(Amounts::default());
        }
        match self.service.charge(&token, key) {
            Ok(deduction) => {
                self.session().apply_deduction(&deduction);
                self.changed();
                Ok(Amounts {
                    gold: deduction.gold_deducted,
                    coin: deduction.coin_deducted,
                })
            }
            Err(PayError::Rejected(Some(message))) => Err(JobError::Failed(message)),
            Err(PayError::Rejected(None)) => Err(JobError::Known(Reason::PayFailed)),
            Err(PayError::Connection(error)) => Err(JobError::Failed(error)),
        }
    }

    /// Gửi log sử dụng ở luồng riêng để không làm chậm kết quả.
    pub fn log_usage(&self, tool: &'static str, details: Value, amounts: Amounts) {
        let service = self.service.clone();
        let token = self.session().token().to_owned();
        thread::spawn(move || {
            if let Err(error) =
                service.log_usage(&token, tool, &details, amounts.gold, amounts.coin)
            {
                peamark_core::diag::log(format!("Lỗi ghi log sử dụng ({tool}): {error}"));
            }
        });
    }
}

impl Backend for Server {
    fn restore(&self) -> Result<(), LoginError> {
        let Some(request) = self.session().autologin_request() else {
            self.sync_config();
            self.changed();
            return Ok(());
        };
        let response = self
            .service
            .login(&request)
            .map_err(|error| LoginError::Connection(error.to_string()))?;
        let outcome = self.session().finish_login(&request, true, &response);
        self.finish(outcome)
    }

    fn login(&self, email: &str, password: &str, remember: bool) -> Result<(), LoginError> {
        let request = self
            .session()
            .password_login_request(email, password)
            .ok_or(LoginError::Missing)?;
        let response = self
            .service
            .login(&request)
            .map_err(|error| LoginError::Connection(error.to_string()))?;
        let outcome = self.session().finish_login(&request, remember, &response);
        self.finish(outcome)
    }

    fn sign_out(&self) {
        self.session().logout();
        self.changed();
    }

    fn sync(&self) -> bool {
        let ok = self.sync_config();
        let (token, lang, logged_in, locked) = {
            let session = self.session();
            (
                session.token().to_owned(),
                session.lang(),
                session.is_logged_in(),
                session.must_update(),
            )
        };
        if logged_in
            && !locked
            && !token.is_empty()
            && let Ok(response) = self.service.fetch_balance(&token, lang)
        {
            self.session().apply_balance_sync(&token, &response);
        }
        self.changed();
        ok
    }

    fn snapshot(&self) -> Snapshot {
        let session = self.session();
        let account = session.logged_in_user().map(|email| {
            let account = session.account();
            let coin = session.coin_view(Local::now().naive_local());
            Account {
                email: email.to_owned(),
                wallet: Wallet {
                    gold: u64::try_from(account.gold).unwrap_or(0),
                    xu: u64::try_from(coin.coin).unwrap_or(0),
                },
                xu_expiry: coin
                    .expiry_text
                    .as_deref()
                    .and_then(parse_date)
                    .unwrap_or(XuExpiry::Never),
            }
        });
        let price = |key: &str| {
            let cost = session.costs().cost(key);
            if cost > 0.0 {
                Cost::PerUse(Price {
                    hundredths: (cost * 100.0).round() as u32,
                    gold_only: session.costs().mode(key) == "gold",
                })
            } else {
                Cost::Free
            }
        };
        let pricing = Pricing::new()
            .with(Screen::NleConvert, price("nle"))
            .with(Screen::Preset, price("lr_c1"))
            .with(Screen::C1XmpMix, price("c1_xmp"))
            .with(Screen::List, price("tools"))
            .with(Screen::Files, Cost::Free)
            .with(Screen::Cleanup, price("clean"))
            .with(Screen::Storage, price("opt"))
            .with(Screen::Settings, Cost::Free);
        Snapshot {
            account,
            pricing,
            notices: lock(&self.notices).clone(),
            update_url: session
                .must_update()
                .then(|| session.update_url().to_owned()),
        }
    }

    fn revision(&self) -> u64 {
        self.revision.load(Ordering::Relaxed)
    }

    fn saved_email(&self) -> String {
        self.session().saved_user().to_owned()
    }

    fn lang(&self) -> Lang {
        match self.session().lang() {
            peamark_core::i18n::Lang::Vi => Lang::Vi,
            peamark_core::i18n::Lang::En => Lang::En,
            peamark_core::i18n::Lang::Cn => Lang::Zh,
        }
    }

    fn appearance(&self) -> Appearance {
        match self.session().theme() {
            Theme::Dark => Appearance::Dark,
            Theme::Light => Appearance::Light,
        }
    }

    fn set_appearance(&self, appearance: Appearance) {
        self.session().set_theme(match appearance {
            Appearance::Dark => Theme::Dark,
            Appearance::Light => Theme::Light,
        });
    }

    fn minimize_to_tray(&self) -> bool {
        self.session().min_to_tray()
    }

    fn set_minimize_to_tray(&self, on: bool) {
        self.session().set_min_to_tray(on);
    }

    fn set_lang(&self, lang: Lang) {
        let lang = match lang {
            Lang::Vi => peamark_core::i18n::Lang::Vi,
            Lang::En => peamark_core::i18n::Lang::En,
            Lang::Zh => peamark_core::i18n::Lang::Cn,
        };
        let (report, token) = {
            let mut session = self.session();
            (session.set_lang(lang), session.token().to_owned())
        };
        if report {
            let _ = self.service.report_language(&token, lang);
        }
    }
}

/// "2027-01-31 ..." → ngày hết hạn Xu.
fn parse_date(text: &str) -> Option<XuExpiry> {
    let mut parts = text.get(..10)?.split('-');
    Some(XuExpiry::On {
        year: parts.next()?.parse().ok()?,
        month: parts.next()?.parse().ok()?,
        day: parts.next()?.parse().ok()?,
    })
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
mod tests;
