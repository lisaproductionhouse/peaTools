use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use peamark_core::api::ApiClient;
use peamark_core::testutil::{MockServer, Recorded, Reply};
use tempfile::tempdir;

use super::*;
use crate::domain::{JobRequest, JunkKind, Price, ScanJunkRequest};
use crate::services::{Billed, Processor, ProgressHandle};

const CONFIG: &str = r#"{"latest_version":"0.0.1","costs":{"clean":5,"nle":3},
    "notifications":[{"is_active":true,"text":"Khuyến mãi","link":"https://peamark.com"}]}"#;

/// Máy chủ giả: đúng mật khẩu "dung", token "tk"; `kicked` làm token hết hiệu lực.
fn fake(config: &'static str) -> (MockServer, Arc<AtomicBool>) {
    let kicked = Arc::new(AtomicBool::new(false));
    let flag = kicked.clone();
    let server = MockServer::start(move |request: &Recorded| {
        let ok = |body: &str| Reply::json(200, body);
        let account = r#"{"status":"success","gold":100,"coin":7,"coin_expiry":"2999-01-31","auth_token":"tk"}"#;
        if request.path.ends_with("app_config.json") {
            ok(config)
        } else if request.path.ends_with("deduct_balance.php") {
            ok(
                r#"{"status":"success","new_gold":95,"new_coin":7,"gold_deducted":5,"coin_deducted":0}"#,
            )
        } else if request.path.ends_with("login.php") {
            if flag.load(Ordering::SeqCst) {
                ok(r#"{"status":"error","message":"Invalid token"}"#)
            } else if request.body.contains("password=sai") {
                ok(r#"{"status":"error","message":"Sai mật khẩu"}"#)
            } else {
                ok(account)
            }
        } else {
            ok("{}")
        }
    });
    (server, kicked)
}

fn server(fake: &MockServer, dir: &std::path::Path) -> Server {
    let service = Service::with_api(ApiClient::new_no_proxy(fake.base.clone()));
    Server::with(service, dir.join("peamark_config.json"), None)
}

#[test]
fn login_fills_account_prices_notices_and_is_restored_next_time() {
    let (fake, kicked) = fake(CONFIG);
    let dir = tempdir().unwrap();
    let first = server(&fake, dir.path());
    assert_eq!(first.login("", "", true), Err(LoginError::Missing));
    assert_eq!(
        first.login("a@b.c", "sai", true),
        Err(LoginError::Rejected(Some("Sai mật khẩu".into())))
    );
    first.login("a@b.c", "dung", true).unwrap();

    let snapshot = first.snapshot();
    let account = snapshot.account.unwrap();
    assert_eq!((account.wallet.gold, account.wallet.xu), (100, 7));
    assert_eq!(
        account.xu_expiry,
        XuExpiry::On {
            year: 2999,
            month: 1,
            day: 31
        }
    );
    assert_eq!(
        snapshot.pricing.cost_of(Screen::Cleanup),
        Cost::PerUse(Price::mixed(5))
    );
    assert_eq!(snapshot.pricing.cost_of(Screen::Storage), Cost::Free);
    assert_eq!(snapshot.notices.len(), 1);
    assert_eq!(snapshot.notices[0].link, "https://peamark.com");

    // Lần mở sau: tự đăng nhập bằng token đã lưu, không cần mật khẩu.
    let second = server(&fake, dir.path());
    second.restore().unwrap();
    assert!(second.snapshot().account.is_some());

    // Token hết hiệu lực khi đồng bộ → đăng xuất.
    kicked.store(true, Ordering::SeqCst);
    assert!(second.sync());
    assert!(second.snapshot().account.is_none());
}

#[test]
fn paid_tools_charge_first_and_log_afterwards() {
    let (fake, _) = fake(CONFIG);
    let dir = tempdir().unwrap();
    let server = Arc::new(server(&fake, dir.path()));
    let processor = Billed::new(server.clone());
    let request = || {
        JobRequest::ScanJunk(ScanJunkRequest {
            project_dir: dir.path().to_path_buf(),
            kind: JunkKind::OrphanSidecar,
        })
    };
    let progress = ProgressHandle::new();

    assert_eq!(
        processor.run(request(), &progress).unwrap_err(),
        JobError::Known(Reason::NotSignedIn)
    );
    assert!(fake.requests_to("/deduct_balance.php").is_empty());

    server.login("a@b.c", "dung", false).unwrap();
    processor.run(request(), &progress).unwrap();
    assert_eq!(
        fake.requests_to("/deduct_balance.php")[0].body,
        "tool_key=clean"
    );
    assert_eq!(server.snapshot().account.unwrap().wallet.gold, 95);
    // Giá 0 không gọi máy chủ.
    server.charge("opt").unwrap();
    assert_eq!(fake.requests_to("/deduct_balance.php").len(), 1);

    for _ in 0..100 {
        if !fake.requests_to("/log_usage.php").is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let log = &fake.requests_to("/log_usage.php")[0].body;
    assert!(
        log.contains("tool_name=clean") && log.contains("gold_deducted=5"),
        "{log}"
    );
}

#[test]
fn a_newer_version_locks_the_app() {
    let (fake, _) = fake(r#"{"latest_version":"9.0","update_url":"https://peamark.com/new"}"#);
    let dir = tempdir().unwrap();
    let server = server(&fake, dir.path());
    server.restore().unwrap();
    assert_eq!(
        server.snapshot().update_url.as_deref(),
        Some("https://peamark.com/new")
    );
    assert_eq!(server.guard(), Err(JobError::Known(Reason::UpdateRequired)));
}

#[test]
fn update_check_uses_the_same_version_as_the_app() {
    assert_eq!(peamark_core::consts::APP_VERSION, env!("CARGO_PKG_VERSION"));
}
