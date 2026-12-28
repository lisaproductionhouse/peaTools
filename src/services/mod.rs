//! Lớp dữ liệu / xử lý. Giao diện KHÔNG gọi thẳng server hay file —
//! mọi thứ đi qua các trait `Backend` (tài khoản, giá, thông báo) và `Processor` (xử lý file).
//! `Backend` = `Server` (app-api), `Processor` = `Billed` (trừ phí) bọc `engine`.

mod billed;
mod engine;
mod explorer;
mod export;
mod processor;
mod progress;
mod server;
mod studio;

use std::sync::Arc;

use crate::domain::{Account, Appearance, Lang, Notice, Pricing};

pub use billed::Billed;
pub use export::write_text;
pub use processor::Processor;
pub use progress::{FileQuestion, ProgressHandle};
pub use server::Server;

/// Ảnh chụp trạng thái từ server: tài khoản + số dư, bảng giá, thông báo.
#[derive(Clone, Debug)]
pub struct Snapshot {
    /// `None`: chưa đăng nhập.
    pub account: Option<Account>,
    pub pricing: Pricing,
    pub notices: Vec<Notice>,
    /// Máy chủ bắt cập nhật: địa chỉ tải bản mới.
    pub update_url: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoginError {
    /// Chưa nhập email hoặc mật khẩu.
    Missing,
    Rejected(Option<String>),
    Connection(String),
    BadResponse,
}

/// Tài khoản, giá và thông báo. Hàm có gọi mạng đều chặn: gọi ở luồng nền.
pub trait Backend: Send + Sync + 'static {
    /// Đăng nhập lại bằng phiên đã lưu (không có thì chỉ tải cấu hình).
    fn restore(&self) -> Result<(), LoginError>;
    fn login(&self, email: &str, password: &str, remember: bool) -> Result<(), LoginError>;
    fn sign_out(&self);
    /// Đồng bộ giá, thông báo, số dư. `false` nếu không liên lạc được máy chủ.
    fn sync(&self) -> bool;
    /// Trạng thái hiện tại, không gọi mạng.
    fn snapshot(&self) -> Snapshot;
    /// Tăng mỗi khi trạng thái đổi (kể cả sau khi trừ phí).
    fn revision(&self) -> u64;
    /// Email của lần "ghi nhớ đăng nhập" trước.
    fn saved_email(&self) -> String;
    fn lang(&self) -> Lang;
    fn set_lang(&self, lang: Lang);
    /// Cài đặt đã lưu: giao diện sáng/tối và "thu xuống khay khi đóng".
    fn appearance(&self) -> Appearance;
    fn set_appearance(&self, appearance: Appearance);
    fn minimize_to_tray(&self) -> bool;
    fn set_minimize_to_tray(&self, on: bool);
}

#[derive(Clone)]
pub struct Services {
    pub backend: Arc<dyn Backend>,
    pub processor: Arc<dyn Processor>,
}

impl Services {
    pub fn new() -> Self {
        let server = Arc::new(Server::new());
        Self {
            processor: Arc::new(Billed::new(server.clone())),
            backend: server,
        }
    }
}
