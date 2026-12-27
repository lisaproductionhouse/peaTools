//! Kiểu dữ liệu thuần của PeaTools — KHÔNG phụ thuộc GPUI.
//!
//! Giao diện chỉ đọc các kiểu này; logic xử lý thật (server, file...) sau này
//! cũng chỉ cần trả về đúng các kiểu này.

mod account;
mod capacity;
mod cleanup;
mod ext;
mod files;
mod jobs;
mod list;
mod nle;
mod notice;
mod params;
mod prefs;
mod preset;
mod pricing;
mod screen;
mod tree;

pub use account::{Account, Session, Wallet, XuExpiry};
pub use capacity::{
    CapacityKind, CapacityMode, CapacityPlan, LimitError, SizedItem, effective_limit,
    plan as plan_capacity,
};
pub use cleanup::{CleanAction, CleanOptions, JunkItem, JunkKind, KEEP_TYPES};
pub use ext::{RAW_EXTENSIONS, merge_extensions, parse_extensions};
pub use files::{ConflictPolicy, FilterSource, LogEntry, LogStatus, TransferMode};
pub use jobs::{
    CapacityScanRequest, CleanRequest, ConversionResult, FileFailure, JobError, JobKind,
    JobPayload, JobProgress, JobReport, JobRequest, ListRequest, MixRequest, NleRequest,
    PresetRequest, RelinkQuestion, RelinkSender, ScanJunkRequest, TransferRequest, UnsavedFile,
    UnsavedProject,
};
pub use list::{ExtensionFilter, ListFormat, ListMode};
pub use nle::{COMMON_FPS, FrameFormat, NleFormat, parse_fps};
pub use notice::{LocalizedText, Notice, NoticeLevel};
pub use params::{Adjustments, Param};
pub use prefs::{Appearance, Lang};
pub use preset::PresetMode;
pub use pricing::{Cost, Pricing};
pub use screen::Screen;
pub use tree::{TreeEntry, render_tree};
