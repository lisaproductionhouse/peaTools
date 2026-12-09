//! Kiểu dữ liệu thuần của PeaTools — KHÔNG phụ thuộc GPUI.
//!
//! Giao diện chỉ đọc các kiểu này; logic xử lý thật (server, file...) sau này
//! cũng chỉ cần trả về đúng các kiểu này.

mod account;
mod jobs;
mod nle;
mod notice;
mod params;
mod prefs;
mod preset;
mod pricing;
mod screen;

pub use account::{Account, Session, Wallet, XuExpiry};
pub use jobs::{
    JobError, JobKind, JobProgress, JobReport, JobRequest, MixRequest, NleRequest, PresetRequest,
};
pub use nle::{COMMON_FPS, FrameFormat, NleFormat, parse_fps};
pub use notice::{LocalizedText, Notice, NoticeLevel};
pub use params::{Adjustments, Param};
pub use prefs::{Appearance, Lang};
pub use preset::PresetMode;
pub use pricing::{Cost, Pricing};
pub use screen::Screen;
