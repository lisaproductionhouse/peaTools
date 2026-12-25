//! Yêu cầu / tiến độ / kết quả của các tác vụ xử lý file.
//! Giao diện tạo `JobRequest`, `Processor` (services) thực thi và trả về `JobReport`.

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use super::{
    CapacityKind, CapacityMode, CleanAction, CleanOptions, ConflictPolicy, ExtensionFilter,
    FilterSource, FrameFormat, JunkItem, JunkKind, ListMode, LogEntry, NleFormat, Param,
    PresetMode, SizedItem, TransferMode,
};

// Mock chưa đọc hết các trường của các yêu cầu bên dưới; bộ xử lý thật sẽ dùng chúng.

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

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct PresetRequest {
    pub mode: PresetMode,
    pub source_dir: PathBuf,
    /// Thông số đang bật + giá trị bù trừ (rỗng ở chế độ LR → C1).
    pub offsets: Vec<(Param, f64)>,
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct MixRequest {
    pub cos_dir: PathBuf,
    pub template_xmp: PathBuf,
    /// Thông số cần lấy từ `.cos` + giá trị bù trừ thêm.
    pub params: Vec<(Param, f64)>,
    /// Lấy cả góc xoay của ảnh trong Capture One.
    pub rotation: bool,
    /// Thư mục lưu file `.xmp` (người dùng chọn khi bấm chạy).
    pub output_dir: PathBuf,
}

/// Một file xử lý không được, kèm lý do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileFailure {
    pub name: String,
    pub reason: String,
}

/// Kết quả đã chuyển đổi (và trả phí) nhưng chưa ghi được ra đĩa; giữ lại để lưu lại, không gọi server lần nữa.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnsavedFile {
    pub folder: PathBuf,
    pub backup_dir: PathBuf,
    pub name: String,
    pub content: String,
}

/// Kết quả chuyển preset / trộn XMP.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConversionResult {
    pub failures: Vec<FileFailure>,
    pub unsaved: Vec<UnsavedFile>,
}

/// Liệt kê tên file hoặc vẽ cây thư mục (màn hình List).
#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct ListRequest {
    pub project_dir: PathBuf,
    /// Lọc theo đuôi hoặc lấy mọi file.
    pub filter: ExtensionFilter,
    /// Danh sách tên file phẳng hay cây thư mục (duyệt cả thư mục con).
    pub mode: ListMode,
}

/// Lọc & sao chép / di chuyển file (màn hình Files).
#[allow(dead_code)]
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
#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct ScanJunkRequest {
    pub project_dir: PathBuf,
    pub kind: JunkKind,
    pub options: CleanOptions,
}

/// Dời / xóa các file rác đã chọn.
#[derive(Clone, Debug)]
pub struct CleanRequest {
    pub project_dir: PathBuf,
    pub action: CleanAction,
    /// Các mục đã chọn từ kết quả quét.
    pub items: Vec<JunkItem>,
}

/// Quét danh sách mục + dung lượng (màn hình Dung lượng).
#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct CapacityScanRequest {
    pub sources: Vec<PathBuf>,
    pub kinds: Vec<CapacityKind>,
    /// Đuôi quét thêm ngoài các loại đã chọn (chữ thường, không dấu chấm).
    pub extensions: Vec<String>,
    /// Cách chọn và hạn mức lúc bấm quét: để kiểm tra trước khi trừ phí và ghi log sử dụng.
    pub mode: CapacityMode,
    /// Byte, đã trừ phần "Dùng".
    pub limit: u64,
    /// Nguyên văn ô "Giới hạn" (ghi log).
    pub limit_text: String,
    /// "Bắt đầu từ" (rỗng nếu không dùng).
    pub from: String,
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
    Conversion(ConversionResult),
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
    fn kind_depends_on_mode_and_action() {
        let preset = |mode| {
            JobRequest::Preset(PresetRequest {
                mode,
                source_dir: PathBuf::from("."),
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
