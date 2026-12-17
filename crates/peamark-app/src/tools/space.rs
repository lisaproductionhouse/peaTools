//! Tab Dung lượng (`run_optimize` của bản Python): chọn các file/thư mục vừa với dung lượng đĩa.

use std::sync::Arc;

use peamark_core::{
    i18n::{Lang, tr},
    service::Service,
    tools::space::{self as core, ExplorerTask, LimitError, PoolItem, SpaceScan},
};
use serde_json::json;

use super::{Billing, LogKind, ToolEvent, ToolId};
use crate::worker::ToolOut;

/// Hạn mức và số đã dùng mặc định của biểu mẫu.
pub const DEFAULT_LIMIT: &str = "14.8";
pub const DEFAULT_MINUS: &str = "0";

/// Hàm mở Explorer và chọn file (chạy trên luồng nền vì phải chờ cửa sổ hiện ra).
pub type RevealFn = Arc<dyn Fn(&[ExplorerTask]) -> Result<(), String> + Send + Sync>;

pub struct SpaceState {
    /// Các ô thư mục nguồn; luôn có ít nhất một ô.
    pub dirs: Vec<String>,
    pub include_dirs: bool,
    pub include_video: bool,
    pub include_raw: bool,
    pub include_image: bool,
    /// `true`: Lần lượt (mặc định, đứng trước trên thanh chọn); `false`: Tổ hợp.
    pub sequential: bool,
    pub start_file: String,
    pub minus: String,
    pub limit: String,
    pub busy: bool,
    pub log: super::LogBox,
    /// Các mục đang được chọn (`all_selected_data_opt`), theo thứ tự hiển thị.
    pub selected: Vec<PoolItem>,
}

impl SpaceState {
    pub fn new(dir: &str) -> SpaceState {
        SpaceState {
            dirs: vec![dir.to_string()],
            include_dirs: true,
            include_video: false,
            include_raw: false,
            include_image: false,
            sequential: true,
            start_file: String::new(),
            minus: DEFAULT_MINUS.to_string(),
            limit: DEFAULT_LIMIT.to_string(),
            busy: false,
            log: super::LogBox::default(),
            selected: Vec::new(),
        }
    }
}

pub enum Event {
    /// Kết quả chọn: các mục được chọn theo thứ tự hiển thị và tổng dung lượng.
    Picked { items: Vec<PoolItem>, total: u64 },
    /// Không mở được Explorer.
    RevealFailed(String),
}

/// Lỗi nhập hạn mức -> khoá chữ của hộp thoại ("Invalid value!" và "Limit too large!").
pub fn limit_error_key(e: LimitError) -> &'static str {
    match e {
        LimitError::Invalid => "msg_invalid_value",
        LimitError::TooLarge => "msg_limit_too_large",
    }
}

/// Dữ liệu một lần "QUÉT & TÍNH TOÁN", chụp từ biểu mẫu lúc bấm nút.
pub struct Job {
    pub scan: SpaceScan,
    pub limit_bytes: u64,
    pub sequential: bool,
    /// Nội dung ô hạn mức đúng như người dùng nhập (đưa vào log sử dụng).
    pub limit_text: String,
    pub bill: Billing,
    pub lang: Lang,
}

/// Quét -> (không có gì thì dừng, không tính phí) -> trừ phí -> chọn -> kết quả -> log sử dụng.
pub fn run(svc: &Service, out: &ToolOut, job: Job) {
    let Job { scan, limit_bytes, sequential, limit_text, bill, lang } = job;
    let tool = ToolId::Space;

    let pool = core::scan_pool(&scan);
    if pool.is_empty() {
        out.log(tool, LogKind::Hint, tr(lang, "msg_no_valid_files"), true);
        out.idle(tool);
        return;
    }
    // Chế độ Tổ hợp cần bảng nhớ lớn khi quá nhiều file và hạn mức rất lớn: báo trước khi trừ phí.
    if core::check_select(&pool, limit_bytes, sequential).is_err() {
        out.log(tool, LogKind::Error, tr(lang, "msg_knapsack_too_big"), true);
        out.idle(tool);
        return;
    }
    let Some(amounts) = bill.charge(svc, out) else {
        out.idle(tool);
        return;
    };
    let Ok(selection) = core::select(&pool, limit_bytes, sequential) else {
        out.log(tool, LogKind::Error, tr(lang, "msg_knapsack_too_big"), true);
        out.idle(tool);
        return;
    };

    let items: Vec<PoolItem> = selection.picked.iter().map(|&i| pool[i].clone()).collect();
    let files_selected = items.len();
    out.send(ToolEvent::Space(Event::Picked { items, total: selection.total }));
    out.idle(tool);

    let details = json!({
        "limit_gb": limit_text,
        "sequential_mode": sequential,
        "start_file": scan.start_stem,
        "files_selected": files_selected,
    });
    bill.log_usage(svc, "optimize", &details, amounts);
}

/// "MỞ EXPLORER & CHỌN": mở từng thư mục và chọn các mục đã tính được.
pub fn reveal(out: &ToolOut, reveal: &RevealFn, items: &[PoolItem]) {
    let tasks = core::explorer_tasks(items);
    if let Err(e) = reveal(&tasks) {
        out.send(ToolEvent::Space(Event::RevealFailed(e)));
    }
    out.idle(ToolId::Space);
}
