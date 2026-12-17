//! Tab Dọn dẹp (`run_clean`, `move_to_predel` nay là `move_to_trash`, `delete_clean_files` của bản Python).
//!
//! Chỉ nút QUÉT tính phí và ghi log. Sau khi dời file vào Trash hoặc xoá vĩnh viễn, danh sách được quét lại MIỄN
//! PHÍ và không ghi log (bản Python gọi lại `run_clean()` nên trừ phí lần nữa; người dùng đã chọn sửa điểm này).

use peamark_core::{
    i18n::{Lang, tr},
    service::Service,
    tools::clean::{self as core, CleanMode, CleanParams, CleanScan, KeepExts},
};
use serde_json::json;

use super::{Billing, LogBox, LogKind, ToolEvent, ToolId, fill};
use crate::worker::ToolOut;

pub struct CleanState {
    pub dir: String,
    pub mode: CleanMode,
    pub keep: KeepExts,
    /// "Giữ file sửa cuối" (mặc định bật).
    pub dup_newest: bool,
    /// "Xóa đuôi thừa" (mặc định bật).
    pub dup_rename: bool,
    pub busy: bool,
    pub log: LogBox,
    /// Kết quả quét gần nhất: `all_selected_data_clean` và `files_to_rename`.
    pub scan: CleanScan,
}

impl CleanState {
    pub fn new(dir: &str) -> CleanState {
        CleanState {
            dir: dir.to_string(),
            mode: CleanMode::Sidecar,
            keep: KeepExts::default(),
            dup_newest: true,
            dup_rename: true,
            busy: false,
            log: LogBox::default(),
            scan: CleanScan::default(),
        }
    }

    /// Có file để dời/xoá và không đang chạy việc khác.
    pub fn can_act(&self) -> bool {
        !self.busy && !self.scan.files.is_empty()
    }
}

pub enum Event {
    /// Kết quả quét (hoặc quét lại sau khi dời/xoá).
    Scanned(CleanScan),
}

/// Việc cần làm trên luồng nền.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// QUÉT: trừ phí, quét, ghi log sử dụng.
    Scan,
    /// Dời vào Trash rồi quét lại (miễn phí).
    MoveToTrash,
    /// Xoá vĩnh viễn rồi quét lại (miễn phí).
    Delete,
}

pub struct Job {
    pub action: Action,
    pub params: CleanParams,
    /// Danh sách đã quét, dùng cho dời/xoá.
    pub scan: CleanScan,
    pub bill: Billing,
    pub lang: Lang,
}

pub fn run(svc: &Service, out: &ToolOut, job: Job) {
    let Job { action, params, scan, bill, lang } = job;
    let tool = ToolId::Clean;

    match action {
        Action::Scan => {
            let Some(amounts) = bill.charge(svc, out) else {
                out.idle(tool);
                return;
            };
            let found = core::scan(&params);
            let files_found = found.files.len();
            out.send(ToolEvent::Clean(Event::Scanned(found)));
            out.idle(tool);
            let details = json!({"mode": params.mode.code(), "files_found": files_found});
            bill.log_usage(svc, "clean", &details, amounts);
        }
        Action::MoveToTrash | Action::Delete => {
            if action == Action::MoveToTrash {
                core::move_to_trash(&scan);
            } else {
                core::delete_files(&scan);
            }
            // `run_clean()` của Python quét lại ngay (sau khi kiểm tra thư mục còn tồn tại).
            if !core::is_dir(&params.dir.to_string_lossy()) {
                out.log(tool, LogKind::Error, tr(lang, "msg_invalid_dir"), true);
                out.send(ToolEvent::Clean(Event::Scanned(CleanScan::default())));
            } else {
                out.send(ToolEvent::Clean(Event::Scanned(core::scan(&params))));
            }
            out.idle(tool);
        }
    }
}

/// Ghi kết quả quét vào log: dòng tiêu đề rồi từng file (`run_clean`).
pub fn write_scan_log(log: &mut LogBox, lang: Lang, scan: &CleanScan) {
    let header = fill(
        tr(lang, "msg_clean_found"),
        &[("n", &scan.files.len().to_string()), ("mb", &core::format_mb(scan.total_size))],
    );
    log.write(LogKind::Header, &header, true);
    for f in &scan.files {
        log.write(LogKind::Plain, &format!(" • {}", f.name), false);
    }
}
