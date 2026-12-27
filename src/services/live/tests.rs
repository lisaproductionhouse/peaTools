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
    CapacityKind, CapacityMode, CapacityScanRequest, CleanAction, CleanOptions, CleanRequest,
    ConflictPolicy, Cost, ExtensionFilter, FilterSource, FrameFormat, JobError, JobPayload,
    JobReport, JobRequest, JunkKind, ListMode, ListRequest, LogStatus, MixRequest, NleFormat,
    NleRequest, NoticeLevel, Param, PresetMode, PresetRequest, RelinkQuestion, ScanJunkRequest,
    Screen, TransferMode, TransferRequest,
};
use crate::services::{Backend, LoginError, Processor, ProgressHandle};

/// Trạng thái máy chủ giả đổi được giữa chừng.
#[derive(Default)]
struct Flags {
    reject_payment: AtomicBool,
    update: AtomicBool,
    kill_session: AtomicBool,
}

const CONFIG: &str = r#"{
    "costs": {"tools": 2, "nle": "1.5", "clean": 2, "opt": 3, "c1_xmp": 4},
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
        "/capcut_to_fcp7.php" => Reply::json(
            200,
            r#"{"status": "success", "new_gold": 7, "gold_deducted": 3, "result_file": "<xmeml/>"}"#,
        ),
        "/fcp7_to_capcut.php" => Reply::json(
            200,
            r#"{"status": "success", "new_gold": 4, "gold_deducted": 3,
                "result_file": "{\"draft_content\": {\"ok\": 1}, \"draft_meta_info\": {\"draft_name\": \"x\"}}"}"#,
        ),
        "/lr_xmp_to_c1.php" if request.body.contains("b.lrtemplate") => {
            Reply::json(200, r#"{"status": "error", "message": "File preset lỗi"}"#)
        }
        "/lr_xmp_to_c1.php" => Reply::json(
            200,
            r#"{"status": "success", "costyle_content": "<SL/>", "new_gold": 9, "gold_deducted": 1}"#,
        ),
        "/c1_to_xmp.php" => Reply::json(
            200,
            r#"{"status": "success", "new_gold": 6, "gold_deducted": 4, "results": [{"filename": "x.cos", "status": "success",
                "xmp_content": "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description rdf:about=\"\" xmlns:crs=\"http://ns.adobe.com/camera-raw-settings/1.0/\" crs:WhiteBalance=\"Custom\" crs:Temperature=\"6100\" crs:Tint=\"+7\"/></rdf:RDF></x:xmpmeta>"}]}"#,
        ),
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
        processor: LiveProcessor::new(core.clone()),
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
    // Mọi công cụ đều bị khoá, kể cả khi đang đăng nhập.
    let blocked = JobRequest::ListFiles(ListRequest {
        project_dir: h.project(),
        filter: ExtensionFilter::All,
        mode: ListMode::Files,
    });
    assert!(
        h.processor
            .run(blocked, &ProgressHandle::default())
            .is_err()
    );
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

impl Harness {
    fn run(&self, request: JobRequest) -> Result<JobReport, JobError> {
        self.processor.run(request, &ProgressHandle::default())
    }

    fn write(&self, relative: &str, size: usize) -> PathBuf {
        let path = self.dir.path().join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, vec![b'x'; size]).unwrap();
        path
    }
}

#[test]
fn transfer_copies_matches_from_subfolders_and_lists_missing_names() {
    let h = harness();
    h.login();
    h.write("src/a.ARW", 10);
    h.write("src/day2/b.ARW", 20);
    h.write("src/day2/c.jpg", 30);
    let list = h.write("chon.txt", 0);
    fs::write(&list, "a.ARW\nb.arw\nzz.ARW\nb\n").unwrap();
    let dest = h.dir.path().join("out");

    let request = |mode| {
        JobRequest::Transfer(TransferRequest {
            source_dir: h.dir.path().join("src"),
            dest_dir: dest.clone(),
            filter: Some(FilterSource::TextFile(list.clone())),
            exact_ext: true,
            extensions: ExtensionFilter::Only(vec!["arw".into()]),
            on_conflict: ConflictPolicy::Rename,
            mode,
        })
    };
    let report = h.run(request(TransferMode::Copy)).unwrap();
    assert_eq!((report.processed, report.skipped), (2, 0));
    let JobPayload::Log(entries) = &*report.payload else {
        panic!("phải trả nhật ký");
    };
    // Tên không tìm thấy lên đầu; tên không đuôi kèm gợi ý.
    assert_eq!(entries[0].status, LogStatus::Missing);
    assert!(
        entries
            .iter()
            .filter(|e| e.status == LogStatus::Missing)
            .any(|e| !e.detail.is_empty())
    );
    assert!(dest.join("a.ARW").exists() && dest.join("b.ARW").exists());
    assert!(
        h.server.requests_to("/deduct_balance.php").is_empty(),
        "miễn phí"
    );

    // Chạy lại ở chế độ di chuyển: trùng tên thì đổi tên, file gốc không còn.
    let report = h.run(request(TransferMode::Move)).unwrap();
    assert_eq!(report.processed, 2);
    assert!(dest.join("a_1.ARW").exists() && !h.dir.path().join("src/a.ARW").exists());
}

#[test]
fn transfer_refuses_same_folder_and_reports_when_nothing_has_the_extension() {
    let h = harness();
    h.login();
    h.write("src/a.jpg", 1);
    let src = h.dir.path().join("src");
    let request = |dest: PathBuf| {
        JobRequest::Transfer(TransferRequest {
            source_dir: src.clone(),
            dest_dir: dest,
            filter: None,
            exact_ext: true,
            extensions: ExtensionFilter::Only(vec!["arw".into()]),
            on_conflict: ConflictPolicy::Skip,
            mode: TransferMode::Copy,
        })
    };
    assert!(matches!(
        h.run(request(src.clone())),
        Err(JobError::Failed(_))
    ));
    assert!(matches!(
        h.run(request(h.dir.path().join("out"))),
        Err(JobError::Failed(_))
    ));
}

#[test]
fn cleanup_charges_the_scan_only_then_moves_into_to_delete_and_renames_the_kept_copy() {
    let h = harness();
    h.login();
    let project = h.dir.path().join("P");
    let kept = h.write("P/sub/IMG(1).jpg", 100);
    h.write("P/sub/IMG.jpg", 100);
    // Bản "(1)" mới hơn → được giữ.
    fs::File::options()
        .write(true)
        .open(&kept)
        .unwrap()
        .set_modified(std::time::SystemTime::now() + Duration::from_secs(60))
        .unwrap();

    let report = h
        .run(JobRequest::ScanJunk(ScanJunkRequest {
            project_dir: project.clone(),
            kind: JunkKind::Duplicate,
            options: CleanOptions {
                strip_suffix: true,
                ..CleanOptions::default()
            },
        }))
        .unwrap();
    let JobPayload::Junk(items) = &*report.payload else {
        panic!("phải trả danh sách rác");
    };
    assert_eq!(items.len(), 1);
    assert_eq!(
        PathBuf::from(&items[0].path),
        PathBuf::from("sub").join("IMG.jpg")
    );
    assert_eq!(items[0].rename_kept_to.as_deref(), Some("IMG.jpg"));
    assert_eq!(h.server.requests_to("/deduct_balance.php").len(), 1);
    assert!(
        h.server.requests_to("/log_usage.php")[0]
            .body
            .contains("DUPLICATE")
    );

    let report = h
        .run(JobRequest::Clean(CleanRequest {
            project_dir: project.clone(),
            action: CleanAction::MoveToDelete,
            items: items.clone(),
        }))
        .unwrap();
    assert_eq!((report.processed, report.skipped), (1, 0));
    assert_eq!(report.backup_dir, Some(project.join("TO_DELETE")));
    assert!(
        project
            .join("TO_DELETE")
            .join("sub")
            .join("IMG.jpg")
            .exists()
    );
    assert!(
        project.join("sub").join("IMG.jpg").exists(),
        "bản giữ lấy lại tên gọn"
    );
    assert!(!kept.exists());
    assert_eq!(
        h.server.requests_to("/deduct_balance.php").len(),
        1,
        "dời không tính phí"
    );
}

#[test]
fn cleanup_keeps_the_ticked_types() {
    let h = harness();
    h.login();
    // Ảnh non-RAW chỉ tính khi có file RAW gốc cùng tên.
    h.write("P/a.arw", 2);
    h.write("P/a.jpg", 1);
    h.write("P/b.arw", 2);
    h.write("P/b.psd", 1);
    h.write("P/lone.jpg", 1);
    let mut options = CleanOptions::default();
    options.keep[1] = true; // JPG
    let report = h
        .run(JobRequest::ScanJunk(ScanJunkRequest {
            project_dir: h.dir.path().join("P"),
            kind: JunkKind::NonRaw,
            options,
        }))
        .unwrap();
    let JobPayload::Junk(items) = &*report.payload else {
        panic!("phải trả danh sách rác");
    };
    assert_eq!(
        items.iter().map(|i| i.path.as_str()).collect::<Vec<_>>(),
        ["b.psd"]
    );
}

#[test]
fn capacity_scans_every_ticked_type_and_logs_the_choice() {
    let h = harness();
    h.login();
    h.write("S/b_folder/x.bin", 3000);
    h.write("S/IMG_1.ARW", 1000);
    h.write("S/IMG_1.xmp", 10);
    h.write("S/clip.mp4", 500);
    h.write("S/notes.braw", 7);
    let request = |kinds: Vec<CapacityKind>, extensions: Vec<String>| {
        JobRequest::ScanCapacity(CapacityScanRequest {
            sources: vec![h.dir.path().join("S")],
            kinds,
            extensions,
            mode: CapacityMode::Sequential,
            limit: 1 << 30,
            limit_text: "1".into(),
            from: String::new(),
        })
    };
    let report = h
        .run(request(
            vec![CapacityKind::Folder, CapacityKind::Raw],
            vec!["braw".into()],
        ))
        .unwrap();
    let JobPayload::Items(items) = &*report.payload else {
        panic!("phải trả danh sách");
    };
    let names: Vec<&str> = items.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(names, ["b_folder", "IMG_1.ARW", "notes.braw"]);
    assert_eq!(items[0].size, 3000);
    assert_eq!(items[1].size, 1010, "tính cả sidecar");
    assert_eq!(items[1].extra.len(), 1);
    let logged = h.server.requests_to("/log_usage.php");
    assert!(logged[0].body.contains("optimize"), "{}", logged[0].body);
    assert!(
        logged[0].body.contains("files_selected"),
        "{}",
        logged[0].body
    );

    // Không có file hợp lệ thì không trừ phí.
    let paid = h.server.requests_to("/deduct_balance.php").len();
    assert!(
        h.run(request(vec![CapacityKind::Image], Vec::new()))
            .is_err()
    );
    assert_eq!(h.server.requests_to("/deduct_balance.php").len(), paid);
}

const SAMPLE_COS: &str = r#"<?xml version="1.0"?>
<IMG>
	<VAR Engine="1300">
		<DL>
			<E K="Brightness" V="0" />
			<E K="Exposure" V="0.2" />
			<E K="Rotation" V="90" />
			<E K="Saturation" V="5" />
		</DL>
		<AL>
			<E K="Exposure" V="-0.3" />
		</AL>
	</VAR>
</IMG>
"#;

const TEMPLATE_XMP: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about="" xmlns:tiff="http://ns.adobe.com/tiff/1.0/"
    xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"
    tiff:Orientation="1" crs:WhiteBalance="Custom" crs:Temperature="5500" crs:Tint="+0" crs:Exposure2012="+0.50">
  </rdf:Description>
 </rdf:RDF>
</x:xmpmeta>"#;

fn subfolders(dir: &std::path::Path) -> Vec<PathBuf> {
    fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_dir())
        .collect()
}

#[test]
fn preset_lr_to_c1_is_converted_and_billed_by_the_server_file_by_file() {
    let h = harness();
    h.login();
    h.write("LR/a.xmp", 0);
    h.write("LR/b.lrtemplate", 0);
    let folder = h.dir.path().join("LR");
    let report = h
        .run(JobRequest::Preset(PresetRequest {
            mode: PresetMode::LrToC1,
            source_dir: folder.clone(),
            offsets: Vec::new(),
        }))
        .unwrap();
    assert_eq!((report.processed, report.skipped), (1, 1));
    assert_eq!(
        fs::read_to_string(folder.join("a_Converted.costyle")).unwrap(),
        "<SL/>"
    );
    let JobPayload::Conversion(result) = &*report.payload else {
        panic!("phải trả kết quả chuyển đổi");
    };
    assert_eq!(result.failures[0].name, "b.lrtemplate");
    assert_eq!(result.failures[0].reason, "File preset lỗi");
    assert_eq!(h.server.requests_to("/lr_xmp_to_c1.php").len(), 2);
    assert!(
        h.server.requests_to("/deduct_balance.php").is_empty(),
        "server tự trừ phí"
    );
    assert_eq!(h.backend.snapshot().account.unwrap().wallet.gold, 9);
    assert_eq!(h.server.requests_to("/log_usage.php").len(), 1);
}

#[test]
fn preset_c1_offsets_are_applied_in_place_after_a_backup() {
    let h = harness();
    h.login();
    let folder = h.dir.path().join("C1");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("x.cos"), SAMPLE_COS).unwrap();
    let report = h
        .run(JobRequest::Preset(PresetRequest {
            mode: PresetMode::C1ToC1,
            source_dir: folder.clone(),
            offsets: vec![(Param::Exposure, 0.5)],
        }))
        .unwrap();
    assert_eq!((report.processed, report.skipped), (1, 0));
    let paid = h.server.requests_to("/deduct_balance.php");
    assert!(paid[0].body.contains("tool_key=c1_xmp"), "{}", paid[0].body);
    assert_ne!(
        fs::read_to_string(folder.join("x.cos")).unwrap(),
        SAMPLE_COS
    );
    let backups = subfolders(&folder);
    assert_eq!(backups.len(), 1);
    assert_eq!(report.backup_dir.as_ref(), Some(&backups[0]));
    assert_eq!(
        fs::read_to_string(backups[0].join("x.cos")).unwrap(),
        SAMPLE_COS
    );
    assert!(
        h.server.requests_to("/log_usage.php")[0]
            .body
            .contains("c1_to_c1")
    );
}

#[test]
fn mix_asks_the_server_only_when_white_balance_is_wanted() {
    let h = harness();
    h.login();
    let folder = h.dir.path().join("cos");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("x.cos"), SAMPLE_COS).unwrap();
    let template = h.dir.path().join("mau.xmp");
    fs::write(&template, TEMPLATE_XMP).unwrap();
    let out = h.dir.path().join("out");
    let request = |params: Vec<(Param, f64)>, rotation| {
        JobRequest::C1XmpMix(MixRequest {
            cos_dir: folder.clone(),
            template_xmp: template.clone(),
            params,
            rotation,
            output_dir: out.clone(),
        })
    };

    // Chỉ Exposure + Rotation: xử lý tại máy, trừ phí qua deduct_balance.
    let report = h.run(request(vec![(Param::Exposure, 0.0)], true)).unwrap();
    assert_eq!(report.processed, 1);
    let xmp = fs::read_to_string(out.join("x.xmp")).unwrap();
    assert!(xmp.contains("crs:Exposure2012=\"-0.30\""), "{xmp}");
    assert!(
        !xmp.contains("tiff:Orientation=\"1\""),
        "đã xoay theo C1: {xmp}"
    );
    assert_eq!(h.server.requests_to("/deduct_balance.php").len(), 1);
    assert!(h.server.requests_to("/c1_to_xmp.php").is_empty());

    // Bật Tint (thuộc White Balance): hỏi server, server trừ phí cho cả lô.
    let report = h.run(request(vec![(Param::Tint, 3.0)], false)).unwrap();
    assert_eq!((report.processed, report.skipped), (1, 0));
    assert_eq!(h.server.requests_to("/c1_to_xmp.php").len(), 1);
    assert_eq!(
        h.server.requests_to("/deduct_balance.php").len(),
        1,
        "không trừ hai lần"
    );
    let xmp = fs::read_to_string(out.join("x.xmp")).unwrap();
    assert!(xmp.contains("crs:Temperature=\"6100\""), "{xmp}");
    assert!(
        report.backup_dir.is_some(),
        "file .xmp cũ ở thư mục xuất được sao lưu"
    );
}

impl Harness {
    /// Project CapCut có một video đã bị chuyển đi nơi khác.
    fn capcut_project(&self) -> PathBuf {
        let project = self.dir.path().join("Cưới");
        fs::create_dir_all(&project).unwrap();
        fs::write(
            project.join("draft_meta_info.json"),
            r#"{"draft_name": "Cưới"}"#,
        )
        .unwrap();
        fs::write(
            project.join("draft_content.json"),
            r#"{"fps": 25, "materials": {"videos": [{"id": "1", "path": "Z:/cu/clip.mp4"}], "audios": []}}"#,
        )
        .unwrap();
        project
    }

    fn nle(&self, request: NleRequest) -> Result<JobReport, JobError> {
        self.run(JobRequest::NleConvert(request))
    }
}

fn nle_request(source: NleFormat, source_path: PathBuf, output: PathBuf) -> NleRequest {
    let target = match source {
        NleFormat::CapCut => NleFormat::Fcp7Premiere,
        NleFormat::Fcp7Premiere => NleFormat::CapCut,
    };
    NleRequest {
        source,
        target,
        source_path,
        output,
        fps: "25".into(),
        frame_format: FrameFormat::Ndf,
        relink_video: true,
        ask: None,
    }
}

#[test]
fn capcut_project_asks_for_missing_media_then_saves_the_xml_where_chosen() {
    let h = harness();
    h.login();
    let project = h.capcut_project();
    let found = h.write("moi/clip.mp4", 3);
    assert_eq!(
        h.processor.nle_autofill(&project),
        Some(("25".into(), FrameFormat::Ndf))
    );
    let (folder, name) = h.processor.nle_suggest_xml(&project);
    assert_eq!(folder, h.dir.path());
    assert!(name.starts_with("Cưới") && name.ends_with(".xml"), "{name}");

    let (ask, mut questions) = futures::channel::mpsc::unbounded::<RelinkQuestion>();
    let answer = found.clone();
    let asked = std::thread::spawn(move || {
        for _ in 0..1000 {
            if let Ok(question) = questions.try_recv() {
                question.reply.send(Some(answer)).unwrap();
                return Some(question.file_name);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        None
    });
    let output = h.dir.path().join(&name);
    let report = h
        .nle(NleRequest {
            ask: Some(ask),
            ..nle_request(NleFormat::CapCut, project, output.clone())
        })
        .unwrap();
    assert_eq!(asked.join().unwrap().as_deref(), Some("clip.mp4"));
    assert_eq!(report.processed, 1);
    assert_eq!(fs::read_to_string(&output).unwrap(), "<xmeml/>");
    assert_eq!(report.output_dir.as_deref(), Some(h.dir.path()));
    let JobPayload::Conversion(result) = &*report.payload else {
        panic!("phải trả kết quả chuyển đổi");
    };
    assert!(result.failures.is_empty());
    assert_eq!(
        result.warnings.len(),
        1,
        "video không có metadata → timecode mặc định"
    );
    assert_eq!(h.backend.snapshot().account.unwrap().wallet.gold, 7);
    assert!(
        h.server.requests_to("/log_usage.php")[0]
            .body
            .contains("capcut_to_fcp7")
    );
}

#[test]
fn an_xml_becomes_a_capcut_project_and_a_failed_save_can_be_retried() {
    let h = harness();
    h.login();
    let xml = h.write("phim.xml", 0);
    fs::write(
        &xml,
        "<xmeml><sequence><name>Phim</name></sequence></xmeml>",
    )
    .unwrap();
    let root = h.dir.path().join("out");
    fs::create_dir_all(&root).unwrap();
    let report = h
        .nle(nle_request(
            NleFormat::Fcp7Premiere,
            xml.clone(),
            root.clone(),
        ))
        .unwrap();
    let project = report.output_dir.clone().unwrap();
    assert!(project.starts_with(&root));
    assert!(project.join("draft_content.json").exists());

    // Nơi lưu là một file nên không tạo được thư mục project: giữ kết quả để lưu lại.
    let blocked = h.write("chan", 1);
    let report = h
        .nle(nle_request(NleFormat::Fcp7Premiere, xml, blocked.clone()))
        .unwrap();
    assert_eq!(report.processed, 0);
    let JobPayload::Conversion(result) = &*report.payload else {
        panic!("phải trả kết quả chuyển đổi");
    };
    assert_eq!(result.failures.len(), 1);
    let unsaved = result.unsaved_project.clone().unwrap();
    assert!(h.processor.save_project(&unsaved).is_err());
    fs::remove_file(&blocked).unwrap();
    fs::create_dir_all(&blocked).unwrap();
    let saved = h.processor.save_project(&unsaved).unwrap();
    assert!(saved.join("draft_content.json").exists());
    assert_eq!(
        h.server.requests_to("/fcp7_to_capcut.php").len(),
        2,
        "lưu lại không gọi server"
    );
}

#[test]
fn a_missing_source_is_refused_before_anything_is_sent() {
    let h = harness();
    h.login();
    let request = nle_request(
        NleFormat::Fcp7Premiere,
        h.dir.path().join("khong-co.xml"),
        h.dir.path().to_path_buf(),
    );
    assert!(matches!(h.nle(request), Err(JobError::Failed(_))));
    assert!(h.server.requests_to("/fcp7_to_capcut.php").is_empty());
}
