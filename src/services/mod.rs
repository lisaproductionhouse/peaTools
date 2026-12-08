//! Lớp dữ liệu / xử lý. Giao diện KHÔNG gọi thẳng server hay file —
//! mọi thứ đi qua trait `Backend`. Hiện dùng `MockBackend`; khi nối logic thật
//! chỉ cần viết thêm một `impl Backend` rồi đổi một dòng trong `main.rs`.

mod mock;

use std::fmt;

use crate::domain::{Account, Notice, Pricing};

pub use mock::MockBackend;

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
