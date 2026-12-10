//! Lớp dữ liệu / xử lý. Giao diện KHÔNG gọi thẳng server hay file —
//! mọi thứ đi qua các trait `Backend` (tài khoản, giá, thông báo) và `Processor` (xử lý file).
//! Hiện dùng bản mock; khi nối logic thật chỉ cần viết thêm `impl` rồi đổi `Services::mock()`.

mod export;
mod mock;
mod mock_data;
mod processor;
mod progress;

use std::fmt;
use std::sync::Arc;

use crate::domain::{Account, Notice, Pricing};

pub use export::write_text;
pub use mock::MockBackend;
pub use mock_data::sample_file_log;
pub use processor::{MockProcessor, Processor};
pub use progress::ProgressHandle;

/// Ảnh chụp trạng thái từ server: tài khoản + số dư, bảng giá, thông báo.
#[derive(Clone, Debug)]
pub struct Snapshot {
    pub account: Account,
    pub pricing: Pricing,
    pub notices: Vec<Notice>,
}

#[derive(Clone, Debug)]
pub struct BackendError(String);

impl BackendError {
    /// Backend thật dùng khi gọi server thất bại (mock không bao giờ lỗi).
    #[allow(dead_code)]
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for BackendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for BackendError {}

pub trait Backend: Send + Sync + 'static {
    /// Lấy trạng thái mới nhất từ server.
    /// Được gọi trên luồng nền nên được phép chặn (I/O, mạng...).
    fn fetch_snapshot(&self) -> Result<Snapshot, BackendError>;
}

/// Toàn bộ dịch vụ mà giao diện cần. Tạo một lần ở `main.rs`.
#[derive(Clone)]
pub struct Services {
    pub backend: Arc<dyn Backend>,
    pub processor: Arc<dyn Processor>,
}

impl Services {
    pub fn mock() -> Self {
        Self {
            backend: Arc::new(MockBackend::new()),
            processor: Arc::new(MockProcessor::new()),
        }
    }
}
