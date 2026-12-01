//! Tab C1 → XMP: gửi cả lô file `.cos`/`.xmp` lên `c1_to_xmp.php` trong MỘT request rồi ghi kết quả ra đĩa
//! (`start_c1_to_xmp_conversion`).
//!
//! Server trừ phí một lần cho cả lô, ngay trong request này (không có `deduct_balance.php`). Các bước giống bản Python:
//! đọc toàn bộ file nguồn vào RAM -> gửi -> áp số dư -> tạo thư mục xuất/sao lưu -> ghi từng file -> ghi log sử dụng
//! một lần cho cả lô.

use std::path::PathBuf;

use peamark_core::{
    i18n::{Lang, tr},
    service::Service,
    tools::convert::{self as core, C1Checks, C1Mode, C1OffsetText, C1Offsets, ItemOutcome, Output},
};
use serde_json::json;

use super::{Amounts, Billing, LogBox, LogKind, PathCheck, PathKind, ToolEvent, ToolId, convert_failure_text, fill};
use crate::worker::ToolOut;

/// Biểu mẫu của tab (các biến `c1x_*` của bản Python).
#[derive(Default)]
pub struct C1xState {
    pub mode: C1Mode,
    pub folder: String,
    /// File XMP mẫu (chỉ dùng ở chế độ C1 → LR).
    pub template: String,
    pub folder_check: PathCheck,
    pub template_check: PathCheck,
    pub checks: C1Checks,
    pub offsets: C1OffsetText,
    pub busy: bool,
    /// Số file đã đọc xong và đang gửi lên server ("Đang gửi n file..."); `None` khi chưa tới bước đó.
    pub sending: Option<usize>,
    pub log: LogBox,
}

impl C1xState {
    /// Nút BẮT ĐẦU XỬ LÝ chỉ bấm được khi thư mục có thật và (chế độ C1 → LR) file mẫu có thật (`check_c1x_paths`).
    pub fn can_start(&mut self) -> bool {
        let folder_ok = self.folder_check.ok(&self.folder, PathKind::Dir);
        // Hai chế độ còn lại không cần file mẫu.
        let template_ok = !self.mode.needs_template() || self.template_check.ok(&self.template, PathKind::File);
        folder_ok && template_ok && !self.busy
    }

    /// Đổi chế độ (`c1x_toggle_mode`): ô bị khoá được bỏ tick và nút được kiểm tra lại đường dẫn.
    pub fn select_mode(&mut self, mode: C1Mode) {
        self.mode = mode;
        self.checks.on_mode_selected(mode);
        self.folder_check.forget();
        self.template_check.forget();
    }
}

/// Kết quả của cả lô khi không có lỗi chung.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Summary {
    pub mode: C1Mode,
    /// Số file đã ghi thành công (`done_ok`).
    pub done_ok: usize,
    /// Tổng số file nguồn trong thư mục (kể cả file không đọc được), như `total = len(src_files)`.
    pub total: usize,
    /// Thư mục xuất (C1 → LR) hoặc thư mục sao lưu (hai chế độ ghi đè tại chỗ).
    pub out_dir: PathBuf,
}

pub enum Event {
    /// Đã đọc xong file nguồn, đang gửi `n` file lên server.
    Sending { n: usize },
    /// Cả lô đã xong: `Err` là lỗi chung của lô (hiện hộp thoại lỗi), `Ok` là hộp thoại tổng kết.
    Finished(Result<Summary, String>),
}

pub struct Job {
    pub mode: C1Mode,
    pub folder: PathBuf,
    /// Tên các file nguồn trong `folder`, đã sắp xếp.
    pub names: Vec<String>,
    pub checks: C1Checks,
    pub offsets: C1Offsets,
    /// Nội dung file XMP mẫu (chỉ chế độ C1 → LR).
    pub template: Option<String>,
    /// C1 → LR: thư mục xuất người dùng chọn. Hai chế độ kia: thư mục sao lưu (sẽ được tạo).
    pub out_dir: PathBuf,
    /// Chỉ dùng để ghi log sử dụng: phí do server tính trong chính request chuyển đổi.
    pub bill: Billing,
    pub lang: Lang,
}

/// Một dòng log (kiểu + chữ) cho kết quả của một file.
fn describe(lang: Lang, outcome: &ItemOutcome) -> (LogKind, String) {
    match outcome {
        ItemOutcome::Converted { src, dst } => (LogKind::Success, format!("✅ {src}  ->  {dst}")),
        ItemOutcome::Updated { name } => (LogKind::Success, fill(tr(lang, "msg_c1x_item_updated"), &[("name", name)])),
        ItemOutcome::ServerError { name, message } => {
            let reason = message.clone().unwrap_or_else(|| tr(lang, "msg_item_unknown_error").to_string());
            (LogKind::Error, format!("❌ {name}: {reason}"))
        }
        ItemOutcome::EmptyContent { name } => {
            (LogKind::Error, format!("❌ {name}: {}", tr(lang, "msg_conv_empty_result")))
        }
        ItemOutcome::BadName { name } => (LogKind::Error, format!("❌ {name}: {}", tr(lang, "msg_c1x_bad_name"))),
        ItemOutcome::WriteFailed { name, error } => {
            (LogKind::Error, fill(tr(lang, "msg_c1x_write_fail"), &[("name", name), ("e", error)]))
        }
    }
}

/// Nội dung hộp thoại tổng kết (`_finish` của bản Python).
pub fn summary_text(lang: Lang, summary: &Summary) -> String {
    let head = format!("{}: {}/{}", tr(lang, "msg_c1x_done"), summary.done_ok, summary.total);
    let dir = summary.out_dir.to_string_lossy();
    if summary.mode.needs_template() {
        format!("{head}\n{dir}")
    } else {
        format!("{head}\n{}:\n{dir}", tr(lang, "msg_c1x_backup_note"))
    }
}

/// Việc nền của nút BẮT ĐẦU XỬ LÝ (`_worker`).
pub fn run(svc: &Service, out: &ToolOut, job: Job) {
    let tool = ToolId::C1Xmp;
    let lang = job.lang;
    let finish = |result: Result<Summary, String>| out.send(ToolEvent::C1Xmp(Event::Finished(result)));

    // 1. Đọc toàn bộ file nguồn vào RAM (`errors='ignore'`). File lỗi được báo từng dòng rồi bỏ qua.
    let items = core::read_items(&job.folder, &job.names, |name, e| {
        let text = fill(tr(lang, "msg_c1x_read_fail"), &[("name", name), ("e", &e.to_string())]);
        out.log(tool, LogKind::Error, text, false);
    });
    if items.is_empty() {
        return finish(Err(tr(lang, "msg_c1x_nothing_readable").to_string()));
    }
    out.send(ToolEvent::C1Xmp(Event::Sending { n: items.len() }));

    // 2. Gửi một request cho cả lô, 3. ghi kết quả. Mọi lỗi từ đây là "lỗi gửi lô" (cả dòng log lẫn hộp thoại).
    let total = job.names.len();
    let (mode, out_dir) = (job.mode, job.out_dir.clone());
    match send_batch(svc, out, job, items) {
        Ok(done_ok) => finish(Ok(Summary { mode, done_ok, total, out_dir })),
        Err(text) => {
            out.log(tool, LogKind::Error, fill(tr(lang, "msg_c1x_batch_error"), &[("e", &text)]), false);
            finish(Err(text));
        }
    }
}

/// Gửi lô, áp số dư mới, ghi từng file kết quả và ghi log sử dụng. Trả số file đã ghi thành công.
///
/// Giống Python, lỗi sau khi server đã trừ phí (không tạo được thư mục, `results` sai kiểu) vẫn là lỗi của cả lô: số dư
/// đã được áp từ trước đó, và log sử dụng không được ghi.
fn send_batch(svc: &Service, out: &ToolOut, job: Job, items: Vec<core::BatchItem>) -> Result<usize, String> {
    let lang = job.lang;
    let file_count = items.len();
    let batch = core::batch_json(job.mode, &job.checks, &job.offsets, items, job.template);
    let res = svc.convert_c1_batch(&job.bill.token, &batch).map_err(|e| e.to_string())?;
    let deduction = core::check_response(&res).map_err(|failure| convert_failure_text(lang, failure))?;
    let amounts = Amounts { gold: deduction.gold_deducted, coin: deduction.coin_deducted };
    out.send(ToolEvent::Deducted { token: job.bill.token.clone(), deduction });

    core::make_dirs(&job.out_dir).map_err(|e| e.to_string())?;
    let results = core::parse_results(&res)?;
    let output = Output { mode: job.mode, src_folder: &job.folder, out_dir: &job.out_dir };
    let mut done_ok = 0;
    for item in &results {
        let outcome = core::apply_item(&output, item);
        if outcome.is_ok() {
            done_ok += 1;
        }
        let (kind, text) = describe(lang, &outcome);
        out.log(ToolId::C1Xmp, kind, text, false);
    }
    // Chỉ ghi log sử dụng MỘT lần cho cả lô.
    let details = json!({"mode": job.mode.code(), "file_count": file_count, "success_count": done_ok});
    job.bill.log_usage(svc, "C1 to XMP", &details, amounts);
    Ok(done_ok)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn start_button_checks_the_folder_and_only_c1_to_lr_checks_the_template() {
        let dir = tempfile::tempdir().unwrap();
        let template = dir.path().join("mau.xmp");
        std::fs::write(&template, "x").unwrap();

        let mut state = C1xState { folder: dir.path().to_string_lossy().into_owned(), ..C1xState::default() };
        assert_eq!(state.mode, C1Mode::C1ToLr, "chế độ mặc định");
        assert!(!state.can_start(), "C1 → LR cần file mẫu");
        // Chế độ ghi đè tại chỗ không cần file mẫu; đổi chế độ thì kiểm tra lại ngay (như `c1x_toggle_mode`).
        state.select_mode(C1Mode::C1ToC1);
        assert!(state.can_start());
        state.select_mode(C1Mode::C1ToLr);
        assert!(!state.can_start());
        state.template = template.to_string_lossy().into_owned();
        assert!(state.can_start());
        state.busy = true;
        assert!(!state.can_start(), "đang chạy thì khoá nút");
        state.busy = false;
        state.folder = dir.path().join("khong_co").to_string_lossy().into_owned();
        assert!(!state.can_start(), "thư mục không có thật");
    }

    #[test]
    fn selecting_a_mode_unticks_the_locked_boxes_and_never_ticks_them_again() {
        let mut state = C1xState::default();
        assert_eq!(state.checks, C1Checks::default());
        state.select_mode(C1Mode::C1ToC1);
        assert!(!state.checks.wb && state.checks.brightness);
        state.select_mode(C1Mode::LrToLr);
        assert!(!state.checks.wb && !state.checks.brightness, "ô được mở khoá nhưng không tự tick lại");
        state.select_mode(C1Mode::C1ToLr);
        assert!(!state.checks.wb && !state.checks.brightness);
    }

    #[test]
    fn every_outcome_has_its_own_log_line() {
        let describe_vi = |outcome: ItemOutcome| describe(Lang::Vi, &outcome);
        let name = || "A.cos".to_string();
        assert_eq!(
            describe_vi(ItemOutcome::Converted { src: name(), dst: "A.xmp".into() }),
            (LogKind::Success, "✅ A.cos  ->  A.xmp".to_string())
        );
        assert_eq!(
            describe_vi(ItemOutcome::Updated { name: name() }),
            (LogKind::Success, fill(tr(Lang::Vi, "msg_c1x_item_updated"), &[("name", "A.cos")]))
        );
        assert_eq!(
            describe_vi(ItemOutcome::ServerError { name: name(), message: Some("File hỏng".into()) }),
            (LogKind::Error, "❌ A.cos: File hỏng".to_string())
        );
        assert_eq!(
            describe_vi(ItemOutcome::ServerError { name: name(), message: None }),
            (LogKind::Error, format!("❌ A.cos: {}", tr(Lang::Vi, "msg_item_unknown_error")))
        );
        assert_eq!(
            describe_vi(ItemOutcome::EmptyContent { name: name() }),
            (LogKind::Error, format!("❌ A.cos: {}", tr(Lang::Vi, "msg_conv_empty_result")))
        );
        assert_eq!(
            describe_vi(ItemOutcome::BadName { name: "../x".into() }),
            (LogKind::Error, format!("❌ ../x: {}", tr(Lang::Vi, "msg_c1x_bad_name")))
        );
        assert_eq!(
            describe_vi(ItemOutcome::WriteFailed { name: name(), error: "đĩa đầy".into() }),
            (LogKind::Error, fill(tr(Lang::Vi, "msg_c1x_write_fail"), &[("name", "A.cos"), ("e", "đĩa đầy")]))
        );
        // Cùng một kết quả nhưng chữ theo ngôn ngữ đang chọn.
        let en = describe(Lang::En, &ItemOutcome::ServerError { name: name(), message: None });
        assert_eq!(en.1, "❌ A.cos: Unknown error");
    }

    #[test]
    fn summary_text_mentions_the_backup_folder_only_for_in_place_modes() {
        let done = tr(Lang::Vi, "msg_c1x_done");
        let summary = Summary { mode: C1Mode::C1ToLr, done_ok: 2, total: 3, out_dir: PathBuf::from("out") };
        assert_eq!(summary_text(Lang::Vi, &summary), format!("{done}: 2/3\nout"));
        for mode in [C1Mode::C1ToC1, C1Mode::LrToLr] {
            let summary = Summary { mode, ..summary.clone() };
            let note = tr(Lang::Vi, "msg_c1x_backup_note");
            assert_eq!(summary_text(Lang::Vi, &summary), format!("{done}: 2/3\n{note}:\nout"));
        }
    }
}
