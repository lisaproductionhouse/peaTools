//! Bộ xử lý file. Giao diện chỉ biết trait `Processor`;
//! `MockProcessor` giả lập tiến độ để dựng UI — sau này thay bằng bộ xử lý thật.

use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use super::ProgressHandle;
use crate::domain::{JobError, JobKind, JobReport, JobRequest, PresetMode};

pub trait Processor: Send + Sync + 'static {
    /// Chạy một tác vụ. Được gọi trên luồng nền nên được phép chặn lâu.
    /// Nên gọi `progress.report(..)` đều đặn và dừng sớm khi `progress.is_cancelled()`.
    fn run(&self, request: JobRequest, progress: &ProgressHandle) -> Result<JobReport, JobError>;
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
    fn with_delay(step_delay: Duration) -> Self {
        Self { step_delay }
    }
}

impl Processor for MockProcessor {
    fn run(&self, request: JobRequest, progress: &ProgressHandle) -> Result<JobReport, JobError> {
        let started = Instant::now();
        let plan = MockPlan::for_request(&request);

        progress.report(0, plan.total, "");
        for index in 1..=plan.total {
            if progress.is_cancelled() {
                return Err(JobError::Cancelled);
            }
            thread::sleep(self.step_delay);
            progress.report(index, plan.total, plan.item_name(index));
        }

        Ok(JobReport {
            kind: plan.kind,
            processed: plan.total,
            skipped: 0,
            output_dir: plan.output_dir,
            backup_dir: plan.backup_dir,
            elapsed: started.elapsed(),
        })
    }
}

/// Kịch bản giả lập cho từng loại tác vụ: bao nhiêu mục, tên mục, thư mục kết quả...
struct MockPlan {
    kind: JobKind,
    total: u32,
    extension: &'static str,
    output_dir: Option<PathBuf>,
    backup_dir: Option<PathBuf>,
}

impl MockPlan {
    fn for_request(request: &JobRequest) -> Self {
        let kind = request.kind();
        match request {
            JobRequest::NleConvert(r) => Self {
                kind,
                total: 24,
                extension: "mp4",
                output_dir: Some(r.project_dir.clone()),
                backup_dir: None,
            },
            JobRequest::Preset(r) => Self {
                kind,
                total: 18,
                extension: if r.mode == PresetMode::C1ToC1 {
                    "cos"
                } else {
                    "xmp"
                },
                output_dir: Some(r.source_dir.clone()),
                backup_dir: r
                    .mode
                    .has_offsets()
                    .then(|| r.source_dir.join(backup_folder_name())),
            },
            JobRequest::C1XmpMix(r) => Self {
                kind,
                total: 36,
                extension: "cos",
                output_dir: Some(r.cos_dir.clone()),
                backup_dir: None,
            },
        }
    }

    fn item_name(&self, index: u32) -> String {
        match self.kind {
            JobKind::NleConvert => format!("clip_{index:03}.{}", self.extension),
            JobKind::PresetConvert | JobKind::PresetAdjust => {
                format!("preset_{index:02}.{}", self.extension)
            }
            JobKind::C1XmpMix => format!("IMG_{index:04}.{}", self.extension),
        }
    }
}

fn backup_folder_name() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    format!("backup_{secs}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{FrameFormat, MixRequest, NleFormat, NleRequest, PresetRequest};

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
        });
        assert_eq!(
            fast().run(request, &progress).unwrap_err(),
            JobError::Cancelled
        );
    }
}
