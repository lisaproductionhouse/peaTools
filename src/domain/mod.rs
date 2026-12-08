//! Kiểu dữ liệu thuần của PeaTools — KHÔNG phụ thuộc GPUI.
//!
//! Giao diện chỉ đọc các kiểu này; logic xử lý thật (server, file...) sau này
//! cũng chỉ cần trả về đúng các kiểu này.

mod account;
mod notice;
mod prefs;
mod pricing;
mod screen;

pub use account::{Account, Session, Wallet};
pub use notice::{LocalizedText, Notice, NoticeLevel};
pub use prefs::{Appearance, Lang};
pub use pricing::{Cost, Pricing};
pub use screen::Screen;
