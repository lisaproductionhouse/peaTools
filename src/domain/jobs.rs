//! Yêu cầu / tiến độ / kết quả của các tác vụ xử lý file.
//! Giao diện tạo `JobRequest`, `Processor` (services) thực thi và trả về `JobReport`.

use std::fmt;
use std::path::PathBuf;
use std::time::Duration;

use super::{FrameFormat, NleFormat, Param, PresetMode};

// Mock chưa đọc hết các trường này; bộ xử lý thật sẽ dùng chúng.
#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct NleRequest {
    pub source: NleFormat,
    pub target: NleFormat,
    pub project_dir: PathBuf,
    pub fps: f64,
    pub frame_format: FrameFormat,
    pub relink_video: bool,
}

// Mock chưa đọc hết các trường này; bộ xử lý thật sẽ dùng chúng.
#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct PresetRequest {
    pub mode: PresetMode,
    pub source_dir: PathBuf,
    /// Thông số đang bật + giá trị bù trừ (rỗng ở chế độ LR → C1).
    pub offsets: Vec<(Param, f64)>,
}

// Mock chưa đọc hết các trường này; bộ xử lý thật sẽ dùng chúng.
#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct MixRequest {
    pub cos_dir: PathBuf,
    pub template_xmp: PathBuf,
    /// Thông số cần lấy từ `.cos` + giá trị bù trừ thêm.
    pub params: Vec<(Param, f64)>,
}

#[derive(Clone, Debug)]
pub enum JobRequest {
    NleConvert(NleRequest),
    Preset(PresetRequest),
    C1XmpMix(MixRequest),
}

/// Loại kết quả — giao diện dùng để chọn đúng câu chữ.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobKind {
    NleConvert,
    PresetConvert,
    PresetAdjust,
    C1XmpMix,
}

impl JobRequest {
    pub fn kind(&self) -> JobKind {
        match self {
            JobRequest::NleConvert(_) => JobKind::NleConvert,
            JobRequest::Preset(request) if request.mode.has_offsets() => JobKind::PresetAdjust,
            JobRequest::Preset(_) => JobKind::PresetConvert,
            JobRequest::C1XmpMix(_) => JobKind::C1XmpMix,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JobProgress {
    pub done: u32,
    pub total: u32,
    pub message: String,
}

impl JobProgress {
    /// 0.0 – 100.0
    pub fn percent(&self) -> f32 {
        if self.total == 0 {
            0.0
        } else {
            self.done as f32 / self.total as f32 * 100.0
        }
    }
}

#[derive(Clone, Debug)]
pub struct JobReport {
    pub kind: JobKind,
    pub processed: u32,
    pub skipped: u32,
    pub output_dir: Option<PathBuf>,
    pub backup_dir: Option<PathBuf>,
    pub elapsed: Duration,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JobError {
    Cancelled,
    /// Processor thật dùng khi xử lý lỗi (mock không bao giờ lỗi).
    #[allow(dead_code)]
    Failed(String),
}

impl fmt::Display for JobError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            JobError::Cancelled => f.write_str("cancelled"),
            JobError::Failed(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for JobError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_handles_empty_and_partial_progress() {
        assert_eq!(JobProgress::default().percent(), 0.0);
        let progress = JobProgress {
            done: 1,
            total: 4,
            message: String::new(),
        };
        assert_eq!(progress.percent(), 25.0);
    }

    #[test]
    fn preset_kind_depends_on_mode() {
        let request = |mode| {
            JobRequest::Preset(PresetRequest {
                mode,
                source_dir: PathBuf::from("."),
                offsets: Vec::new(),
            })
        };
        assert_eq!(request(PresetMode::LrToC1).kind(), JobKind::PresetConvert);
        assert_eq!(request(PresetMode::C1ToC1).kind(), JobKind::PresetAdjust);
    }
}
