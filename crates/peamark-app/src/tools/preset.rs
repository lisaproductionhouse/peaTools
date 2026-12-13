//! Tab Preset: ba chế độ chuyển đổi thuần tuý, cả ba chỉ cần chọn thư mục nguồn (không dùng file XMP mẫu).
//!
//! - LR → C1 (`convert_via_php` của bản Python, nhưng cho cả thư mục): gửi từng file Lightroom (`.xmp`, `.lrtemplate`)
//!   lên `lr_xmp_to_c1.php`, nhận nội dung `.costyle` và ghi ngay cạnh file nguồn. Server trừ phí NGAY trong từng request
//!   chuyển đổi (không có `deduct_balance.php`) và trả số dư mới trong phản hồi, nên mỗi file được trừ phí và ghi log sử
//!   dụng riêng, đúng như một lần chuyển đổi một file của bản trước.
//! - C1 → C1 và LR → LR: cộng bù trừ thẳng vào các file `.cos`/`.xmp` trong thư mục. Chạy bằng bộ máy lô của
//!   [`super::c1xmp`] (đọc nguyên văn, sao lưu bản gốc vào `backup_…`, ghi đè đúng chỗ cũ, trừ phí một lần cho cả lô).

use std::path::PathBuf;

use peamark_core::{
    i18n::{Lang, tr},
    service::Service,
    tools::{
        convert::{self as core, C1Checks, C1OffsetText, PresetMode},
        pytext,
    },
};
use serde_json::json;

use super::{
    Amounts, Billing, LogBox, LogKind, PathCheck, PathKind, ToolEvent, ToolId, c1xmp, convert_failure_text, fill,
};
use crate::worker::ToolOut;

/// Một file `.costyle` đã được server chuyển đổi (và trừ phí) nhưng chưa ghi được ra đĩa.
///
/// Bản Python vứt kết quả trong trường hợp đó, người dùng phải trả phí lần nữa. Ở đây kết quả được giữ lại để lưu lại bằng
/// nút "LƯU LẠI KẾT QUẢ" mà không gọi server thêm lần nào.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unsaved {
    /// Thư mục nguồn, cũng là nơi đặt file `.costyle`.
    pub folder: PathBuf,
    /// Nơi đặt `.costyle` cũ trước khi bị ghi đè.
    pub backup_dir: PathBuf,
    /// Tên file `.costyle` cần ghi trong `folder`.
    pub name: String,
    pub content: String,
}

/// Biểu mẫu của tab (cùng một ô thư mục nguồn cho cả ba chế độ).
#[derive(Default)]
pub struct PresetState {
    pub mode: PresetMode,
    pub folder: String,
    pub folder_check: PathCheck,
    /// Ô tick và ô bù trừ của hai chế độ sửa tại chỗ (LR → C1 không có thông số).
    pub checks: C1Checks,
    pub offsets: C1OffsetText,
    pub busy: bool,
    pub log: LogBox,
    /// LR → C1: các file đã trừ phí nhưng chưa ghi được ra đĩa.
    pub unsaved: Vec<Unsaved>,
}

impl PresetState {
    /// Nút bắt đầu chỉ bấm được khi thư mục nguồn có thật và công cụ đang rảnh.
    pub fn can_start(&mut self) -> bool {
        let folder_ok = self.folder_check.ok(&self.folder, PathKind::Dir);
        folder_ok && !self.busy
    }

    /// Đổi chế độ (`c1x_toggle_mode` của bản Python): ô bị khoá ở chế độ mới được bỏ tick.
    pub fn select_mode(&mut self, mode: PresetMode) {
        self.mode = mode;
        if let Some(batch) = mode.batch_mode() {
            self.checks.on_mode_selected(batch);
        }
    }
}

/// Kết quả của cả lô LR → C1.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LrSummary {
    pub folder: PathBuf,
    /// Nơi đặt `.costyle` cũ trước khi bị ghi đè (chỉ có thật khi `backed_up > 0`).
    pub backup_dir: PathBuf,
    /// Số file đã chuyển đổi và ghi ra đĩa.
    pub done_ok: usize,
    /// Tổng số file Lightroom trong thư mục (kể cả file không đọc được hay bị server từ chối).
    pub total: usize,
    /// Số file `.costyle` có sẵn đã được sao lưu trước khi bị ghi đè.
    pub backed_up: usize,
    /// Các file đã trừ phí nhưng chưa ghi được.
    pub unsaved: Vec<Unsaved>,
}

pub enum Event {
    /// LR → C1: cả lô đã xong. `error` là lý do dừng giữa chừng hoặc không làm được gì (hiện hộp thoại lỗi); không có thì
    /// hiện hộp thoại tổng kết.
    LrFinished { summary: LrSummary, error: Option<String> },
    /// Hai chế độ sửa tại chỗ: cùng sự kiện với bộ máy lô của tab C1 → XMP Mix.
    Batch(c1xmp::Event),
}

pub struct LrJob {
    pub folder: PathBuf,
    /// Tên các file Lightroom trong `folder`, đã sắp xếp.
    pub names: Vec<String>,
    /// Nơi đặt `.costyle` cũ trước khi bị ghi đè (thư mục `backup_…` trong `folder`, chỉ được tạo khi cần).
    pub backup_dir: PathBuf,
    /// Chỉ dùng để ghi log sử dụng: phí do server tính trong chính request chuyển đổi.
    pub bill: Billing,
    pub lang: Lang,
}

/// Dòng log của một file đã chuyển đổi và ghi xong.
fn converted_line(lang: Lang, src: &str, dst: &str, backed_up: bool) -> String {
    if backed_up {
        fill(tr(lang, "msg_preset_item_backup"), &[("src", src), ("dst", dst)])
    } else {
        format!("✅ {src}  ->  {dst}")
    }
}

/// Nội dung hộp thoại tổng kết của LR → C1: cùng khuôn với tab C1 → XMP Mix (số file xong/tổng, nơi ghi, nơi sao lưu), thêm
/// một dòng cảnh báo khi có file đã trừ phí mà chưa ghi được (nút "LƯU LẠI KẾT QUẢ" ghi lại các file đó).
pub fn lr_summary_text(lang: Lang, summary: &LrSummary) -> String {
    let head = format!("{}: {}/{}", tr(lang, "msg_c1x_done"), summary.done_ok, summary.total);
    let dir = summary.folder.to_string_lossy();
    let mut text = format!("{head}\n{dir}");
    if summary.backed_up > 0 {
        text.push_str(&format!("\n{}:\n{}", tr(lang, "msg_c1x_backup_note"), summary.backup_dir.to_string_lossy()));
    }
    if !summary.unsaved.is_empty() {
        text.push_str(&format!("\n\n⚠ {}", tr(lang, "msg_lr_unsaved")));
    }
    text
}

/// Việc nền của nút CHUYỂN ĐỔI ở chế độ LR → C1.
///
/// Với từng file, theo thứ tự của bản Python: đọc file -> gửi -> áp số dư -> ghi file -> ghi log sử dụng. File lỗi (không
/// đọc được, server từ chối) được báo một dòng rồi bỏ qua, các file sau vẫn chạy. Lỗi mạng hoặc phản hồi không đọc được
/// thì dừng cả lô: các file sau gần như chắc chắn cũng lỗi và mỗi file phải đợi hết thời gian chờ.
pub fn run_lr(svc: &Service, out: &ToolOut, job: LrJob) {
    let LrJob { folder, names, backup_dir, bill, lang } = job;
    let tool = ToolId::Preset;
    let outputs = core::costyle_output_names(&names);
    let mut summary = LrSummary {
        folder: folder.clone(),
        backup_dir: backup_dir.clone(),
        total: names.len(),
        ..LrSummary::default()
    };
    // Số file đã gửi lên server: bằng 0 nghĩa là không đọc được file nào.
    let mut sent = 0usize;
    let mut stopped: Option<String> = None;

    for (name, dst) in names.iter().zip(&outputs) {
        let log = |kind: LogKind, text: String| out.log(tool, kind, text, false);

        // `open(filepath, "r", encoding="utf-8")`: byte không hợp lệ là lỗi, không phải lỗi âm thầm bị bỏ qua.
        let data = match pytext::read_text_strict(&folder.join(name)) {
            Ok(data) => data,
            Err(e) => {
                log(LogKind::Error, fill(tr(lang, "msg_c1x_read_fail"), &[("name", name), ("e", &e.to_string())]));
                continue;
            }
        };
        sent += 1;
        let res = match svc.convert_lr(&bill.token, name, &data) {
            Ok(res) => res,
            Err(e) => {
                log(LogKind::Error, format!("❌ {name}: {e}"));
                stopped = Some(e.to_string());
                break;
            }
        };
        let deduction = match core::check_response(&res) {
            Ok(deduction) => deduction,
            Err(failure) => {
                log(LogKind::Error, format!("❌ {name}: {}", convert_failure_text(lang, failure)));
                continue;
            }
        };
        let amounts = Amounts { gold: deduction.gold_deducted, coin: deduction.coin_deducted };
        out.send(ToolEvent::Deducted { token: bill.token.clone(), deduction });

        // Server đã trừ phí nên nội dung rỗng/thiếu hay ghi file lỗi vẫn phải ghi log sử dụng. Bản Python ghi ra file rỗng;
        // bản này báo lỗi.
        match core::text_of(&res, "costyle_content") {
            Some(content) => match core::write_costyle(&folder, &backup_dir, dst, &content) {
                Ok(backed_up) => {
                    summary.done_ok += 1;
                    summary.backed_up += usize::from(backed_up);
                    log(LogKind::Success, converted_line(lang, name, dst, backed_up));
                }
                Err(e) => {
                    log(LogKind::Error, fill(tr(lang, "msg_c1x_write_fail"), &[("name", name), ("e", &e.to_string())]));
                    let (folder, backup_dir, name) = (folder.clone(), backup_dir.clone(), dst.clone());
                    summary.unsaved.push(Unsaved { folder, backup_dir, name, content });
                }
            },
            None => log(LogKind::Error, format!("❌ {name}: {}", tr(lang, "msg_conv_empty_result"))),
        }
        bill.log_usage(svc, "LR to C1", &json!({"filename": name}), amounts);
    }

    let error = match stopped {
        Some(e) => Some(fill(
            tr(lang, "msg_preset_aborted"),
            &[("done", &summary.done_ok.to_string()), ("total", &summary.total.to_string()), ("e", &e)],
        )),
        // Không đọc được file nào: chưa gửi gì lên server nên chưa tính phí.
        None if sent == 0 => Some(tr(lang, "msg_c1x_nothing_readable").to_string()),
        None => None,
    };
    out.send(ToolEvent::Preset(Event::LrFinished { summary, error }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn start_button_needs_a_real_folder_and_an_idle_tool_in_every_mode() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("Look.xmp");
        std::fs::write(&file, "x").unwrap();

        let mut state = PresetState::default();
        assert_eq!(state.mode, PresetMode::LrToC1, "chế độ mặc định");
        assert!(!state.can_start(), "ô trống");
        state.folder = format!("  {}  ", dir.path().display());
        for mode in PresetMode::ALL {
            state.select_mode(mode);
            assert!(state.can_start(), "{mode:?}: khoảng trắng hai đầu được bỏ như `.strip()`");
        }
        state.busy = true;
        assert!(!state.can_start(), "đang chạy thì khoá nút");
        state.busy = false;
        state.folder = file.to_string_lossy().into_owned();
        assert!(!state.can_start(), "file không phải thư mục");
        state.folder = dir.path().join("khong_co").to_string_lossy().into_owned();
        assert!(!state.can_start(), "thư mục không có thật");
    }

    #[test]
    fn selecting_a_mode_unticks_the_locked_boxes_and_never_ticks_them_again() {
        let mut state = PresetState::default();
        assert_eq!(state.checks, C1Checks::default());
        state.select_mode(PresetMode::C1ToC1);
        assert!(!state.checks.wb && state.checks.brightness && !state.checks.rotation);
        state.select_mode(PresetMode::LrToLr);
        assert!(!state.checks.wb && !state.checks.brightness, "ô được mở khoá nhưng không tự tick lại");
        // LR → C1 không có thông số: đổi sang đó rồi quay lại không làm mất lựa chọn của người dùng.
        state.checks.exposure = false;
        state.select_mode(PresetMode::LrToC1);
        assert!(!state.checks.exposure);
        state.select_mode(PresetMode::C1ToC1);
        assert!(!state.checks.exposure && state.checks.shadows);
    }

    #[test]
    fn a_converted_line_mentions_the_backup_only_when_one_was_made() {
        assert_eq!(
            converted_line(Lang::Vi, "A.xmp", "A_Converted.costyle", false),
            "✅ A.xmp  ->  A_Converted.costyle"
        );
        assert_eq!(
            converted_line(Lang::Vi, "A.xmp", "A_Converted.costyle", true),
            fill(tr(Lang::Vi, "msg_preset_item_backup"), &[("src", "A.xmp"), ("dst", "A_Converted.costyle")])
        );
    }

    #[test]
    fn the_summary_text_mentions_the_backup_folder_when_costyles_were_backed_up() {
        let done = tr(Lang::Vi, "msg_c1x_done");
        let note = tr(Lang::Vi, "msg_c1x_backup_note");
        let summary = LrSummary {
            folder: PathBuf::from("presets"),
            backup_dir: PathBuf::from("presets/backup_x"),
            done_ok: 2,
            total: 3,
            ..LrSummary::default()
        };
        assert_eq!(lr_summary_text(Lang::Vi, &summary), format!("{done}: 2/3\npresets"));
        let with_backup = LrSummary { backed_up: 1, ..summary.clone() };
        assert_eq!(lr_summary_text(Lang::Vi, &with_backup), format!("{done}: 2/3\npresets\n{note}:\npresets/backup_x"));

        // File đã trừ phí mà chưa ghi được: thêm dòng cảnh báo cuối hộp thoại.
        let unsaved = Unsaved {
            folder: PathBuf::from("presets"),
            backup_dir: PathBuf::from("presets/backup_x"),
            name: "C_Converted.costyle".into(),
            content: "x".into(),
        };
        let with_unsaved = LrSummary { unsaved: vec![unsaved], ..with_backup };
        let warning = tr(Lang::Vi, "msg_lr_unsaved");
        assert_eq!(
            lr_summary_text(Lang::Vi, &with_unsaved),
            format!("{done}: 2/3\npresets\n{note}:\npresets/backup_x\n\n⚠ {warning}")
        );
    }
}
