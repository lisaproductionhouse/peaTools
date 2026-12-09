//! Hai tab của nhóm file: Tạo list (nút XUẤT .TXT, tức "TẠO LIST" / `run_build_list` của bản Python, và nút SAO CHÉP) và
//! Lọc file (ba nút lọc RAW, `_execute_smart_sync`).
//!
//! Bản Python để cả hai trong một tab nên dùng chung một thư mục dự án, một bộ đuôi file (hai chế độ lọc "theo thư mục"
//! và "tự động quét" đọc đúng các ô đuôi file của "TẠO LIST") và một ô log. Bản này tách thành hai tab, mỗi tab một thư
//! mục dự án (`FilterState::list_dir`, `filter_dir`), một bộ đuôi file (`ExtPick`) và một ô log riêng theo yêu cầu của
//! chủ dự án; lọc RAW chỉ đọc thư mục và bộ đuôi file của tab Lọc file, TẠO LIST chỉ đọc của tab Tạo list. Hai tab chỉ
//! còn chung cờ "đang chạy" (`FilterState::busy`).
//!
//! Chỉ tab Tạo list tính phí và ghi log sử dụng, và cả hai nút của nó (XUẤT .TXT, SAO CHÉP) tính như nhau. Lọc RAW chạy
//! qua ba giai đoạn vì cần người dùng xen vào:
//!
//! 0. THEO TXT mở hộp chọn file .txt và THEO THƯ MỤC mở hộp chọn thư mục khách trả về ngay khi bấm nút
//!    (`PeaMarkApp::click_sync`), trước cả giai đoạn 1: bản Python quét RAW rồi mới hỏi, nên hộp chọn đến muộn (thư mục
//!    lớn) hoặc không đến (dự án không có RAW). Huỷ hộp chọn thì dừng im lặng, chưa tạo gì. Điều đã chọn đi theo
//!    `Start::Txt` / `Start::Folder` vào giai đoạn 1. TỰ ĐỘNG QUÉT không hỏi gì.
//! 1. `prepare` (luồng nền): tạo `Selects`, quét RAW, rồi đi tiếp luôn sang giai đoạn 2 (cả ba chế độ đã có đủ thứ cần
//!    hỏi).
//! 2. `match_requests` (luồng nền): thu thập yêu cầu, chấm điểm, ghi báo cáo; có file hợp lệ thì dừng để hỏi xác nhận
//!    (`Event::ConfirmMove`).
//! 3. `move_files` (luồng nền): di chuyển có tiến trình.

use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

use peamark_core::{
    i18n::{Lang, tr},
    service::Service,
    tools::filter::{self as core, ListFormat, MoveSummary, Prepared, Project},
};
use serde_json::json;

use super::{Billing, LogBox, LogKind, ToolEvent, ToolId, fill};
use crate::worker::ToolOut;

/// Ba cách lấy danh sách ảnh khách chọn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncMode {
    /// Từ thư mục khách trả về.
    Folder,
    /// Từ file TXT.
    Txt,
    /// Tự quét ảnh trong chính dự án.
    Image,
}

/// Thanh tiến trình khi di chuyển file.
pub struct Progress {
    pub done: usize,
    pub total: usize,
    pub text: String,
    /// Thời điểm (giây của `PeaMarkApp::clock`) ẩn thanh tiến trình; `None` là đang chạy.
    pub hide_at: Option<f64>,
}

impl Progress {
    pub fn fraction(&self) -> f32 {
        if self.total == 0 { 0.0 } else { self.done as f32 / self.total as f32 }
    }
}

/// Danh sách đã chấm điểm, chờ người dùng xác nhận di chuyển.
pub struct PendingMove {
    pub project: Project,
    pub candidates: Vec<PathBuf>,
}

/// Bộ chọn đuôi file của một tab: các ô tick theo thứ tự `core::BUILD_EXTS` (`build_ext_vars` của bản Python) và ô nhập
/// đuôi tay (`entry_custom_ext`). Mỗi tab có một bộ riêng, khởi đầu giống nhau (chỉ tick `.JPG`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtPick {
    pub ticks: [bool; core::BUILD_EXTS.len()],
    pub custom: String,
}

impl Default for ExtPick {
    /// Chỉ tick `.JPG` (`core::DEFAULT_CHECKED_EXT`), ô nhập tay trống.
    fn default() -> Self {
        let mut ticks = [false; core::BUILD_EXTS.len()];
        for (tick, ext) in ticks.iter_mut().zip(core::BUILD_EXTS) {
            *tick = ext == core::DEFAULT_CHECKED_EXT;
        }
        ExtPick { ticks, custom: String::new() }
    }
}

impl ExtPick {
    /// Đuôi file đang chọn: các ô đã tick (viết hoa) rồi các đuôi nhập tay.
    pub fn selected(&self) -> Vec<String> {
        let checked: Vec<&str> =
            core::BUILD_EXTS.iter().zip(self.ticks).filter(|(_, on)| *on).map(|(ext, _)| *ext).collect();
        core::collect_exts(&checked, &self.custom)
    }
}

/// Trạng thái của hai tab Tạo list và Lọc file: chung cờ "đang chạy", riêng thư mục dự án, bộ đuôi file và log.
pub struct FilterState {
    /// Thư mục dự án của tab Tạo list (`tools_dir_var` của bản Python): ô nhập của tab đó, thư mục mà XUẤT .TXT và SAO
    /// CHÉP liệt kê.
    pub list_dir: String,
    /// Đuôi file của tab Tạo list: những đuôi mà XUẤT .TXT và SAO CHÉP liệt kê.
    pub list_exts: ExtPick,
    /// Kiểu ngăn cách giữa các tên file trong danh sách của tab Tạo list (mặc định mỗi file một hàng, như Python).
    pub list_format: ListFormat,
    /// Thư mục dự án của tab Lọc file: ô nhập của tab đó, thư mục mà ba nút lọc RAW làm việc.
    pub filter_dir: String,
    /// Đuôi file của tab Lọc file: đuôi ảnh khách chọn mà hai chế độ "theo thư mục" và "tự động quét" tìm.
    pub filter_exts: ExtPick,
    /// Một việc của một trong hai tab đang chạy: nút của cả hai tab bị khoá.
    pub busy: bool,
    /// Log của tab Lọc file (`txt_tools` của bản Python, phần Lọc RAW).
    pub log: LogBox,
    /// Log của tab Tạo list.
    pub list_log: LogBox,
    pub progress: Option<Progress>,
    pub pending: Option<PendingMove>,
}

impl FilterState {
    /// Hai tab khởi đầu với cùng thư mục `dir` (thư mục làm việc hiện tại, như `tools_dir_var` của bản Python), rồi mỗi
    /// tab đổi thư mục của riêng mình mà không ảnh hưởng tab kia.
    pub fn new(dir: &str) -> FilterState {
        FilterState {
            list_dir: dir.to_string(),
            list_exts: ExtPick::default(),
            list_format: ListFormat::default(),
            filter_dir: dir.to_string(),
            filter_exts: ExtPick::default(),
            busy: false,
            log: LogBox::default(),
            list_log: LogBox::default(),
            progress: None,
            pending: None,
        }
    }
}

pub enum Event {
    /// Có file hợp lệ: hỏi "Di chuyển N file?".
    ConfirmMove {
        project: Project,
        candidates: Vec<PathBuf>,
    },
    Progress {
        done: usize,
        total: usize,
        name: String,
    },
    Moved(MoveSummary),
    /// Danh sách của nút SAO CHÉP đã sẵn sàng: giao diện đưa chữ này vào clipboard (`Context::copy_text`).
    CopyList(String),
}

// ---------------------------------------------------------------------------------------------------------------
// TẠO LIST
// ---------------------------------------------------------------------------------------------------------------

/// Nơi danh sách đi tới: nút XUẤT .TXT ghi file `<tên thư mục>.txt`, nút SAO CHÉP chép vào clipboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListTarget {
    File,
    Clipboard,
}

pub struct BuildJob {
    pub dir: PathBuf,
    pub exts: Vec<String>,
    /// Kiểu ngăn cách đang chọn (`FilterState::list_format`), dùng cho cả file lẫn clipboard.
    pub format: ListFormat,
    pub target: ListTarget,
    pub bill: Billing,
    pub lang: Lang,
}

/// Trừ phí rồi xuất danh sách: ghi `<tên thư mục>.txt` (XUẤT .TXT) hoặc chép vào clipboard (SAO CHÉP), theo `job.target`.
///
/// Hai nút đi cùng một quy trình (kiểm tra đầu vào ở `click_*`, trừ phí `tools`, quét thư mục, log sử dụng "Build
/// List") và cùng một nội dung (`ListFormat::join`); chỉ khác nơi nhận danh sách. Giống bản Python: tính phí ngay cả khi
/// không có file nào khớp, và chỉ ghi log sử dụng khi xuất được danh sách.
pub fn build_list(svc: &Service, out: &ToolOut, job: BuildJob) {
    let BuildJob { dir, exts, format, target, bill, lang } = job;
    let tool = ToolId::BuildList;
    let Some(amounts) = bill.charge(svc, out) else {
        out.idle(tool);
        return;
    };
    // `Ok(Some(dòng báo thành công))`, `Ok(None)` khi không có file nào khớp, `Err(dòng báo lỗi)`.
    let result: Result<Option<String>, String> = match target {
        ListTarget::File => match core::build_list(&dir, &exts, format) {
            Ok(path) => Ok(path.map(|path| fill(tr(lang, "msg_list_created"), &[("path", &path.to_string_lossy())]))),
            Err(e) => Err(fill(tr(lang, "msg_write_error"), &[("e", &e.to_string())])),
        },
        ListTarget::Clipboard => match core::list_names(&dir, &exts) {
            Ok(names) if names.is_empty() => Ok(None),
            Ok(names) => {
                // Clipboard thuộc luồng giao diện: gửi chữ về đó rồi mới báo thành công.
                out.send(ToolEvent::Filter(Event::CopyList(format.join(&names))));
                Ok(Some(fill(tr(lang, "msg_list_copied"), &[("n", &names.len().to_string())])))
            }
            Err(e) => Err(fill(tr(lang, "msg_project_error"), &[("e", &e.to_string())])),
        },
    };
    match result {
        Ok(Some(done)) => {
            out.log(tool, LogKind::Success, done, true);
            out.idle(tool);
            bill.log_usage(svc, "Build List", &json!({"extensions": exts}), amounts);
        }
        Ok(None) => {
            out.log(tool, LogKind::Hint, tr(lang, "msg_list_empty"), true);
            out.idle(tool);
        }
        Err(text) => {
            out.log(tool, LogKind::Error, text, true);
            out.idle(tool);
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Lọc RAW
// ---------------------------------------------------------------------------------------------------------------

/// Chế độ lọc kèm những gì giao diện đã có sẵn khi bắt đầu giai đoạn 1.
pub enum Start {
    /// THEO TXT: file TXT đã chọn ngay khi bấm nút (hộp chọn mở trước khi quét RAW), nên quét xong là đi tiếp luôn.
    Txt(PathBuf),
    /// THEO THƯ MỤC: thư mục khách trả về đã chọn ngay khi bấm nút (hộp chọn mở trước khi quét RAW), nên quét xong là đi
    /// tiếp luôn.
    Folder(PathBuf),
    /// TỰ ĐỘNG QUÉT: đọc ảnh khách ngay trong dự án, không hỏi gì.
    Image,
}

pub struct PrepareJob {
    pub dir: PathBuf,
    pub start: Start,
    pub exts: Vec<String>,
    pub lang: Lang,
}

/// Giai đoạn 1: cấu hình dự án (tạo `Selects`), quét RAW, kiểm tra đuôi file (chỉ TỰ ĐỘNG QUÉT, xem bên trong).
pub fn prepare(out: &ToolOut, job: PrepareJob) {
    let PrepareJob { dir, start, exts, lang } = job;
    let tool = ToolId::Filter;
    let prepared = match core::prepare(&dir) {
        Ok(p) => p,
        Err(e) => {
            out.log(tool, LogKind::Error, fill(tr(lang, "msg_project_error"), &[("e", &e.to_string())]), true);
            out.idle(tool);
            return;
        }
    };
    if prepared.raws.is_empty() {
        out.log(tool, LogKind::Error, tr(lang, "msg_no_raw_found"), true);
        out.idle(tool);
        return;
    }
    // Chế độ TXT lấy danh sách ảnh từ file TXT nên không cần đuôi file. Chế độ thư mục cần, nhưng đã được kiểm tra ngay khi
    // bấm nút, trước khi mở hộp chọn thư mục (`PeaMarkApp::click_sync`): chỉ còn TỰ ĐỘNG QUÉT kiểm tra ở đây, sau khi quét.
    if matches!(start, Start::Image) && exts.is_empty() {
        out.log(tool, LogKind::Error, tr(lang, "msg_pick_ext"), true);
        out.idle(tool);
        return;
    }
    match start {
        Start::Txt(path) => match_requests(out, MatchJob { prepared, source: Source::Txt(path), exts, dir, lang }),
        Start::Folder(folder) => {
            match_requests(out, MatchJob { prepared, source: Source::Folder(folder), exts, dir, lang });
        }
        Start::Image => match_requests(out, MatchJob { prepared, source: Source::Project, exts, dir, lang }),
    }
}

/// Nơi lấy danh sách ảnh khách chọn.
pub enum Source {
    Txt(PathBuf),
    Folder(PathBuf),
    /// Quét chính thư mục dự án.
    Project,
}

pub struct MatchJob {
    pub prepared: Prepared,
    pub source: Source,
    pub exts: Vec<String>,
    /// Thư mục dự án (nơi ghi báo cáo).
    pub dir: PathBuf,
    pub lang: Lang,
}

/// Giai đoạn 2: thu thập yêu cầu, chấm điểm, ghi báo cáo lỗi/trùng, rồi xin xác nhận di chuyển.
pub fn match_requests(out: &ToolOut, job: MatchJob) {
    let MatchJob { prepared, source, exts, dir, lang } = job;
    let tool = ToolId::Filter;

    let requests = match &source {
        Source::Txt(path) => match core::requests_from_txt(path) {
            Ok(requests) => requests,
            Err(e) => {
                out.log(tool, LogKind::Error, fill(tr(lang, "msg_txt_read_error"), &[("e", &e.to_string())]), true);
                out.idle(tool);
                return;
            }
        },
        Source::Folder(folder) => core::requests_from_folder(folder, &exts),
        Source::Project => core::requests_from_project(&prepared.project, &exts),
    };
    if requests.is_empty() {
        out.log(tool, LogKind::Error, tr(lang, "msg_no_requests"), true);
        out.idle(tool);
        return;
    }

    let plan = core::plan_matches(&requests, &prepared.raws);
    if !plan.errors.is_empty() {
        match core::write_report(&dir, &plan.errors) {
            Ok(path) => {
                let text = fill(
                    tr(lang, "msg_sync_errors"),
                    &[("n", &plan.errors.len().to_string()), ("path", &path.to_string_lossy())],
                );
                out.log(tool, LogKind::Error, text, false);
            }
            Err(e) => {
                out.log(tool, LogKind::Error, fill(tr(lang, "msg_write_error"), &[("e", &e.to_string())]), false);
            }
        }
    }
    if plan.candidates.is_empty() {
        // Python xoá log ở đây (làm mất luôn dòng báo cáo vừa ghi); giữ lại dòng đó nếu có.
        out.log(tool, LogKind::Error, tr(lang, "msg_nothing_to_move"), plan.errors.is_empty());
        out.idle(tool);
        return;
    }
    out.send(ToolEvent::Filter(Event::ConfirmMove { project: prepared.project, candidates: plan.candidates }));
}

pub struct MoveJob {
    pub project: Project,
    pub candidates: Vec<PathBuf>,
}

/// Giai đoạn 3: di chuyển RAW và sidecar vào `Selects`, báo tiến trình.
pub fn move_files(out: &ToolOut, job: MoveJob) {
    let MoveJob { project, candidates } = job;
    let mut last_sent: Option<Instant> = None;
    let summary = core::move_candidates(&project, &candidates, |done, total, name| {
        // Không đẩy từng file một khi có hàng nghìn file: tối đa ~25 lần cập nhật mỗi giây.
        let due = last_sent.is_none_or(|t| t.elapsed() >= Duration::from_millis(40));
        if due || done == total {
            last_sent = Some(Instant::now());
            out.send(ToolEvent::Filter(Event::Progress { done, total, name: name.to_string() }));
        }
    });
    out.send(ToolEvent::Filter(Event::Moved(summary)));
    out.idle(ToolId::Filter);
}
