//! Hợp đồng giữa giao diện và phần xử lý file. Bản thật: `services::live`.

use std::path::{Path, PathBuf};

use super::ProgressHandle;
use crate::domain::{FrameFormat, JobError, JobReport, JobRequest, UnsavedFile, UnsavedProject};

pub trait Processor: Send + Sync + 'static {
    /// Chạy một tác vụ. Được gọi trên luồng nền nên được phép chặn lâu.
    /// Nên gọi `progress.report(..)` đều đặn và dừng sớm khi `progress.is_cancelled()`.
    fn run(&self, request: JobRequest, progress: &ProgressHandle) -> Result<JobReport, JobError>;

    /// Chọn các mục trong Windows Explorer.
    fn reveal_in_explorer(&self, paths: &[PathBuf]) -> Result<(), JobError>;

    /// Ghi lại các file đã trả phí nhưng chưa ghi được; trả về những file vẫn chưa ghi được.
    fn save_unsaved(&self, files: Vec<UnsavedFile>) -> Vec<UnsavedFile>;

    /// FPS và NDF/DF đọc từ project CapCut, để điền sẵn (như bản cũ).
    fn nle_autofill(&self, capcut_folder: &Path) -> Option<(String, FrameFormat)>;

    /// Thư mục và tên gợi ý cho hộp "Lưu thành…" của file XML.
    fn nle_suggest_xml(&self, capcut_folder: &Path) -> (PathBuf, String);

    /// Lưu lại kết quả NLE chưa lưu được; trả về nơi đã lưu.
    fn save_project(&self, project: &UnsavedProject) -> Result<PathBuf, String>;
}
