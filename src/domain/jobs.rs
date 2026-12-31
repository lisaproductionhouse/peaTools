//! Yêu cầu / tiến độ / kết quả của các tác vụ xử lý file.
//! Giao diện tạo `JobRequest`, `Processor` (services) thực thi và trả về `JobReport`.

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use super::{
    CapacityKind, CleanAction, ConflictPolicy, ExtensionFilter, FilterSource, FrameFormat,
    JunkItem, JunkKind, ListMode, LogEntry, NleFormat, Param, PresetMode, SizedItem, TransferMode,
};

// Ba yêu cầu cần máy chủ (NLE, Preset, C1 → XMP) chưa được bộ xử lý đọc tới.

#[derive(Clone, Debug)]
pub struct NleRequest {
    pub source: NleFormat,
    pub target: NleFormat,
    pub project_dir: PathBuf,
    #[allow(dead_code)]
    pub fps: f64,
    pub frame_format: FrameFormat,
    pub relink_video: bool,
    /// FPS đúng như người dùng nhập ("23.976").
    pub fps_text: String,
    /// Nơi lưu kết quả (XML hoặc dự án CapCut).
    pub out_dir: PathBuf,
}

/// Nguồn preset của một lần chạy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PresetSource {
    /// Đơn lẻ: đúng một file.
    File(PathBuf),
    /// Hàng loạt: mọi file đúng loại trong thư mục.
    Folder(PathBuf),
}

#[derive(Clone, Debug)]
pub struct PresetRequest {
    pub mode: PresetMode,
    pub source: PresetSource,
    /// Thông số đang bật + giá trị bù trừ (rỗng ở chế độ LR → C1).
    pub offsets: Vec<(Param, f64)>,
}

#[derive(Clone, Debug)]
pub struct MixRequest {
    pub cos_dir: PathBuf,
    pub template_xmp: PathBuf,
    /// Nơi lưu các file `.xmp` (gợi ý theo thư mục .cos, người dùng đổi được).
    pub out_dir: PathBuf,
    /// Chép cả góc xoay.
    pub rotation: bool,
    /// Thông số cần lấy từ `.cos` + giá trị bù trừ thêm.
    pub params: Vec<(Param, f64)>,
}

/// Liệt kê tên file hoặc vẽ cây thư mục (màn hình List).
#[derive(Clone, Debug)]
pub struct ListRequest {
    pub project_dir: PathBuf,
    /// Lọc theo đuôi hoặc lấy mọi file.
    pub filter: ExtensionFilter,
    /// Danh sách tên file phẳng hay cây thư mục (duyệt cả thư mục con).
    pub mode: ListMode,
}

/// Lọc & sao chép / di chuyển file (màn hình Files).
#[derive(Clone, Debug)]
pub struct TransferRequest {
    pub source_dir: PathBuf,
    pub dest_dir: PathBuf,
    /// `None` = lấy toàn bộ file khớp đuôi.
    pub filter: Option<FilterSource>,
    /// Bật = so khớp cả đuôi file; tắt = chỉ so tên gốc.
    pub exact_ext: bool,
    /// Lọc theo đuôi hoặc lấy mọi file.
    pub extensions: ExtensionFilter,
    pub on_conflict: ConflictPolicy,
    pub mode: TransferMode,
}

/// Quét file rác (màn hình Dọn dẹp).
#[derive(Clone, Debug)]
pub struct ScanJunkRequest {
    pub project_dir: PathBuf,
    pub kind: JunkKind,
}

/// Dời / xóa các file rác đã chọn.
#[derive(Clone, Debug)]
pub struct CleanRequest {
    pub project_dir: PathBuf,
    pub action: CleanAction,
    /// Đường dẫn tương đối so với `project_dir`.
    pub items: Vec<String>,
}

/// Quét danh sách mục + dung lượng (màn hình Dung lượng).
#[derive(Clone, Debug)]
pub struct CapacityScanRequest {
    pub sources: Vec<PathBuf>,
    pub kind: CapacityKind,
    /// Rỗng = dùng đuôi mặc định của loại đã chọn.
    pub extensions: Vec<String>,
    /// Lựa chọn lúc bấm QUÉT, chỉ dùng để ghi log sử dụng.
    pub limit_text: String,
    pub limit_bytes: Option<u64>,
    pub sequential: bool,
    pub start: String,
}

#[derive(Clone, Debug)]
pub enum JobRequest {
    NleConvert(NleRequest),
    Preset(PresetRequest),
    C1XmpMix(MixRequest),
    ListFiles(ListRequest),
    Transfer(TransferRequest),
    ScanJunk(ScanJunkRequest),
    Clean(CleanRequest),
    ScanCapacity(CapacityScanRequest),
}

/// Loại kết quả — giao diện dùng để chọn đúng câu chữ.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobKind {
    NleConvert,
    PresetConvert,
    PresetAdjust,
    C1XmpMix,
    ListFiles,
    Transfer,
    ScanJunk,
    CleanMove,
    CleanDelete,
    ScanCapacity,
}

impl JobRequest {
    pub fn kind(&self) -> JobKind {
        match self {
            JobRequest::NleConvert(_) => JobKind::NleConvert,
            JobRequest::Preset(request) if request.mode.has_offsets() => JobKind::PresetAdjust,
            JobRequest::Preset(_) => JobKind::PresetConvert,
            JobRequest::C1XmpMix(_) => JobKind::C1XmpMix,
            JobRequest::ListFiles(_) => JobKind::ListFiles,
            JobRequest::Transfer(_) => JobKind::Transfer,
            JobRequest::ScanJunk(_) => JobKind::ScanJunk,
            JobRequest::Clean(request) => match request.action {
                CleanAction::MoveToDelete => JobKind::CleanMove,
                CleanAction::DeletePermanently => JobKind::CleanDelete,
            },
            JobRequest::ScanCapacity(_) => JobKind::ScanCapacity,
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

/// Dữ liệu kèm theo kết quả (danh sách tên, nhật ký, file rác...). Nằm trong `Arc` nên
/// sao chép `JobReport` rất rẻ ngay cả khi có hàng nghìn dòng.
#[derive(Clone, Debug, Default)]
pub enum JobPayload {
    #[default]
    Empty,
    Names(Vec<String>),
    /// Cây thư mục đã vẽ sẵn dạng văn bản (kiểu "Cây thư mục" của màn hình List).
    Tree(String),
    Log(Vec<LogEntry>),
    Junk(Vec<JunkItem>),
    Items(Vec<SizedItem>),
}

#[derive(Clone, Debug)]
pub struct JobReport {
    pub kind: JobKind,
    pub processed: u32,
    pub skipped: u32,
    pub output_dir: Option<PathBuf>,
    pub backup_dir: Option<PathBuf>,
    pub elapsed: Duration,
    pub payload: Arc<JobPayload>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JobError {
    Cancelled,
    Failed(String),
    /// Lỗi có câu chữ riêng theo ngôn ngữ giao diện.
    Known(Reason),
    /// Đã trừ phí nhưng không ghi được vào thư mục nguồn: nội dung nằm ở `dir`.
    Unsaved {
        count: u32,
        dir: PathBuf,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// Chức năng cần máy chủ, chưa nối.
    NeedsServer,
    FilterListEmpty,
    FilterListNotText,
    SameFolder,
    /// Thư mục nguồn không có file nào thuộc các đuôi đã chọn.
    NothingToScan,
    /// Bù trừ không làm preset nào thay đổi (nên không trừ phí).
    NothingToChange,
    /// Chỉ bù WB / Tint mà style không lưu sẵn (nên không trừ phí).
    NoStoredWhiteBalance,
    NotSignedIn,
    UpdateRequired,
    /// Máy chủ không cho trừ phí mà không nói lý do.
    PayFailed,
}

impl fmt::Display for JobError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            JobError::Cancelled => f.write_str("cancelled"),
            JobError::Failed(message) => f.write_str(message),
            JobError::Known(reason) => write!(f, "{reason:?}"),
            JobError::Unsaved { count, dir } => write!(f, "{count} -> {}", dir.display()),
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
    fn kind_depends_on_mode_and_action() {
        let preset = |mode| {
            JobRequest::Preset(PresetRequest {
                mode,
                source: PresetSource::Folder(PathBuf::from(".")),
                offsets: Vec::new(),
            })
        };
        assert_eq!(preset(PresetMode::LrToC1).kind(), JobKind::PresetConvert);
        assert_eq!(preset(PresetMode::C1ToC1).kind(), JobKind::PresetAdjust);

        let clean = |action| {
            JobRequest::Clean(CleanRequest {
                project_dir: PathBuf::from("."),
                action,
                items: Vec::new(),
            })
        };
        assert_eq!(clean(CleanAction::MoveToDelete).kind(), JobKind::CleanMove);
        assert_eq!(
            clean(CleanAction::DeletePermanently).kind(),
            JobKind::CleanDelete
        );
    }
}
