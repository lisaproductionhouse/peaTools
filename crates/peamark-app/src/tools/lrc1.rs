//! Tab LR → C1: gửi một file XMP/lrtemplate lên `lr_xmp_to_c1.php`, nhận nội dung `.costyle` và lưu ra đĩa
//! (`convert_via_php`).
//!
//! Server trừ phí ngay trong request chuyển đổi (không có `deduct_balance.php`) và trả số dư mới trong phản hồi. Thứ tự
//! các bước giống bản Python: đọc file -> gửi -> áp số dư -> ghi log sử dụng -> hộp "Lưu" -> ghi file. Hai bước cuối chạy
//! ở luồng giao diện (hộp thoại hệ thống), nên việc nền chỉ gửi kết quả về qua [`Event`].

use std::path::PathBuf;

use peamark_core::{
    i18n::{Lang, tr},
    service::Service,
    tools::{convert as core, pathutil, pytext},
};
use serde_json::json;

use super::{Amounts, Billing, LogBox, PathCheck, PathKind, ToolEvent, convert_failure_text};
use crate::worker::ToolOut;

/// Kết quả đã bị trừ phí nhưng chưa lưu được (người dùng huỷ hộp "Lưu", hoặc ghi file lỗi).
///
/// Bản Python vứt kết quả trong hai trường hợp đó, người dùng phải trả phí lần nữa. Ở đây kết quả được giữ lại để lưu
/// lại bằng nút "LƯU LẠI KẾT QUẢ" mà không gọi server thêm lần nào.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unsaved {
    /// File Lightroom đã gửi đi (để đặt tên gợi ý cho file `.costyle`).
    pub source: PathBuf,
    pub content: String,
}

#[derive(Default)]
pub struct LrState {
    /// Ô đường dẫn file XMP/lrtemplate.
    pub path: String,
    pub check: PathCheck,
    pub busy: bool,
    pub log: LogBox,
    pub unsaved: Option<Unsaved>,
}

impl LrState {
    /// Nút CHUYỂN ĐỔI chỉ bấm được khi ô là một file có thật (`check_lr_path`) và công cụ đang rảnh.
    pub fn can_convert(&mut self) -> bool {
        let ok = self.check.ok(&self.path, PathKind::File);
        ok && !self.busy
    }
}

pub enum Event {
    /// Server đã chuyển đổi và trừ phí: giao diện mở hộp "Lưu" rồi ghi file.
    Converted { source: PathBuf, content: String },
    /// Thất bại trước khi có kết quả (đọc file, mạng, server báo lỗi): hộp thoại lỗi.
    Failed(String),
}

pub struct Job {
    pub path: PathBuf,
    /// Chỉ dùng để ghi log sử dụng: phí do server tính trong chính request chuyển đổi.
    pub bill: Billing,
    pub lang: Lang,
}

/// Việc nền của nút CHUYỂN ĐỔI.
pub fn convert(svc: &Service, out: &ToolOut, job: Job) {
    let Job { path, bill, lang } = job;
    let fail = |text: String| out.send(ToolEvent::LrC1(Event::Failed(text)));

    // `open(filepath, "r", encoding="utf-8")`: byte không hợp lệ là lỗi, không phải lỗi âm thầm bị bỏ qua.
    let data = match pytext::read_text_strict(&path) {
        Ok(data) => data,
        Err(e) => return fail(e.to_string()),
    };
    let filename = pathutil::basename(&path);
    let res = match svc.convert_lr(&bill.token, &filename, &data) {
        Ok(res) => res,
        Err(e) => return fail(e.to_string()),
    };
    let deduction = match core::check_response(&res) {
        Ok(deduction) => deduction,
        Err(failure) => return fail(convert_failure_text(lang, failure)),
    };
    let amounts = Amounts { gold: deduction.gold_deducted, coin: deduction.coin_deducted };
    out.send(ToolEvent::Deducted { token: bill.token.clone(), deduction });

    // Server đã trừ phí nên nội dung rỗng/thiếu vẫn phải ghi log sử dụng. Bản Python ghi ra file rỗng; bản này báo lỗi.
    match core::text_of(&res, "costyle_content") {
        Some(content) => out.send(ToolEvent::LrC1(Event::Converted { source: path, content })),
        None => fail(tr(lang, "msg_conv_empty_result").to_string()),
    }
    bill.log_usage(svc, "LR to C1", &json!({"filename": filename}), amounts);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn convert_button_needs_a_real_file_and_an_idle_tool() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("Look.xmp");
        std::fs::write(&file, "x").unwrap();

        let mut state = LrState::default();
        assert!(!state.can_convert(), "ô trống");
        state.path = format!("  {}  ", file.display());
        assert!(state.can_convert(), "khoảng trắng hai đầu được bỏ như `.strip()`");
        state.busy = true;
        assert!(!state.can_convert(), "đang chạy thì khoá nút");
        state.busy = false;
        state.path = dir.path().to_string_lossy().into_owned();
        assert!(!state.can_convert(), "thư mục không phải file");
    }
}
