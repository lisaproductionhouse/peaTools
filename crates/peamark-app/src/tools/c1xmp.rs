//! Tab C1 → XMP (`start_c1_to_xmp_conversion`): đọc cả lô file `.cos`/`.xmp`, tính kết quả ngay trên máy (logic của
//! peaSuite, xem `peamark_core::tools::c1sync`) rồi ghi ra đĩa, sao lưu bản cũ trước khi ghi đè.
//!
//! Phí tính MỘT lần cho cả lô, theo hai cách tuỳ trường hợp:
//!
//! - C1 → LR có tick White Balance: Temperature/Tint do server tính (mô hình quy đổi vector nằm ở server), nên cả lô được
//!   gửi lên `c1_to_xmp.php` trong MỘT request và server trừ phí NGAY trong request đó (không có `deduct_balance.php`).
//!   Chỉ Temperature/Tint trong kết quả của server được dùng, mọi thông số khác tính ở máy.
//! - Mọi trường hợp còn lại chạy hoàn toàn trên máy và trừ phí qua `deduct_balance.php` (khoá `c1_xmp`) trước khi ghi
//!   file, như các công cụ Dọn dẹp/Lọc file/Dung lượng.
//!
//! Các bước: đọc toàn bộ file nguồn vào RAM (không đọc được file nào thì dừng, không tính phí) -> trừ phí -> tạo thư mục
//! xuất/sao lưu -> xử lý và ghi từng file -> ghi log sử dụng một lần cho cả lô.

use std::path::PathBuf;

use peamark_core::{
    i18n::{Lang, tr},
    service::Service,
    tools::{
        c1sync::{self, Plan},
        convert::{self as core, C1Checks, C1Mode, C1OffsetText, C1Offsets, ItemOutcome, Output, Writer},
        preset::PresetError,
    },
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
    /// C1 → LR: số file `.xmp` có sẵn đã được sao lưu trước khi bị ghi đè (hai chế độ kia luôn sao lưu và báo qua
    /// `out_dir`).
    pub backed_up: usize,
    /// C1 → LR: thư mục chứa các bản `.xmp` đã sao lưu (chỉ có thật khi `backed_up > 0`).
    pub backup_dir: PathBuf,
}

pub enum Event {
    /// C1 → LR có White Balance: đã đọc xong file nguồn, đang gửi `n` file lên server để tính White Balance.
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
    /// Nơi đặt bản gốc trước khi ghi đè. Hai chế độ ghi đè tại chỗ: chính `out_dir`. C1 → LR: thư mục con `backup_…` của
    /// `out_dir`, chỉ được tạo khi có file `.xmp` trùng tên cần sao lưu.
    pub backup_dir: PathBuf,
    /// Trừ phí và ghi log sử dụng. Khi White Balance tính ở server, phí do server trừ trong chính request chuyển đổi và
    /// ở đây chỉ dùng để ghi log; còn lại `charge` trừ qua `deduct_balance.php`.
    pub bill: Billing,
    pub lang: Lang,
}

/// Một dòng log (kiểu + chữ) cho kết quả của một file.
fn describe(lang: Lang, outcome: &ItemOutcome) -> (LogKind, String) {
    match outcome {
        ItemOutcome::Converted { src, dst, backed_up: false } => (LogKind::Success, format!("✅ {src}  ->  {dst}")),
        ItemOutcome::Converted { src, dst, backed_up: true } => {
            (LogKind::Success, fill(tr(lang, "msg_c1x_item_converted_backup"), &[("src", src), ("dst", dst)]))
        }
        ItemOutcome::Updated { name } => (LogKind::Success, fill(tr(lang, "msg_c1x_item_updated"), &[("name", name)])),
        ItemOutcome::ServerError { name, message } => {
            let reason = message.clone().unwrap_or_else(|| tr(lang, "msg_item_unknown_error").to_string());
            (LogKind::Error, format!("❌ {name}: {reason}"))
        }
        ItemOutcome::EmptyContent { name } => {
            (LogKind::Error, format!("❌ {name}: {}", tr(lang, "msg_conv_empty_result")))
        }
        ItemOutcome::BadName { name } => (LogKind::Error, format!("❌ {name}: {}", tr(lang, "msg_c1x_bad_name"))),
        ItemOutcome::NoServerWb { name } => {
            (LogKind::Error, format!("❌ {name}: {}", tr(lang, "msg_c1x_no_server_wb")))
        }
        ItemOutcome::Unprocessable { name, error } => {
            (LogKind::Error, format!("❌ {name}: {}", preset_error_text(lang, error)))
        }
        ItemOutcome::WriteFailed { name, error } => {
            (LogKind::Error, fill(tr(lang, "msg_c1x_write_fail"), &[("name", name), ("e", error)]))
        }
    }
}

/// Lý do một file không xử lý được, theo ngôn ngữ đang chọn.
fn preset_error_text(lang: Lang, error: &PresetError) -> String {
    match error {
        PresetError::Xml(e) => fill(tr(lang, "msg_c1x_err_xml"), &[("e", e)]),
        PresetError::MissingElement(what) => fill(tr(lang, "msg_c1x_err_element"), &[("what", what)]),
        PresetError::MissingAttribute(what) => fill(tr(lang, "msg_c1x_err_attr"), &[("what", what)]),
    }
}

/// Nội dung hộp thoại tổng kết (`_finish` của bản Python). C1 → LR thêm chỗ sao lưu khi có file `.xmp` cũ bị ghi đè.
pub fn summary_text(lang: Lang, summary: &Summary) -> String {
    let head = format!("{}: {}/{}", tr(lang, "msg_c1x_done"), summary.done_ok, summary.total);
    let dir = summary.out_dir.to_string_lossy();
    if summary.mode.needs_template() {
        if summary.backed_up == 0 {
            return format!("{head}\n{dir}");
        }
        format!("{head}\n{dir}\n{}:\n{}", tr(lang, "msg_c1x_backup_note"), summary.backup_dir.to_string_lossy())
    } else {
        format!("{head}\n{}:\n{dir}", tr(lang, "msg_c1x_backup_note"))
    }
}

/// Việc nền của nút BẮT ĐẦU XỬ LÝ (`_worker`).
pub fn run(svc: &Service, out: &ToolOut, job: Job) {
    let tool = ToolId::C1Xmp;
    let lang = job.lang;
    let finish = |result: Result<Summary, String>| out.send(ToolEvent::C1Xmp(Event::Finished(result)));

    // 1. Đọc toàn bộ file nguồn vào RAM. File lỗi được báo từng dòng rồi bỏ qua; không đọc được file nào thì dừng, chưa
    //    tính phí.
    let items = core::read_sources(job.mode, &job.folder, &job.names, |name, e| {
        let text = fill(tr(lang, "msg_c1x_read_fail"), &[("name", name), ("e", &e.to_string())]);
        out.log(tool, LogKind::Error, text, false);
    });
    if items.is_empty() {
        return finish(Err(tr(lang, "msg_c1x_nothing_readable").to_string()));
    }

    // 2. Trừ phí, xử lý và ghi. Mọi lỗi chung của lô từ đây là "lỗi lô" (cả dòng log lẫn hộp thoại).
    let total = job.names.len();
    let (mode, out_dir, backup_dir) = (job.mode, job.out_dir.clone(), job.backup_dir.clone());
    match process(svc, out, &job, &items) {
        Ok(done) => {
            finish(Ok(Summary { mode, done_ok: done.ok, total, out_dir, backed_up: done.backed_up, backup_dir }))
        }
        // Trừ phí thất bại: `charge` đã gửi hộp thoại lỗi, chỉ cần mở lại các nút.
        Err(RunError::Unpaid) => out.idle(tool),
        Err(RunError::Batch(text)) => {
            out.log(tool, LogKind::Error, fill(tr(lang, "msg_c1x_batch_error"), &[("e", &text)]), false);
            finish(Err(text));
        }
    }
}

/// Đếm kết quả của cả lô.
#[derive(Default)]
struct Done {
    /// Số file đã ghi thành công (`done_ok`).
    ok: usize,
    /// C1 → LR: số file `.xmp` có sẵn đã được sao lưu trước khi ghi đè.
    backed_up: usize,
}

enum RunError {
    /// Không trừ được phí (đã báo người dùng).
    Unpaid,
    /// Lỗi chung của lô (mạng, phản hồi sai, không tạo được thư mục...).
    Batch(String),
}

/// Trừ phí, xử lý và ghi từng file, rồi ghi log sử dụng. Trả số file đã ghi.
///
/// Giống Python, lỗi sau khi phí đã bị trừ (không tạo được thư mục, `results` sai kiểu) vẫn là lỗi của cả lô: số dư
/// đã được áp từ trước đó, và log sử dụng không được ghi.
fn process(svc: &Service, out: &ToolOut, job: &Job, items: &[core::BatchItem]) -> Result<Done, RunError> {
    let lang = job.lang;
    let file_count = items.len();
    let plan = Plan { mode: job.mode, checks: job.checks, offsets: job.offsets, template: job.template.as_deref() };

    let (server_reply, amounts) = if plan.needs_server_wb() {
        // C1 → LR có White Balance: cả lô lên server trong MỘT request, server trừ phí ngay trong request đó.
        out.send(ToolEvent::C1Xmp(Event::Sending { n: file_count }));
        let batch = core::batch_json(job.mode, &job.checks, &job.offsets, items, job.template.as_deref());
        let res = svc.convert_c1_batch(&job.bill.token, &batch).map_err(|e| RunError::Batch(e.to_string()))?;
        let deduction =
            core::check_response(&res).map_err(|failure| RunError::Batch(convert_failure_text(lang, failure)))?;
        let amounts = Amounts { gold: deduction.gold_deducted, coin: deduction.coin_deducted };
        out.send(ToolEvent::Deducted { token: job.bill.token.clone(), deduction });
        (Some(res), amounts)
    } else {
        let Some(amounts) = job.bill.charge(svc, out) else {
            return Err(RunError::Unpaid);
        };
        (None, amounts)
    };

    core::make_dirs(&job.out_dir).map_err(|e| RunError::Batch(e.to_string()))?;
    let server_results = match &server_reply {
        Some(res) => Some(core::parse_results(res).map_err(RunError::Batch)?),
        None => None,
    };

    let mut writer = Writer::new(Output {
        mode: job.mode,
        src_folder: &job.folder,
        out_dir: &job.out_dir,
        backup_dir: &job.backup_dir,
    });
    let mut done = Done::default();
    let mut record = |outcome: ItemOutcome| {
        if outcome.is_ok() {
            done.ok += 1;
        }
        if matches!(outcome, ItemOutcome::Converted { backed_up: true, .. }) {
            done.backed_up += 1;
        }
        let (kind, text) = describe(lang, &outcome);
        out.log(ToolId::C1Xmp, kind, text, false);
    };
    match &server_results {
        Some(results) => {
            for result in results {
                record(c1sync::process_with_server_wb(&plan, &mut writer, items, result));
            }
        }
        None => {
            for item in items {
                record(c1sync::process_local(&plan, &mut writer, item));
            }
        }
    }
    // Chỉ ghi log sử dụng MỘT lần cho cả lô.
    let details = json!({"mode": job.mode.code(), "file_count": file_count, "success_count": done.ok});
    job.bill.log_usage(svc, "C1 to XMP", &details, amounts);
    Ok(done)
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
    fn the_rotation_box_is_off_by_default_and_unticked_by_the_in_place_modes() {
        let mut state = C1xState::default();
        assert!(!state.checks.rotation);
        state.checks.rotation = true;
        state.select_mode(C1Mode::C1ToLr);
        assert!(state.checks.rotation);
        state.select_mode(C1Mode::LrToLr);
        assert!(!state.checks.rotation);
        state.select_mode(C1Mode::C1ToLr);
        assert!(!state.checks.rotation, "mở khoá nhưng không tự tick lại");
    }

    #[test]
    fn every_outcome_has_its_own_log_line() {
        let describe_vi = |outcome: ItemOutcome| describe(Lang::Vi, &outcome);
        let name = || "A.cos".to_string();
        assert_eq!(
            describe_vi(ItemOutcome::Converted { src: name(), dst: "A.xmp".into(), backed_up: false }),
            (LogKind::Success, "✅ A.cos  ->  A.xmp".to_string())
        );
        assert_eq!(
            describe_vi(ItemOutcome::Converted { src: name(), dst: "A.xmp".into(), backed_up: true }),
            (
                LogKind::Success,
                fill(tr(Lang::Vi, "msg_c1x_item_converted_backup"), &[("src", "A.cos"), ("dst", "A.xmp")])
            )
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
            describe_vi(ItemOutcome::NoServerWb { name: name() }),
            (LogKind::Error, format!("❌ A.cos: {}", tr(Lang::Vi, "msg_c1x_no_server_wb")))
        );
        let unprocessable = |error: PresetError| describe_vi(ItemOutcome::Unprocessable { name: name(), error });
        assert_eq!(
            unprocessable(PresetError::MissingAttribute("crs:Saturation".into())),
            (LogKind::Error, "❌ A.cos: Thiếu thuộc tính bắt buộc \"crs:Saturation\" trong file".to_string())
        );
        assert_eq!(
            unprocessable(PresetError::MissingElement("VAR")),
            (LogKind::Error, "❌ A.cos: Thiếu phần tử <VAR> trong file".to_string())
        );
        assert_eq!(
            unprocessable(PresetError::Xml("hỏng".into())),
            (LogKind::Error, "❌ A.cos: File không phải XML hợp lệ - hỏng".to_string())
        );
        assert_eq!(
            describe_vi(ItemOutcome::WriteFailed { name: name(), error: "đĩa đầy".into() }),
            (LogKind::Error, fill(tr(Lang::Vi, "msg_c1x_write_fail"), &[("name", "A.cos"), ("e", "đĩa đầy")]))
        );
        // Cùng một kết quả nhưng chữ theo ngôn ngữ đang chọn.
        let en = describe(Lang::En, &ItemOutcome::ServerError { name: name(), message: None });
        assert_eq!(en.1, "❌ A.cos: Unknown error");
        let en = describe(
            Lang::En,
            &ItemOutcome::Unprocessable { name: name(), error: PresetError::MissingAttribute("X".into()) },
        );
        assert_eq!(en.1, "❌ A.cos: Missing the required attribute \"X\"");
    }

    #[test]
    fn summary_text_mentions_the_backup_folder_when_originals_were_backed_up() {
        let done = tr(Lang::Vi, "msg_c1x_done");
        let note = tr(Lang::Vi, "msg_c1x_backup_note");
        let summary = Summary {
            mode: C1Mode::C1ToLr,
            done_ok: 2,
            total: 3,
            out_dir: PathBuf::from("out"),
            backed_up: 0,
            backup_dir: PathBuf::from("out/backup_x"),
        };
        // C1 → LR chỉ nhắc đến thư mục sao lưu khi thật sự có file `.xmp` cũ bị ghi đè.
        assert_eq!(summary_text(Lang::Vi, &summary), format!("{done}: 2/3\nout"));
        let with_backup = Summary { backed_up: 1, ..summary.clone() };
        assert_eq!(summary_text(Lang::Vi, &with_backup), format!("{done}: 2/3\nout\n{note}:\nout/backup_x"));
        // Hai chế độ ghi đè tại chỗ luôn sao lưu: `out_dir` chính là thư mục sao lưu.
        for mode in [C1Mode::C1ToC1, C1Mode::LrToLr] {
            let summary = Summary { mode, ..summary.clone() };
            assert_eq!(summary_text(Lang::Vi, &summary), format!("{done}: 2/3\n{note}:\nout"));
        }
    }
}
