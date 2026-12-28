use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use peamark_core::api::ApiClient;
use peamark_core::service::Service;
use peamark_core::testutil::{MockServer, Recorded, Reply};
use tempfile::tempdir;

use super::*;
use crate::domain::{JobRequest, NleFormat, NleRequest, PresetMode, PresetRequest, PresetSource};
use crate::services::{Backend, Billed, Processor, Server};

const COS: &str = r#"<?xml version="1.0"?>
<IMG><VAR Engine="1300"><DL><E K="Exposure" V="0.2" /><E K="WhiteBalance" V="2;1;1.5" /></DL></VAR></IMG>
"#;

const COSTYLE: &str = r#"<?xml version="1.0"?>
<SL Engine="1300">
	<E K="Exposure" V="0.2" />
	<E K="Name" V="Warm" />
</SL>
"#;

const COSTYLE_WB: &str = r#"<?xml version="1.0"?>
<SL Engine="1300">
	<E K="Exposure" V="0.2" />
	<E K="WhiteBalanceTemperature" V="3821" />
	<E K="WhiteBalanceTint" V="-6" />
</SL>
"#;

const XMP: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about="" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"
   crs:Temperature="5500" crs:Tint="+0" crs:Exposure2012="+0.50"></rdf:Description>
 </rdf:RDF>
</x:xmpmeta>
"#;

fn setup(dir: &Path) -> (MockServer, Arc<Server>, Billed) {
    setup_with(dir, |_| None)
}

/// Như `setup`, nhưng `answer` được trả lời trước (vd. máy chủ từ chối trừ phí).
fn setup_with(
    dir: &Path,
    answer: impl Fn(&Recorded) -> Option<Reply> + Send + 'static,
) -> (MockServer, Arc<Server>, Billed) {
    let fake = MockServer::start(move |request: &Recorded| {
        if let Some(reply) = answer(request) {
            return reply;
        }
        let body = if request.path.ends_with("app_config.json") {
            r#"{"latest_version":"0.0.1","costs":{"c1_xmp":3,"lr_c1":2}}"#
        } else if request.path.ends_with("login.php") {
            r#"{"status":"success","gold":100,"coin":0,"coin_expiry":"2999-01-31","auth_token":"tk"}"#
        } else if request.path.ends_with("deduct_balance.php") {
            r#"{"status":"success","new_gold":97,"gold_deducted":3}"#
        } else if request.path.ends_with("lr_xmp_to_c1.php") {
            r#"{"status":"success","costyle_content":"<costyle/>","new_gold":98,"gold_deducted":2}"#
        } else if request.path.ends_with("capcut_to_fcp7.php") {
            r#"{"status":"success","result_file":"<xmeml/>","new_gold":95,"gold_deducted":5}"#
        } else if request.path.ends_with("fcp7_to_capcut.php") {
            r#"{"status":"success","result_file":"{\"draft_content\":{},\"draft_meta_info\":{}}","new_gold":95,"gold_deducted":5}"#
        } else {
            "{}"
        };
        Reply::json(200, body)
    });
    let service = Service::with_api(ApiClient::new_no_proxy(fake.base.clone()));
    let server = Arc::new(Server::with(service, dir.join("config.json"), None));
    server.login("a@b.c", "pw", false).unwrap();
    let processor = Billed::new(server.clone());
    (fake, server, processor)
}

fn run(processor: &Billed, request: JobRequest) -> Result<JobReport, JobError> {
    processor.run(request, &ProgressHandle::new())
}

fn preset(mode: PresetMode, source: PresetSource, offsets: Vec<(Param, f64)>) -> JobRequest {
    JobRequest::Preset(PresetRequest {
        mode,
        source,
        offsets,
    })
}

/// Thư mục con chứa các file cho trước.
fn folder_with(dir: &Path, files: &[(&str, &str)]) -> PathBuf {
    let folder = dir.join("presets");
    fs::create_dir(&folder).unwrap();
    for (name, content) in files {
        fs::write(folder.join(name), content).unwrap();
    }
    folder
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap()
}

fn backups(folder: &Path) -> usize {
    fs::read_dir(folder)
        .unwrap()
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with("backup_"))
        .count()
}

/// Máy chủ chỉ đồng ý trừ phí `allowed` lần, sau đó từ chối.
fn refuse_after(allowed: usize) -> impl Fn(&Recorded) -> Option<Reply> + Send + 'static {
    let calls = AtomicUsize::new(0);
    move |request: &Recorded| {
        (request.path.ends_with("deduct_balance.php")
            && calls.fetch_add(1, Ordering::SeqCst) >= allowed)
            .then(|| Reply::json(200, r#"{"status":"error","message":"Không đủ số dư"}"#))
    }
}

#[test]
fn lr_presets_are_converted_one_by_one_and_charged_by_the_server() {
    let dir = tempdir().unwrap();
    let (fake, server, processor) = setup(dir.path());
    let folder = dir.path().join("lr");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("Warm.xmp"), "<x/>").unwrap();
    fs::write(folder.join("Cold.lrtemplate"), "s = {}").unwrap();

    let request = preset(
        PresetMode::LrToC1,
        PresetSource::Folder(folder.clone()),
        Vec::new(),
    );
    let report = run(&processor, request).unwrap();

    assert_eq!((report.processed, report.skipped), (2, 0));
    assert!(matches!(&*report.payload, JobPayload::Log(log) if log.len() == 2));
    assert_eq!(fake.requests_to("/lr_xmp_to_c1.php").len(), 2);
    assert!(
        folder.join("Warm_Converted.costyle").exists()
            && folder.join("Cold_Converted.costyle").exists()
    );
    assert_eq!(server.snapshot().account.unwrap().wallet.gold, 98);
}

#[test]
fn c1_batches_edit_styles_in_place_and_charge_per_preset_that_changes() {
    let dir = tempdir().unwrap();
    let (fake, _, processor) = setup(dir.path());
    // Đã kịch trần thì không đổi, không phải style thì không đọc được: cả hai không mất phí.
    let maxed = COSTYLE.replace(r#"V="0.2""#, r#"V="4""#);
    let folder = folder_with(
        dir.path(),
        &[
            ("A.costyle", COSTYLE),
            ("B.costyle", COSTYLE),
            ("Max.costyle", &maxed),
            ("Rac.costyle", "<x/>"),
            ("IMG.cos", COS),
        ],
    );

    let request = preset(
        PresetMode::C1ToC1,
        PresetSource::Folder(folder.clone()),
        vec![(Param::Exposure, 0.5)],
    );
    let report = run(&processor, request).unwrap();

    assert_eq!((report.processed, report.skipped), (2, 2));
    assert_eq!(fake.requests_to("/deduct_balance.php").len(), 2);
    assert!(read(&folder.join("A.costyle")).contains(r#"K="Exposure" V="0.7""#));
    assert_eq!(read(&folder.join("Max.costyle")), maxed);
    assert_eq!(
        read(&folder.join("IMG.cos")),
        COS,
        ".cos không thuộc màn Preset"
    );
    let backup = report.backup_dir.unwrap();
    assert_eq!(read(&backup.join("A.costyle")), COSTYLE);
    assert!(!backup.join("Max.costyle").exists());
}

#[test]
fn lr_to_lr_batches_are_charged_per_preset_too() {
    let dir = tempdir().unwrap();
    let (fake, _, processor) = setup(dir.path());
    let folder = folder_with(
        dir.path(),
        &[("a.xmp", XMP), ("b.xmp", XMP), ("c.xmp", XMP)],
    );

    let request = preset(
        PresetMode::LrToLr,
        PresetSource::Folder(folder),
        vec![(Param::Exposure, 0.25)],
    );

    assert_eq!(run(&processor, request).unwrap().processed, 3);
    assert_eq!(fake.requests_to("/deduct_balance.php").len(), 3);
}

#[test]
fn single_mode_touches_only_the_chosen_file() {
    let dir = tempdir().unwrap();
    let (fake, _, processor) = setup(dir.path());
    let folder = folder_with(
        dir.path(),
        &[
            ("A.costyle", COSTYLE),
            ("B.costyle", COSTYLE),
            ("Warm.xmp", "<x/>"),
            ("Cold.xmp", "<x/>"),
        ],
    );

    let request = preset(
        PresetMode::C1ToC1,
        PresetSource::File(folder.join("B.costyle")),
        vec![(Param::Sat, 5.0)],
    );
    let report = run(&processor, request).unwrap();
    assert_eq!((report.processed, report.skipped), (1, 0));
    assert_eq!(report.output_dir, Some(folder.clone()));
    assert_eq!(read(&folder.join("A.costyle")), COSTYLE);
    assert!(read(&folder.join("B.costyle")).contains(r#"K="Saturation" V="5""#));
    assert_eq!(fake.requests_to("/deduct_balance.php").len(), 1);

    let request = preset(
        PresetMode::LrToC1,
        PresetSource::File(folder.join("Warm.xmp")),
        Vec::new(),
    );
    assert_eq!(run(&processor, request).unwrap().processed, 1);
    assert_eq!(fake.requests_to("/lr_xmp_to_c1.php").len(), 1);
    assert!(folder.join("Warm_Converted.costyle").exists());
    assert!(!folder.join("Cold_Converted.costyle").exists());
}

#[test]
fn wrong_files_and_runs_without_changes_are_not_charged() {
    let dir = tempdir().unwrap();
    let (fake, _, processor) = setup(dir.path());
    let folder = folder_with(dir.path(), &[("A.costyle", COSTYLE), ("IMG.cos", COS)]);
    let adjust = |file: &str, exposure| {
        let request = preset(
            PresetMode::C1ToC1,
            PresetSource::File(folder.join(file)),
            vec![(Param::Exposure, exposure)],
        );
        run(&processor, request).unwrap_err()
    };

    assert_eq!(
        adjust("IMG.cos", 0.5),
        JobError::Known(Reason::NothingToScan)
    );
    assert_eq!(
        adjust("A.costyle", 0.0),
        JobError::Known(Reason::NothingToChange)
    );
    assert!(fake.requests_to("/deduct_balance.php").is_empty());
    assert_eq!(read(&folder.join("A.costyle")), COSTYLE);
    assert_eq!(backups(&folder), 0);
}

#[test]
fn c1_to_c1_offsets_white_balance_only_where_the_style_stores_it() {
    let dir = tempdir().unwrap();
    let (fake, _, processor) = setup(dir.path());
    let styles = [("CoWB.costyle", COSTYLE_WB), ("Trong.costyle", COSTYLE)];
    let folder = folder_with(dir.path(), &styles);
    let request = preset(
        PresetMode::C1ToC1,
        PresetSource::Folder(folder.clone()),
        vec![(Param::Wb, 200.0), (Param::Tint, 2.0)],
    );
    let report = run(&processor, request).unwrap();

    assert_eq!((report.processed, report.skipped), (1, 1));
    assert_eq!(fake.requests_to("/deduct_balance.php").len(), 1);
    let edited = read(&folder.join("CoWB.costyle"));
    assert!(edited.contains(r#"K="WhiteBalanceTemperature" V="4021""#));
    assert!(edited.contains(r#"K="WhiteBalanceTint" V="-4""#));
    assert_eq!(
        read(&folder.join("Trong.costyle")),
        COSTYLE,
        "không tự đặt WB"
    );
    let JobPayload::Log(log) = &*report.payload else {
        panic!("expected a log")
    };
    assert_eq!(log[0].status, LogStatus::Unchanged);
    assert_eq!(log[0].detail, "Không lưu sẵn WB, Tint");
}

#[test]
fn c1_to_c1_tint_works_on_its_own() {
    let dir = tempdir().unwrap();
    let (_, _, processor) = setup(dir.path());
    let folder = folder_with(dir.path(), &[("A.costyle", COSTYLE_WB)]);
    let request = preset(
        PresetMode::C1ToC1,
        PresetSource::File(folder.join("A.costyle")),
        vec![(Param::Tint, 3.0)],
    );

    assert_eq!(run(&processor, request).unwrap().processed, 1);
    let expected = COSTYLE_WB.replace(r#"V="-6""#, r#"V="-3""#);
    assert_eq!(
        read(&folder.join("A.costyle")),
        expected,
        "Kelvin giữ nguyên"
    );
}

#[test]
fn a_style_without_white_balance_is_reported_and_only_charged_for_other_changes() {
    let dir = tempdir().unwrap();
    let (fake, _, processor) = setup(dir.path());
    let folder = folder_with(dir.path(), &[("A.costyle", COSTYLE)]);
    let request = |offsets| {
        let file = PresetSource::File(folder.join("A.costyle"));
        preset(PresetMode::C1ToC1, file, offsets)
    };

    assert_eq!(
        run(&processor, request(vec![(Param::Wb, 200.0)])).unwrap_err(),
        JobError::Known(Reason::NoStoredWhiteBalance)
    );
    assert!(fake.requests_to("/deduct_balance.php").is_empty());

    let offsets = vec![(Param::Wb, 200.0), (Param::Exposure, 0.5)];
    let report = run(&processor, request(offsets)).unwrap();
    let JobPayload::Log(log) = &*report.payload else {
        panic!("expected a log")
    };
    assert_eq!(log[0].detail, "Không lưu sẵn WB · .bak");
    assert_eq!(fake.requests_to("/deduct_balance.php").len(), 1);
    assert!(!read(&folder.join("A.costyle")).contains("WhiteBalance"));
}

#[test]
fn a_refused_first_charge_changes_nothing() {
    let dir = tempdir().unwrap();
    let (_, _, processor) = setup_with(dir.path(), refuse_after(0));
    let folder = folder_with(dir.path(), &[("A.costyle", COSTYLE)]);
    let request = preset(
        PresetMode::C1ToC1,
        PresetSource::File(folder.join("A.costyle")),
        vec![(Param::Exposure, 0.5)],
    );

    assert_eq!(
        run(&processor, request).unwrap_err(),
        JobError::Failed("Không đủ số dư".into())
    );
    assert_eq!(read(&folder.join("A.costyle")), COSTYLE);
    assert_eq!(backups(&folder), 0);
}

#[test]
fn running_out_of_balance_stops_and_lists_the_presets_left() {
    let dir = tempdir().unwrap();
    let (fake, _, processor) = setup_with(dir.path(), refuse_after(1));
    let styles = [
        ("A.costyle", COSTYLE),
        ("B.costyle", COSTYLE),
        ("C.costyle", COSTYLE),
    ];
    let folder = folder_with(dir.path(), &styles);
    let request = preset(
        PresetMode::C1ToC1,
        PresetSource::Folder(folder.clone()),
        vec![(Param::Exposure, 0.5)],
    );
    let report = run(&processor, request).unwrap();

    assert_eq!((report.processed, report.skipped), (1, 2));
    assert_eq!(fake.requests_to("/deduct_balance.php").len(), 2);
    let JobPayload::Log(log) = &*report.payload else {
        panic!("expected a log")
    };
    let left: Vec<_> = log
        .iter()
        .filter(|entry| entry.status == LogStatus::NotRun)
        .map(|entry| (entry.name.as_str(), entry.detail.as_str()))
        .collect();
    assert_eq!(
        left,
        [
            ("B.costyle", "Không đủ số dư"),
            ("C.costyle", "Không đủ số dư")
        ]
    );
    assert_eq!(read(&folder.join("B.costyle")), COSTYLE);
}

#[test]
fn cancelling_between_files_keeps_what_was_already_paid_for() {
    let dir = tempdir().unwrap();
    let progress = ProgressHandle::new();
    let cancel = progress.clone();
    // Người dùng bấm Huỷ đúng lúc đang trừ phí file đầu.
    let (fake, _, processor) = setup_with(dir.path(), move |request: &Recorded| {
        if request.path.ends_with("deduct_balance.php") {
            cancel.cancel();
        }
        None
    });
    let folder = folder_with(
        dir.path(),
        &[("A.costyle", COSTYLE), ("B.costyle", COSTYLE)],
    );
    let request = preset(
        PresetMode::C1ToC1,
        PresetSource::Folder(folder.clone()),
        vec![(Param::Exposure, 0.5)],
    );
    let report = processor.run(request, &progress).unwrap();

    assert_eq!((report.processed, report.skipped), (1, 1));
    assert_eq!(fake.requests_to("/deduct_balance.php").len(), 1);
    assert_ne!(read(&folder.join("A.costyle")), COSTYLE);
    assert_eq!(read(&folder.join("B.costyle")), COSTYLE);
}

#[test]
fn mix_writes_xmp_files_into_the_chosen_folder() {
    let dir = tempdir().unwrap();
    let (fake, _, processor) = setup(dir.path());
    let (cos, out) = (dir.path().join("cos"), dir.path().join("raw"));
    fs::create_dir(&cos).unwrap();
    fs::write(cos.join("IMG_1.ARW.cos"), COS).unwrap();
    let template = dir.path().join("mau.xmp");
    fs::write(&template, XMP).unwrap();

    let request = JobRequest::C1XmpMix(MixRequest {
        cos_dir: cos,
        template_xmp: template,
        out_dir: out.clone(),
        params: vec![(Param::Exposure, 0.0)],
        rotation: true,
    });
    let report = run(&processor, request).unwrap();

    assert_eq!((report.processed, report.skipped), (1, 0));
    assert!(
        out.join("IMG_1.xmp").exists(),
        "{:?}",
        fs::read_dir(&out).unwrap().collect::<Vec<_>>()
    );
    assert!(fake.requests_to("/c1_to_xmp.php").is_empty());
}

#[test]
fn an_empty_folder_is_not_charged() {
    let dir = tempdir().unwrap();
    let (fake, _, processor) = setup(dir.path());
    let request = preset(
        PresetMode::LrToLr,
        PresetSource::Folder(dir.path().join("trong")),
        vec![(Param::Exposure, 0.1)],
    );
    fs::create_dir(dir.path().join("trong")).unwrap();
    assert_eq!(
        run(&processor, request).unwrap_err(),
        JobError::Known(Reason::NothingToScan)
    );
    assert!(fake.requests_to("/deduct_balance.php").is_empty());
}

fn nle_request(source: NleFormat, target: NleFormat, project: &Path, out: &Path) -> JobRequest {
    JobRequest::NleConvert(NleRequest {
        source,
        target,
        project_dir: project.to_path_buf(),
        fps: 30.0,
        frame_format: crate::domain::FrameFormat::Ndf,
        relink_video: true,
        fps_text: "30".into(),
        out_dir: out.to_path_buf(),
    })
}

#[test]
fn capcut_projects_ask_for_missing_media_then_save_the_xml() {
    let dir = tempdir().unwrap();
    let (fake, server, processor) = setup(dir.path());
    let (project, out) = (dir.path().join("project"), dir.path().join("out"));
    fs::create_dir_all(&project).unwrap();
    fs::create_dir_all(&out).unwrap();
    let found = dir.path().join("a.mp4");
    fs::write(&found, b"video").unwrap();
    fs::write(
        project.join("draft_meta_info.json"),
        r#"{"draft_name":"Cuoi"}"#,
    )
    .unwrap();
    fs::write(
        project.join("draft_content.json"),
        r#"{"materials":{"videos":[{"path":"/mat/a.mp4","material_name":"a.mp4","type":"video"}]}}"#,
    )
    .unwrap();

    let progress = ProgressHandle::new();
    let request = nle_request(NleFormat::CapCut, NleFormat::Fcp7Premiere, &project, &out);
    let report = std::thread::scope(|scope| {
        let job = scope.spawn(|| processor.run(request, &progress));
        // Giao diện nhận câu hỏi và chỉ file thay thế.
        let question = loop {
            if let Some(question) = progress.take_question() {
                break question;
            }
            assert!(!job.is_finished(), "tác vụ kết thúc mà không hỏi");
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        assert_eq!(question.name, "a.mp4");
        question.reply.send(found.clone()).unwrap();
        job.join().unwrap()
    })
    .unwrap();

    assert_eq!(fake.requests_to("/capcut_to_fcp7.php").len(), 1);
    let JobPayload::Log(log) = &*report.payload else {
        panic!("expected a log")
    };
    assert_eq!(fs::read_to_string(&log[0].detail).unwrap(), "<xmeml/>");
    assert_eq!(server.snapshot().account.unwrap().wallet.gold, 95);
}

#[test]
fn an_xml_timeline_becomes_a_capcut_project() {
    let dir = tempdir().unwrap();
    let (_, _, processor) = setup(dir.path());
    let xml = dir.path().join("phim.xml");
    fs::write(
        &xml,
        "<xmeml><sequence><name>Phim</name></sequence></xmeml>",
    )
    .unwrap();
    let out = dir.path().join("drafts");
    fs::create_dir_all(&out).unwrap();

    let request = nle_request(NleFormat::Fcp7Premiere, NleFormat::CapCut, &xml, &out);
    let report = run(&processor, request).unwrap();

    let JobPayload::Log(log) = &*report.payload else {
        panic!("expected a log")
    };
    let saved = PathBuf::from(&log[0].detail);
    assert!(saved.starts_with(&out) && saved.join("draft_content.json").exists());
}
