//! Test lớp nối với máy chủ HTTP giả: đúng request gửi đi và đúng dữ liệu trả cho giao diện.

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use peatools_core::api::ApiClient;
use peatools_core::service::Service;
use peatools_core::testutil::{MockServer, Recorded, Reply};
use tempfile::TempDir;

use super::{LiveBackend, LiveCore, LiveProcessor};
use crate::domain::{
    Cost, ExtensionFilter, JobError, JobPayload, JobRequest, ListMode, ListRequest, NoticeLevel,
    Screen,
};
use crate::services::{Backend, LoginError, MockProcessor, Processor, ProgressHandle};

/// Trạng thái máy chủ giả đổi được giữa chừng.
#[derive(Default)]
struct Flags {
    reject_payment: AtomicBool,
    update: AtomicBool,
    kill_session: AtomicBool,
}

const CONFIG: &str = r#"{
    "costs": {"tools": 2, "nle": "1.5"},
    "costs_mode": {"tools": "gold", "nle": "mixed"},
    "notifications": [
        {"is_active": 1, "text": "Bảo trì tối nay\nTừ 23h", "link": "https://peamark.com/tin"},
        {"is_active": 0, "text": "đã tắt"},
        {"is_active": 1, "text": "Link lạ", "link": "file:///C:/x.exe"}
    ]
}"#;

fn handle(flags: &Flags, request: &Recorded) -> Reply {
    match request.path.as_str() {
        "/app_config.json" if flags.update.load(Ordering::SeqCst) => Reply::json(
            200,
            r#"{"latest_version": "9.9.9", "update_url": "https://peamark.com/tai"}"#,
        ),
        "/app_config.json" => Reply::json(200, CONFIG),
        "/login.php" if request.body.contains("password=sai") => {
            Reply::json(200, r#"{"status": "error", "message": "Sai mật khẩu"}"#)
        }
        "/login.php" if flags.kill_session.load(Ordering::SeqCst) => {
            Reply::json(200, r#"{"status": "error", "message": "Invalid token"}"#)
        }
        "/login.php" => Reply::json(
            200,
            r#"{"status": "success", "gold": 10, "coin": 7, "coin_expiry": "2099-12-31 00:00:00", "auth_token": "TOKEN1"}"#,
        ),
        "/deduct_balance.php" if flags.reject_payment.load(Ordering::SeqCst) => {
            Reply::json(200, r#"{"status": "error", "message": "Không đủ số dư"}"#)
        }
        "/deduct_balance.php" => Reply::json(
            200,
            r#"{"status": "success", "new_gold": 8, "new_coin": 7, "gold_deducted": 2, "coin_deducted": 0}"#,
        ),
        "/log_usage.php" => Reply::json(200, r#"{"status": "success"}"#),
        _ => Reply::json(404, "{}"),
    }
}

struct Harness {
    server: MockServer,
    flags: Arc<Flags>,
    dir: TempDir,
    core: Arc<LiveCore>,
    backend: LiveBackend,
    processor: LiveProcessor,
}

fn harness() -> Harness {
    let flags = Arc::new(Flags::default());
    let shared = flags.clone();
    let server = MockServer::start(move |request| handle(&shared, request));
    let dir = TempDir::new().unwrap();
    let service = Service::with_api(ApiClient::new_no_proxy(server.base.clone()));
    let core = Arc::new(LiveCore::new(dir.path().join("config.json"), None, service));
    Harness {
        server,
        flags,
        backend: LiveBackend::new(core.clone()),
        processor: LiveProcessor::new(
            core.clone(),
            Arc::new(MockProcessor::with_delay(Duration::ZERO)),
        ),
        core,
        dir,
    }
}

impl Harness {
    /// Thư mục dự án có vài file, gồm một file danh sách đã xuất trước đó.
    fn project(&self) -> PathBuf {
        let project = self.dir.path().join("Dự án");
        fs::create_dir_all(project.join("RAW")).unwrap();
        for name in ["a.ARW", "b.jpg", "danh-sach-file.txt", "cay-thu-muc.txt"] {
            fs::write(project.join(name), b"x").unwrap();
        }
        fs::write(project.join("RAW").join("c.arw"), b"x").unwrap();
        project
    }

    fn list(
        &self,
        project: PathBuf,
        filter: ExtensionFilter,
        mode: ListMode,
    ) -> Result<JobPayload, JobError> {
        let request = JobRequest::ListFiles(ListRequest {
            project_dir: project,
            filter,
            mode,
        });
        let report = self.processor.run(request, &ProgressHandle::default())?;
        Ok((*report.payload).clone())
    }

    fn login(&self) {
        self.backend.sync();
        self.backend.login("a@b.vn", "dung", true).unwrap();
    }
}

#[test]
fn signed_out_until_login_then_account_pricing_and_notices_come_from_server() {
    let h = harness();
    assert!(h.backend.snapshot().account.is_none());
    assert!(!h.backend.has_saved_login());

    let outcome = h.backend.sync();
    assert!(outcome.reached_server && !outcome.session_expired);
    let snapshot = h.backend.snapshot();
    assert_eq!(
        snapshot.pricing.cost_of(Screen::List),
        Cost::PerUseGold(2.0)
    );
    assert_eq!(
        snapshot.pricing.cost_of(Screen::NleConvert),
        Cost::PerUse(1.5)
    );
    assert_eq!(snapshot.pricing.cost_of(Screen::Files), Cost::Free);
    let titles: Vec<&str> = snapshot
        .notices
        .iter()
        .map(|n| n.title.get(crate::domain::Lang::Vi))
        .collect();
    assert_eq!(titles, ["Bảo trì tối nay", "Link lạ"]);
    assert_eq!(
        snapshot.notices[0].body.get(crate::domain::Lang::En),
        "Từ 23h"
    );
    assert_eq!(
        snapshot.notices[0].link.as_deref(),
        Some("https://peamark.com/tin")
    );
    assert_eq!(snapshot.notices[1].link, None, "chỉ mở liên kết web");

    h.backend.login("a@b.vn", "dung", true).unwrap();
    let account = h.backend.snapshot().account.unwrap();
    assert_eq!(account.email, "a@b.vn");
    assert_eq!((account.wallet.gold, account.wallet.xu), (10, 7));
    assert_eq!(
        account.xu_expiry,
        crate::domain::XuExpiry::On {
            year: 2099,
            month: 12,
            day: 31
        }
    );
    assert!(h.backend.has_saved_login());
    assert_eq!(h.backend.preferences().saved_email, "a@b.vn");

    h.backend.logout();
    assert!(h.backend.snapshot().account.is_none());
    assert!(!h.backend.has_saved_login());
}

#[test]
fn wrong_password_and_no_network_are_told_apart() {
    let h = harness();
    assert_eq!(
        h.backend.login("", "x", true),
        Err(LoginError::MissingInput)
    );
    assert_eq!(
        h.backend.login("a@b.vn", "sai", true),
        Err(LoginError::Rejected(Some("Sai mật khẩu".into())))
    );

    let dir = TempDir::new().unwrap();
    let dead = Service::with_api(ApiClient::new_no_proxy("http://127.0.0.1:1"));
    let core = Arc::new(LiveCore::new(dir.path().join("c.json"), None, dead));
    let backend = LiveBackend::new(core);
    assert_eq!(backend.login("a@b.vn", "x", true), Err(LoginError::Network));
    assert!(!backend.sync().reached_server);
}

#[test]
fn list_charges_first_then_lists_logs_usage_and_reports_the_new_balance() {
    let h = harness();
    let mut changes = h.backend.changes().unwrap();
    assert!(
        matches!(
            h.list(h.project(), ExtensionFilter::All, ListMode::Files),
            Err(JobError::Failed(_))
        ),
        "chưa đăng nhập thì không chạy"
    );
    assert!(h.server.requests_to("/deduct_balance.php").is_empty());
    h.login();

    let payload = h
        .list(
            h.project(),
            ExtensionFilter::Only(vec!["arw".into()]),
            ListMode::Files,
        )
        .unwrap();
    assert!(matches!(&payload, JobPayload::Names(names) if names == &["a.ARW"]));

    let paid = h.server.requests_to("/deduct_balance.php");
    assert_eq!(paid.len(), 1);
    assert!(paid[0].body.contains("tool_key=tools"), "{}", paid[0].body);
    let logged = h.server.requests_to("/log_usage.php");
    assert_eq!(logged.len(), 1);
    assert!(
        logged[0].body.contains("Build+List") || logged[0].body.contains("Build%20List"),
        "{}",
        logged[0].body
    );
    assert!(logged[0].body.contains("ARW"), "{}", logged[0].body);
    assert!(
        logged[0].body.contains("gold_deducted=2"),
        "{}",
        logged[0].body
    );

    assert!(
        changes.try_recv().is_ok(),
        "giao diện được báo đọc lại số dư"
    );
    assert_eq!(h.backend.snapshot().account.unwrap().wallet.gold, 8);
}

#[test]
fn exported_list_files_are_not_listed_again_in_either_mode() {
    let h = harness();
    h.login();
    let project = h.project();

    let JobPayload::Names(mut names) = h
        .list(project.clone(), ExtensionFilter::All, ListMode::Files)
        .unwrap()
    else {
        panic!("phải trả danh sách tên");
    };
    names.sort();
    assert_eq!(names, ["a.ARW", "b.jpg"]);

    let JobPayload::Tree(tree) = h
        .list(project, ExtensionFilter::All, ListMode::Tree)
        .unwrap()
    else {
        panic!("phải trả cây thư mục");
    };
    assert_eq!(
        tree,
        "Dự án/\n├── RAW/\n│   └── c.arw\n├── a.ARW\n└── b.jpg"
    );
}

#[test]
fn rejected_payment_stops_before_listing_and_logs_nothing() {
    let h = harness();
    h.login();
    h.flags.reject_payment.store(true, Ordering::SeqCst);
    let result = h.list(h.project(), ExtensionFilter::All, ListMode::Files);
    assert!(
        matches!(&result, Err(JobError::Failed(message)) if message.contains("Không đủ số dư")),
        "{result:?}"
    );
    assert!(h.server.requests_to("/log_usage.php").is_empty());
}

#[test]
fn a_new_version_locks_every_tool_and_shows_only_the_update_notice() {
    let h = harness();
    h.login();
    h.flags.update.store(true, Ordering::SeqCst);
    h.backend.sync();

    let snapshot = h.backend.snapshot();
    assert_eq!(
        snapshot.update_url.as_deref(),
        Some("https://peamark.com/tai")
    );
    assert_eq!(snapshot.notices.len(), 1);
    assert_eq!(snapshot.notices[0].level, NoticeLevel::Critical);
    assert!(h.core.ensure_can_run().is_err());
    // Công cụ chưa ghép (mock) cũng bị khoá như công cụ thật.
    let mock = JobRequest::ListFiles(ListRequest {
        project_dir: h.project(),
        filter: ExtensionFilter::All,
        mode: ListMode::Files,
    });
    assert!(h.processor.run(mock, &ProgressHandle::default()).is_err());
    assert!(h.server.requests_to("/deduct_balance.php").is_empty());
}

#[test]
fn an_invalid_token_signs_out_on_the_next_sync() {
    let h = harness();
    h.login();
    h.flags.kill_session.store(true, Ordering::SeqCst);
    let outcome = h.backend.sync();
    assert!(outcome.session_expired);
    assert!(h.backend.snapshot().account.is_none());
}

#[test]
fn settings_are_saved_in_the_config_file() {
    let h = harness();
    h.backend.set_lang(crate::domain::Lang::Zh);
    h.backend.set_appearance(crate::domain::Appearance::Light);
    h.backend.set_minimize_to_tray(true);

    let service = Service::with_api(ApiClient::new_no_proxy(h.server.base.clone()));
    let reloaded = LiveBackend::new(Arc::new(LiveCore::new(
        h.dir.path().join("config.json"),
        None,
        service,
    )));
    let preferences = reloaded.preferences();
    assert_eq!(preferences.lang, crate::domain::Lang::Zh);
    assert_eq!(preferences.appearance, crate::domain::Appearance::Light);
    assert!(preferences.minimize_to_tray);
}
