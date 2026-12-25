//! Bộ xử lý file. Giao diện chỉ biết trait `Processor`;
//! `MockProcessor` giả lập tiến độ để dựng UI — sau này thay bằng bộ xử lý thật.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use super::{ProgressHandle, mock_data};
use crate::domain::{
    CapacityKind, CleanAction, JobError, JobKind, JobPayload, JobReport, JobRequest, ListMode,
    LogStatus, PresetMode, UnsavedFile, file_names, render_tree,
};

pub trait Processor: Send + Sync + 'static {
    /// Chạy một tác vụ. Được gọi trên luồng nền nên được phép chặn lâu.
    /// Nên gọi `progress.report(..)` đều đặn và dừng sớm khi `progress.is_cancelled()`.
    fn run(&self, request: JobRequest, progress: &ProgressHandle) -> Result<JobReport, JobError>;

    /// Chọn các mục trong Windows Explorer (mock: không làm gì).
    fn reveal_in_explorer(&self, paths: &[PathBuf]) -> Result<(), JobError>;

    /// Ghi lại các file đã trả phí nhưng chưa ghi được; trả về những file vẫn chưa ghi được.
    fn save_unsaved(&self, files: Vec<UnsavedFile>) -> Vec<UnsavedFile>;
}

pub struct MockProcessor {
    step_delay: Duration,
}

impl MockProcessor {
    pub fn new() -> Self {
        Self {
            step_delay: Duration::from_millis(70),
        }
    }

    #[cfg(test)]
    pub(super) fn with_delay(step_delay: Duration) -> Self {
        Self { step_delay }
    }

    /// Các tác vụ "nặng" (chuyển đổi, preset, trộn XMP) chạy chậm hơn các tác vụ quét / liệt kê.
    fn delay_for(&self, kind: JobKind) -> Duration {
        match kind {
            JobKind::NleConvert
            | JobKind::PresetConvert
            | JobKind::PresetAdjust
            | JobKind::C1XmpMix => self.step_delay,
            _ => self.step_delay / 2,
        }
    }
}

impl Processor for MockProcessor {
    fn run(&self, request: JobRequest, progress: &ProgressHandle) -> Result<JobReport, JobError> {
        let started = Instant::now();
        let plan = MockPlan::for_request(&request);
        let delay = self.delay_for(plan.kind);
        let total = u32::try_from(plan.labels.len()).unwrap_or(u32::MAX);

        progress.report(0, total, "");
        for (index, label) in plan.labels.iter().enumerate() {
            if progress.is_cancelled() {
                return Err(JobError::Cancelled);
            }
            thread::sleep(delay);
            progress.report(index as u32 + 1, total, label.as_str());
        }

        Ok(JobReport {
            kind: plan.kind,
            processed: plan.processed,
            skipped: plan.skipped,
            output_dir: plan.output_dir,
            backup_dir: plan.backup_dir,
            elapsed: started.elapsed(),
            payload: Arc::new(plan.payload),
        })
    }

    fn reveal_in_explorer(&self, _paths: &[PathBuf]) -> Result<(), JobError> {
        Ok(())
    }

    fn save_unsaved(&self, _files: Vec<UnsavedFile>) -> Vec<UnsavedFile> {
        Vec::new()
    }
}

/// Kịch bản giả lập cho từng loại tác vụ: các bước hiển thị, kết quả, dữ liệu kèm theo...
struct MockPlan {
    kind: JobKind,
    /// Mỗi phần tử là thông điệp của một bước tiến độ.
    labels: Vec<String>,
    processed: u32,
    skipped: u32,
    output_dir: Option<PathBuf>,
    backup_dir: Option<PathBuf>,
    payload: JobPayload,
}

impl MockPlan {
    fn new(kind: JobKind, labels: Vec<String>) -> Self {
        let processed = labels.len() as u32;
        Self {
            kind,
            labels,
            processed,
            skipped: 0,
            output_dir: None,
            backup_dir: None,
            payload: JobPayload::Empty,
        }
    }

    fn processed(mut self, processed: usize) -> Self {
        self.processed = processed as u32;
        self
    }

    fn skipped(mut self, skipped: usize) -> Self {
        self.skipped = skipped as u32;
        self
    }

    fn output(mut self, dir: PathBuf) -> Self {
        self.output_dir = Some(dir);
        self
    }

    fn backup(mut self, dir: Option<PathBuf>) -> Self {
        self.backup_dir = dir;
        self
    }

    fn payload(mut self, payload: JobPayload) -> Self {
        self.payload = payload;
        self
    }

    fn for_request(request: &JobRequest) -> Self {
        let kind = request.kind();
        match request {
            JobRequest::NleConvert(r) => {
                Self::new(kind, numbered(24, |n| format!("clip_{n:03}.mp4")))
                    .output(r.project_dir.clone())
            }
            JobRequest::Preset(r) => {
                let ext = if r.mode == PresetMode::C1ToC1 {
                    "cos"
                } else {
                    "xmp"
                };
                Self::new(kind, numbered(18, |n| format!("preset_{n:02}.{ext}")))
                    .output(r.source_dir.clone())
                    .backup(
                        r.mode
                            .has_offsets()
                            .then(|| r.source_dir.join(backup_folder_name())),
                    )
            }
            JobRequest::C1XmpMix(r) => Self::new(kind, numbered(36, |n| format!("IMG_{n:04}.cos")))
                .output(r.cos_dir.clone()),
            JobRequest::ListFiles(r) => match r.mode {
                ListMode::Files => {
                    let names = mock_data::list_names(&r.filter);
                    Self::new(kind, names.clone())
                        .output(r.project_dir.clone())
                        .payload(JobPayload::Names(names))
                }
                ListMode::Tree => {
                    let entries = mock_data::list_tree(&r.filter);
                    let files = file_names(&entries);
                    let processed = files.len();
                    let tree = render_tree(&root_label(&r.project_dir), &entries);
                    Self::new(kind, sample_steps(files, 24))
                        .processed(processed)
                        .output(r.project_dir.clone())
                        .payload(JobPayload::Tree(tree))
                }
            },
            JobRequest::Transfer(r) => {
                let log = mock_data::transfer_log(r);
                let skipped = log
                    .iter()
                    .filter(|entry| entry.status == LogStatus::Skipped)
                    .count();
                let labels = log.iter().map(|entry| entry.name.clone()).collect();
                Self::new(kind, labels)
                    .processed(log.len() - skipped)
                    .skipped(skipped)
                    .output(r.dest_dir.clone())
                    .payload(JobPayload::Log(log))
            }
            JobRequest::ScanJunk(r) => {
                let items = mock_data::scan_junk(r.kind);
                let labels = sample_steps(items.iter().map(|item| item.path.clone()).collect(), 24);
                Self::new(kind, labels)
                    .processed(items.len())
                    .output(r.project_dir.clone())
                    .payload(JobPayload::Junk(items))
            }
            JobRequest::Clean(r) => {
                let backup = (r.action == CleanAction::MoveToDelete)
                    .then(|| r.project_dir.join("TO_DELETE"));
                let paths = r.items.iter().map(|item| item.path.clone()).collect();
                Self::new(kind, sample_steps(paths, 40))
                    .processed(r.items.len())
                    .output(r.project_dir.clone())
                    .backup(backup)
            }
            JobRequest::ScanCapacity(r) => {
                let kind_of = r.kinds.first().copied().unwrap_or(CapacityKind::Folder);
                let items = mock_data::capacity_items(kind_of, &r.sources);
                let labels = sample_steps(items.iter().map(|item| item.name.clone()).collect(), 24);
                Self::new(kind, labels)
                    .processed(items.len())
                    .payload(JobPayload::Items(items))
            }
        }
    }
}

fn numbered(count: u32, name: impl Fn(u32) -> String) -> Vec<String> {
    (1..=count).map(name).collect()
}

/// Giữ tối đa `max` bước tiến độ (lấy cách đều) để tác vụ mock không chạy quá lâu.
fn sample_steps(labels: Vec<String>, max: usize) -> Vec<String> {
    if labels.len() <= max {
        return labels;
    }
    let stride = labels.len().div_ceil(max);
    labels.into_iter().step_by(stride).collect()
}

fn backup_folder_name() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    format!("backup_{secs}")
}

/// Tên thư mục gốc hiện ở dòng đầu của cây: tên thư mục dự án (ổ đĩa / đường dẫn gốc thì dùng cả
/// đường dẫn).
fn root_label(dir: &Path) -> String {
    dir.file_name().map_or_else(
        || dir.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{
        CapacityKind, CapacityMode, CapacityScanRequest, CleanOptions, CleanRequest,
        ConflictPolicy, ExtensionFilter, FrameFormat, JunkItem, JunkKind, ListRequest, MixRequest,
        NleFormat, NleRequest, PresetRequest, ScanJunkRequest, TransferMode, TransferRequest,
    };

    fn fast() -> MockProcessor {
        MockProcessor::with_delay(Duration::ZERO)
    }

    fn nle() -> JobRequest {
        JobRequest::NleConvert(NleRequest {
            source: NleFormat::CapCut,
            target: NleFormat::Fcp7Premiere,
            project_dir: PathBuf::from("project"),
            fps: 30.0,
            frame_format: FrameFormat::Ndf,
            relink_video: true,
        })
    }

    fn preset(mode: PresetMode) -> JobRequest {
        JobRequest::Preset(PresetRequest {
            mode,
            source_dir: PathBuf::from("presets"),
            offsets: Vec::new(),
        })
    }

    #[test]
    fn runs_every_step_and_reports_progress() {
        let progress = ProgressHandle::new();
        let report = fast().run(nle(), &progress).unwrap();

        assert_eq!(report.kind, JobKind::NleConvert);
        assert_eq!(report.processed, 24);
        assert_eq!(report.output_dir, Some(PathBuf::from("project")));
        assert_eq!(progress.snapshot().done, 24);
        assert_eq!(progress.snapshot().total, 24);
    }

    #[test]
    fn direct_edit_modes_create_a_backup_folder() {
        let progress = ProgressHandle::new();

        let convert = fast().run(preset(PresetMode::LrToC1), &progress).unwrap();
        assert_eq!(convert.backup_dir, None);

        let adjust = fast().run(preset(PresetMode::C1ToC1), &progress).unwrap();
        let backup = adjust.backup_dir.unwrap();
        assert!(
            backup
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("backup_")
        );
    }

    #[test]
    fn cancelling_stops_the_run() {
        let progress = ProgressHandle::new();
        progress.cancel();

        let request = JobRequest::C1XmpMix(MixRequest {
            cos_dir: PathBuf::from("cos"),
            template_xmp: PathBuf::from("template.xmp"),
            params: Vec::new(),
            rotation: false,
            output_dir: PathBuf::from("out"),
        });
        assert_eq!(
            fast().run(request, &progress).unwrap_err(),
            JobError::Cancelled
        );
    }

    #[test]
    fn list_returns_names_for_every_extension() {
        let request = JobRequest::ListFiles(ListRequest {
            project_dir: PathBuf::from("p"),
            filter: ExtensionFilter::Only(vec!["arw".into(), "jpg".into(), "png".into()]),
            mode: ListMode::Files,
        });
        let report = fast().run(request, &ProgressHandle::new()).unwrap();
        let JobPayload::Names(names) = &*report.payload else {
            panic!("expected names")
        };
        assert_eq!(names.len(), 18);
        assert_eq!(report.processed, 18);
    }

    #[test]
    fn list_without_extension_filter_returns_every_sample_file() {
        let request = JobRequest::ListFiles(ListRequest {
            project_dir: PathBuf::from("p"),
            filter: ExtensionFilter::All,
            mode: ListMode::Files,
        });
        let report = fast().run(request, &ProgressHandle::new()).unwrap();
        let JobPayload::Names(names) = &*report.payload else {
            panic!("expected names")
        };
        assert_eq!(names.len(), 36);
        assert_eq!(report.processed, 36);
    }

    #[test]
    fn list_tree_mode_returns_an_ascii_tree_of_the_filtered_files() {
        let request = JobRequest::ListFiles(ListRequest {
            project_dir: PathBuf::from("projects").join("Wedding"),
            filter: ExtensionFilter::Only(vec!["arw".into(), "jpg".into(), "png".into()]),
            mode: ListMode::Tree,
        });
        let report = fast().run(request, &ProgressHandle::new()).unwrap();
        let JobPayload::Tree(tree) = &*report.payload else {
            panic!("expected a tree")
        };
        assert!(tree.starts_with("Wedding/\n├── 01_Ceremony/\n"));
        assert!(tree.contains("└── Exports/"));
        assert_eq!(report.kind, JobKind::ListFiles);
        assert_eq!(report.processed, 18);
    }

    #[test]
    fn root_label_falls_back_to_the_whole_path() {
        assert_eq!(root_label(Path::new("projects/Wedding")), "Wedding");
        assert_eq!(root_label(Path::new("/")), "/");
    }

    #[test]
    fn transfer_reports_log_and_skips() {
        let request = JobRequest::Transfer(TransferRequest {
            source_dir: PathBuf::from("s"),
            dest_dir: PathBuf::from("d"),
            filter: None,
            exact_ext: false,
            extensions: ExtensionFilter::Only(vec!["arw".into()]),
            on_conflict: ConflictPolicy::Skip,
            mode: TransferMode::Copy,
        });
        let report = fast().run(request, &ProgressHandle::new()).unwrap();
        assert!(matches!(&*report.payload, JobPayload::Log(log) if log.len() == 24));
        assert_eq!(report.skipped, 4);
        assert_eq!(report.processed, 20);
    }

    #[test]
    fn scans_return_payloads_and_clean_moves_to_to_delete() {
        let junk = JobRequest::ScanJunk(ScanJunkRequest {
            project_dir: PathBuf::from("p"),
            kind: JunkKind::OrphanSidecar,
            options: CleanOptions::default(),
        });
        let report = fast().run(junk, &ProgressHandle::new()).unwrap();
        assert!(matches!(&*report.payload, JobPayload::Junk(items) if items.len() == 7));

        let capacity = JobRequest::ScanCapacity(CapacityScanRequest {
            sources: vec![PathBuf::from("a")],
            kinds: vec![CapacityKind::Folder],
            extensions: Vec::new(),
            mode: CapacityMode::Sequential,
            limit: 1,
            limit_text: "1".into(),
            from: String::new(),
        });
        let report = fast().run(capacity, &ProgressHandle::new()).unwrap();
        assert!(matches!(&*report.payload, JobPayload::Items(items) if items.len() == 16));

        let clean = JobRequest::Clean(CleanRequest {
            project_dir: PathBuf::from("p"),
            action: CleanAction::MoveToDelete,
            items: ["a.xmp", "b.xmp"]
                .map(|path| JunkItem {
                    path: path.into(),
                    size: 1,
                    duplicate_of: None,
                    rename_kept_to: None,
                })
                .to_vec(),
        });
        let report = fast().run(clean, &ProgressHandle::new()).unwrap();
        assert_eq!(report.processed, 2);
        assert_eq!(
            report.backup_dir,
            Some(PathBuf::from("p").join("TO_DELETE"))
        );
    }

    #[test]
    fn progress_steps_are_capped() {
        let labels: Vec<String> = (0..100).map(|n| n.to_string()).collect();
        assert!(sample_steps(labels, 24).len() <= 24);
    }
}
