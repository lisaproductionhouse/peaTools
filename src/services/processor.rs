//! Hợp đồng của bộ xử lý file. Giao diện chỉ biết trait `Processor`; bản thật là `engine::Engine`.

use std::path::PathBuf;

use super::ProgressHandle;
use crate::domain::{JobError, JobReport, JobRequest};

pub trait Processor: Send + Sync + 'static {
    /// Chạy một tác vụ. Được gọi trên luồng nền nên được phép chặn lâu.
    /// Nên gọi `progress.report(..)` đều đặn và dừng sớm khi `progress.is_cancelled()`.
    fn run(&self, request: JobRequest, progress: &ProgressHandle) -> Result<JobReport, JobError>;

    /// Mở Explorer và chọn sẵn các mục của lần quét dung lượng gần nhất. Được phép chặn (gọi ở
    /// luồng nền).
    fn reveal_in_explorer(&self, paths: &[PathBuf]) -> Result<(), JobError>;
}
