use std::fs;
use std::path::{Path, PathBuf};

use tempfile::tempdir;

use super::*;
use crate::domain::{
    CapacityKind, CapacityScanRequest, CleanAction, CleanRequest, ConflictPolicy, FilterSource,
    JunkKind, ListMode, ListRequest, LogStatus, NleFormat, NleRequest, ScanJunkRequest,
    TransferMode, TransferRequest,
};

fn write(root: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = root.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, bytes).unwrap();
    path
}

fn run(engine: &Engine, request: JobRequest) -> Result<JobReport, JobError> {
    engine.run(request, &ProgressHandle::new())
}

fn list(dir: &Path, filter: ExtensionFilter, mode: ListMode) -> JobReport {
    let request = JobRequest::ListFiles(ListRequest {
        project_dir: dir.to_path_buf(),
        filter,
        mode,
    });
    run(&Engine::new(), request).unwrap()
}

#[test]
fn list_reads_real_files_and_draws_the_tree() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("Wedding");
    write(&root, "a.ARW", b"1");
    write(&root, "b.jpg", b"1");
    write(&root, "danh-sach-file.txt", b"own export");
    write(&root, "Sub/c.arw", b"1");
    write(&root, "Empty/d.mov", b"1");

    let report = list(
        &root,
        ExtensionFilter::Only(vec!["arw".into()]),
        ListMode::Files,
    );
    assert!(matches!(&*report.payload, JobPayload::Names(n) if n == &["a.ARW"]));

    let report = list(
        &root,
        ExtensionFilter::Only(vec!["arw".into()]),
        ListMode::Tree,
    );
    let JobPayload::Tree(tree) = &*report.payload else {
        panic!("expected a tree")
    };
    assert_eq!(tree, "Wedding/\n├── Sub/\n│   └── c.arw\n└── a.ARW");
    assert_eq!(report.processed, 2);

    let report = list(&root, ExtensionFilter::All, ListMode::Files);
    let JobPayload::Names(names) = &*report.payload else {
        panic!("expected names")
    };
    assert!(!names.iter().any(|name| name == "danh-sach-file.txt"));
}

fn transfer(source: &Path, dest: &Path, filter: Option<FilterSource>) -> TransferRequest {
    TransferRequest {
        source_dir: source.to_path_buf(),
        dest_dir: dest.to_path_buf(),
        filter,
        exact_ext: false,
        extensions: ExtensionFilter::Only(vec!["arw".into()]),
        on_conflict: ConflictPolicy::Skip,
        mode: TransferMode::Copy,
    }
}

#[test]
fn transfer_copies_listed_files_and_reports_missing_names() {
    let dir = tempdir().unwrap();
    let (source, dest) = (dir.path().join("src"), dir.path().join("dst"));
    write(&source, "IMG_1.ARW", b"one");
    write(&source, "deep/IMG_2.ARW", b"two!");
    write(&source, "IMG_3.ARW", b"three");
    write(&dest, "IMG_2.ARW", b"old");
    let txt = write(dir.path(), "chon.txt", b"IMG_1.jpg\nIMG_2\nIMG_9\n");

    let request = transfer(&source, &dest, Some(FilterSource::TextFile(txt)));
    let report = run(&Engine::new(), JobRequest::Transfer(request)).unwrap();
    let JobPayload::Log(log) = &*report.payload else {
        panic!("expected a log")
    };
    let status = |name: &str| log.iter().find(|e| e.name == name).map(|e| e.status);
    assert_eq!(status("IMG_1.ARW"), Some(LogStatus::Copied));
    assert_eq!(status("IMG_2.ARW"), Some(LogStatus::Skipped));
    assert_eq!(status("IMG_9"), Some(LogStatus::Missing));
    assert_eq!(status("IMG_3.ARW"), None);
    assert_eq!((report.processed, report.skipped), (1, 1));
    assert_eq!(fs::read(dest.join("IMG_2.ARW")).unwrap(), b"old");
    assert_eq!(fs::read(source.join("IMG_1.ARW")).unwrap(), b"one");
}

#[test]
fn transfer_refuses_the_source_as_destination_and_empty_lists() {
    let dir = tempdir().unwrap();
    write(dir.path(), "a.arw", b"1");
    let engine = Engine::new();

    let same = transfer(dir.path(), dir.path(), None);
    assert_eq!(
        run(&engine, JobRequest::Transfer(same)).unwrap_err(),
        JobError::Known(Reason::SameFolder)
    );

    let txt = write(dir.path(), "list/empty.txt", b"\n\n");
    let empty = transfer(
        dir.path(),
        &dir.path().join("out"),
        Some(FilterSource::TextFile(txt)),
    );
    assert_eq!(
        run(&engine, JobRequest::Transfer(empty)).unwrap_err(),
        JobError::Known(Reason::FilterListEmpty)
    );
}

fn scan_junk(engine: &Engine, dir: &Path, kind: JunkKind) -> Vec<String> {
    let request = JobRequest::ScanJunk(ScanJunkRequest {
        project_dir: dir.to_path_buf(),
        kind,
    });
    let report = run(engine, request).unwrap();
    match &*report.payload {
        JobPayload::Junk(items) => items.iter().map(|item| item.path.clone()).collect(),
        other => panic!("unexpected payload: {other:?}"),
    }
}

fn clean(engine: &Engine, dir: &Path, action: CleanAction, items: &[&str]) -> JobReport {
    let request = JobRequest::Clean(CleanRequest {
        project_dir: dir.to_path_buf(),
        action,
        items: items.iter().map(|s| (*s).to_owned()).collect(),
    });
    run(engine, request).unwrap()
}

#[test]
fn clean_moves_only_the_chosen_files_next_to_themselves() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    write(root, "IMG_1.ARW", b"raw");
    write(root, "IMG_1.xmp", b"keep");
    write(root, "LOST_1.xmp", b"orphan");
    write(root, "LOST_2.xmp", b"orphan");
    let engine = Engine::new();
    let mut found = scan_junk(&engine, root, JunkKind::OrphanSidecar);
    found.sort();
    assert_eq!(found, ["LOST_1.xmp", "LOST_2.xmp"]);

    let report = clean(&engine, root, CleanAction::MoveToDelete, &["LOST_1.xmp"]);
    assert_eq!(report.processed, 1);
    assert_eq!(report.backup_dir, Some(root.join("Trash")));
    assert!(root.join("Trash/LOST_1.xmp").exists());
    assert!(root.join("LOST_2.xmp").exists() && root.join("IMG_1.xmp").exists());
}

#[test]
fn duplicates_must_have_identical_content() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    // Ba ảnh cùng dung lượng: hai ảnh giống hệt, một ảnh khác nội dung.
    write(root, "IMG_1.ARW", b"same-bytes");
    write(root, "IMG_1 (1).ARW", b"same-bytes");
    write(root, "IMG_2.ARW", b"diff-bytes");
    let engine = Engine::new();
    // Bản sao (dù mới hơn) bị liệt kê; file tên gốc được giữ.
    let found = scan_junk(&engine, root, JunkKind::Duplicate);
    assert_eq!(found, ["IMG_1 (1).ARW"]);

    let report = clean(&engine, root, CleanAction::DeletePermanently, &[&found[0]]);
    assert_eq!(report.processed, 1);
    assert!(root.join("IMG_1.ARW").exists() && root.join("IMG_2.ARW").exists());
    assert!(!root.join("IMG_1 (1).ARW").exists());
}

#[test]
fn files_already_in_trash_never_count_as_the_kept_copy() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    write(root, "a/Trash/IMG_1.ARW", b"same");
    write(root, "b/IMG_1.ARW", b"same");
    assert!(scan_junk(&Engine::new(), root, JunkKind::Duplicate).is_empty());
}

#[test]
fn capacity_scan_groups_sidecars_for_explorer() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    write(root, "clip_2.mp4", &[0; 20]);
    write(root, "clip_10.mp4", &[0; 30]);
    write(root, "clip_2.xml", &[0; 5]);
    write(root, "Folder/inner.arw", &[0; 7]);
    let engine = Engine::new();
    let scan = |kind, extensions: &[&str]| {
        let request = JobRequest::ScanCapacity(CapacityScanRequest {
            sources: vec![root.to_path_buf()],
            kind,
            extensions: extensions.iter().map(|s| (*s).to_owned()).collect(),
            limit_text: String::new(),
            limit_bytes: None,
            sequential: true,
            start: String::new(),
        });
        match &*run(&engine, request).unwrap().payload {
            JobPayload::Items(items) => items
                .iter()
                .map(|item| (item.name.clone(), item.size))
                .collect::<Vec<_>>(),
            other => panic!("unexpected payload: {other:?}"),
        }
    };

    assert_eq!(scan(CapacityKind::Folder, &[]), [("Folder".to_owned(), 7)]);
    // Thứ tự tên kiểu Explorer (2 trước 10); dung lượng gồm cả file .xml đi kèm.
    assert_eq!(
        scan(CapacityKind::Video, &[]),
        [
            ("clip_2.mp4".to_owned(), 25),
            ("clip_10.mp4".to_owned(), 30)
        ]
    );
    let tasks = capacity::explorer_tasks(&lock(&engine.pool), &[root.join("clip_2.mp4")]);
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].names, ["clip_2.mp4", "clip_2.xml"]);
}

#[test]
fn cancelling_stops_before_touching_files() {
    let dir = tempdir().unwrap();
    let (source, dest) = (dir.path().join("src"), dir.path().join("dst"));
    write(&source, "a.arw", b"1");
    let progress = ProgressHandle::new();
    progress.cancel();
    let request = JobRequest::Transfer(transfer(&source, &dest, None));
    assert_eq!(
        Engine::new().run(request, &progress).unwrap_err(),
        JobError::Cancelled
    );
    assert!(!dest.exists());
}

#[test]
fn server_tools_say_so_instead_of_pretending() {
    let request = JobRequest::NleConvert(NleRequest {
        source: NleFormat::CapCut,
        target: NleFormat::Fcp7Premiere,
        project_dir: PathBuf::from("project"),
        fps: 30.0,
        frame_format: crate::domain::FrameFormat::Ndf,
        relink_video: true,
        fps_text: "30".into(),
        out_dir: PathBuf::from("out"),
    });
    assert_eq!(
        run(&Engine::new(), request).unwrap_err(),
        JobError::Known(Reason::NeedsServer)
    );
}
