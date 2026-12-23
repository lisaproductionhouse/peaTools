//! Lớp dữ liệu / xử lý. Giao diện KHÔNG gọi thẳng server hay file —
//! mọi thứ đi qua các trait `Backend` (tài khoản, giá, thông báo, cài đặt) và `Processor` (xử lý file).
//!
//! `live` nối vào logic thật của crate `peatools-core`. `processor` (mock) chỉ còn phục vụ các màn hình
//! chưa ghép xong.

mod export;
mod live;
mod mock_data;
mod processor;
mod progress;

use std::path::PathBuf;
use std::sync::Arc;

use futures::channel::mpsc::UnboundedReceiver;

use crate::domain::{Account, Appearance, Lang, Notice, Pricing};

pub use export::write_text;
pub use processor::{MockProcessor, Processor};
pub use progress::ProgressHandle;

/// Trạng thái hiện có của phiên làm việc: tài khoản, bảng giá, thông báo, khoá cập nhật.
#[derive(Clone, Debug)]
pub struct Snapshot {
    /// `None` = chưa đăng nhập.
    pub account: Option<Account>,
    pub pricing: Pricing,
    pub notices: Vec<Notice>,
    /// Có giá trị = server báo có bản mới, các chức năng bị khoá; đây là trang tải về.
    pub update_url: Option<String>,
}

/// Kết quả một vòng đồng bộ với server. Dữ liệu mới đọc bằng `Backend::snapshot` (đọc ở luồng giao diện
/// để không ghi đè thao tác vừa xảy ra, vd. đăng xuất).
#[derive(Clone, Copy, Debug)]
pub struct SyncOutcome {
    /// `false` = không lấy được cấu hình (mất mạng, server lỗi).
    pub reached_server: bool,
    /// Server báo token không còn dùng được, phiên vừa bị đăng xuất.
    pub session_expired: bool,
}

/// Vì sao đăng nhập không thành.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoginError {
    /// Thiếu email hoặc mật khẩu.
    MissingInput,
    /// Server từ chối, kèm lời nhắn của server nếu có.
    Rejected(Option<String>),
    /// Không kết nối được hoặc phản hồi không đọc được.
    Network,
}

/// Lựa chọn đã lưu trên máy, đọc lúc mở ứng dụng.
#[derive(Clone, Debug)]
pub struct Preferences {
    pub lang: Lang,
    pub appearance: Appearance,
    pub minimize_to_tray: bool,
    /// Email đã nhớ (điền sẵn vào ô đăng nhập).
    pub saved_email: String,
}

pub trait Backend: Send + Sync + 'static {
    fn preferences(&self) -> Preferences;

    /// Trạng thái đang có trong máy, không gọi mạng.
    fn snapshot(&self) -> Snapshot;

    /// Có email + token đã nhớ để tự đăng nhập không.
    fn has_saved_login(&self) -> bool;

    /// Đăng nhập bằng mật khẩu. Chặn (gọi mạng) — chạy trên luồng nền.
    fn login(&self, email: &str, password: &str, remember: bool) -> Result<(), LoginError>;

    /// Tự đăng nhập bằng token đã nhớ. Chặn — chạy trên luồng nền.
    fn resume_login(&self) -> Result<(), LoginError>;

    fn logout(&self);

    /// Lấy cấu hình (giá, thông báo, bản mới) và số dư. Chặn — chạy trên luồng nền.
    fn sync(&self) -> SyncOutcome;

    /// Lưu ngôn ngữ; đang đăng nhập thì báo lên server (không chặn).
    fn set_lang(&self, lang: Lang);

    fn set_appearance(&self, appearance: Appearance);

    fn set_minimize_to_tray(&self, enabled: bool);

    fn autostart_enabled(&self) -> bool;

    fn set_autostart(&self, enabled: bool) -> Result<(), String>;

    /// Báo "dữ liệu vừa đổi" do luồng nền gây ra (vd. trừ phí khi chạy công cụ). Chỉ lấy được một lần.
    fn changes(&self) -> Option<UnboundedReceiver<()>>;
}

/// Toàn bộ dịch vụ mà giao diện cần. Tạo một lần ở `main.rs`.
#[derive(Clone)]
pub struct Services {
    pub backend: Arc<dyn Backend>,
    pub processor: Arc<dyn Processor>,
}

impl Services {
    /// Dịch vụ thật: config cục bộ ở `config_path` (và file cũ của bản Python nếu có), máy chủ PeaTools.
    pub fn live(config_path: PathBuf, legacy: Option<PathBuf>) -> Self {
        let core = Arc::new(live::LiveCore::new(
            config_path,
            legacy,
            live::default_service(),
        ));
        Self {
            backend: Arc::new(live::LiveBackend::new(core.clone())),
            processor: Arc::new(live::LiveProcessor::new(
                core,
                Arc::new(MockProcessor::new()),
            )),
        }
    }
}
