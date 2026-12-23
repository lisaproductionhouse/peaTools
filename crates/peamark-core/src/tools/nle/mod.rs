//! Công cụ NLE Convert của bản Python (`NLEConvertTab`): chuyển project giữa CapCut và FCP7/Premiere (XML).
//!
//! Chỉ hai chiều chạy được, giống bản Python: `capcut_to_fcp7` (gửi project CapCut kèm timecode/fps đọc từ file media
//! trên máy) và `fcp7_to_capcut` (gửi file XML). Mọi hàm ở đây chạy đồng bộ trên hệ thống file thật và KHÔNG gọi
//! server: lời gọi `{mode}.php` nằm ở `service`, việc nền và hộp thoại nằm ở ứng dụng.
//!
//! * [`timecode`]: timecode và fps của file media (sidecar XML của camera Sony, rồi metadata nhúng trong file video).
//! * [`sony_meta`]: đọc metadata `NonRealTimeMeta` của Sony nằm trong chính file video (theo `ToolsPage.tsx`).
//! * [`relink`]: tìm lại file media bị mất (bộ nhớ "relink" sống suốt phiên chạy).
//! * [`capcut`]: đọc project CapCut, tự điền FPS/DF, dựng nội dung gửi lên server.
//! * [`save`]: đặt tên và ghi kết quả (file XML hoặc thư mục project CapCut).

pub mod capcut;
pub mod relink;
pub mod save;
pub mod sony_meta;
pub mod timecode;

use serde_json::Value;

use std::io::{self, ErrorKind};

use super::convert::{py_text, py_type_name};
use crate::{pycompat, session::Deduction};

/// Một phần mềm dựng phim trong hai ô chọn chiều chuyển đổi (`app_list` của bản Python).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NleApp {
    Fcp7,
    CapCut,
    Resolve,
}

impl NleApp {
    pub const ALL: [NleApp; 3] = [NleApp::Fcp7, NleApp::CapCut, NleApp::Resolve];

    /// Tên hiển thị (không dịch, như `app_list`).
    pub fn label(self) -> &'static str {
        match self {
            NleApp::Fcp7 => "FCP7/Premiere (XML)",
            NleApp::CapCut => "CapCut",
            NleApp::Resolve => "DaVinci Resolve",
        }
    }

    /// Mã trong tên chế độ (`get_internal_mode`).
    pub fn code(self) -> &'static str {
        match self {
            NleApp::Fcp7 => "fcp7",
            NleApp::CapCut => "capcut",
            NleApp::Resolve => "resolve",
        }
    }
}

/// Chiều chuyển đổi đã được hỗ trợ.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NleMode {
    CapCutToFcp7,
    Fcp7ToCapCut,
}

impl NleMode {
    /// Chiều ứng với cặp (nguồn, đích); `None` là chiều chưa hỗ trợ (cùng một phần mềm cũng vậy).
    pub fn of(source: NleApp, dest: NleApp) -> Option<NleMode> {
        match (source, dest) {
            (NleApp::CapCut, NleApp::Fcp7) => Some(NleMode::CapCutToFcp7),
            (NleApp::Fcp7, NleApp::CapCut) => Some(NleMode::Fcp7ToCapCut),
            _ => None,
        }
    }

    /// Tên chế độ, cũng là tên endpoint (`{mode}.php`) và giá trị `mode` gửi lên server.
    pub fn code(self) -> &'static str {
        match self {
            NleMode::CapCutToFcp7 => "capcut_to_fcp7",
            NleMode::Fcp7ToCapCut => "fcp7_to_capcut",
        }
    }
}

/// `get_internal_mode`: `"{nguồn}_to_{đích}"` cho mọi cặp, kể cả chiều chưa hỗ trợ (dùng trong thông báo lỗi).
pub fn mode_code(source: NleApp, dest: NleApp) -> String {
    format!("{}_to_{}", source.code(), dest.code())
}

/// Thông báo lỗi hệ điều hành kiểu Python cho `path`, như bản Python hiện nguyên văn `str(e)` trong hộp thoại lỗi:
/// `[Errno 2] No such file or directory: 'đường dẫn'`. Lỗi khác dùng lời của Rust.
pub(crate) fn os_error_text(err: &io::Error, path: &str) -> String {
    match err.kind() {
        ErrorKind::NotFound => format!("[Errno 2] No such file or directory: {}", pycompat::py_repr_str(path)),
        ErrorKind::PermissionDenied => format!("[Errno 13] Permission denied: {}", pycompat::py_repr_str(path)),
        _ => err.to_string(),
    }
}

/// Các giá trị gợi ý của ô FPS (ô nhập tự do, như `CTkComboBox` của bản Python).
pub const FPS_CHOICES: [&str; 8] = ["23.976", "24", "25", "29.97", "30", "50", "59.94", "60"];
/// FPS mặc định của ô FPS.
pub const DEFAULT_FPS: &str = "30";
/// Hai giá trị của ô định dạng timecode: drop frame và non-drop frame (mặc định).
pub const DF: &str = "DF";
pub const NDF: &str = "NDF";

/// Phản hồi của `{mode}.php` không dùng được.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NleFailure {
    /// `status` khác "success": hộp "Server Error" kèm `message` của server (thiếu thì giao diện hiện "Lỗi Server").
    Server(Option<String>),
    /// Phản hồi không phải đối tượng JSON; chuỗi là thông báo giống lỗi của Python.
    BadResponse(String),
}

/// `res.get("status") == "success"`: khác với LR → C1 và C1 → XMP (chỉ "error" mới là lỗi), ở đây mọi giá trị khác
/// "success", kể cả thiếu `status`, đều là lỗi của server. Thành công trả số dư mới và số vừa trừ.
pub fn check_response(res: &Value) -> Result<Deduction, NleFailure> {
    let Some(obj) = res.as_object() else {
        return Err(NleFailure::BadResponse(format!("'{}' object has no attribute 'get'", py_type_name(res))));
    };
    if obj.get("status").and_then(Value::as_str) != Some("success") {
        return Err(NleFailure::Server(obj.get("message").filter(|m| !m.is_null()).map(py_text)));
    }
    Ok(Deduction::from_response(res))
}

/// `result_file` của phản hồi thành công: chuỗi không rỗng. Thiếu, rỗng hay không phải chuỗi là `None`: Python ghi file
/// rỗng (hoặc hai file `{}`) rồi báo thành công, bản Rust báo lỗi thay vì tạo file vô dụng (server đã trừ phí nên việc
/// ghi log sử dụng vẫn diễn ra).
pub fn result_file(res: &Value) -> Option<String> {
    res.get("result_file").and_then(Value::as_str).filter(|text| !text.is_empty()).map(str::to_string)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn os_errors_read_like_python() {
        let not_found = io::Error::from(ErrorKind::NotFound);
        assert_eq!(os_error_text(&not_found, r"C:\x\a.json"), r"[Errno 2] No such file or directory: 'C:\\x\\a.json'");
        let denied = io::Error::from(ErrorKind::PermissionDenied);
        assert_eq!(os_error_text(&denied, "it's"), r#"[Errno 13] Permission denied: "it's""#);
        let other = io::Error::other("boom");
        assert_eq!(os_error_text(&other, "x"), "boom");
    }

    #[test]
    fn only_two_directions_are_supported() {
        assert_eq!(NleMode::of(NleApp::CapCut, NleApp::Fcp7), Some(NleMode::CapCutToFcp7));
        assert_eq!(NleMode::of(NleApp::Fcp7, NleApp::CapCut), Some(NleMode::Fcp7ToCapCut));
        for (src, dst) in [
            (NleApp::CapCut, NleApp::CapCut),
            (NleApp::Fcp7, NleApp::Fcp7),
            (NleApp::Resolve, NleApp::Fcp7),
            (NleApp::CapCut, NleApp::Resolve),
            (NleApp::Resolve, NleApp::Resolve),
        ] {
            assert_eq!(NleMode::of(src, dst), None, "{src:?} -> {dst:?}");
        }
    }

    #[test]
    fn mode_names_follow_the_python_internal_mode() {
        assert_eq!(mode_code(NleApp::CapCut, NleApp::Fcp7), "capcut_to_fcp7");
        assert_eq!(mode_code(NleApp::Fcp7, NleApp::CapCut), "fcp7_to_capcut");
        assert_eq!(mode_code(NleApp::Resolve, NleApp::CapCut), "resolve_to_capcut");
        assert_eq!(NleMode::CapCutToFcp7.code(), "capcut_to_fcp7");
        assert_eq!(NleMode::Fcp7ToCapCut.code(), "fcp7_to_capcut");
        let labels: Vec<_> = NleApp::ALL.iter().map(|app| app.label()).collect();
        assert_eq!(labels, ["FCP7/Premiere (XML)", "CapCut", "DaVinci Resolve"]);
    }

    #[test]
    fn success_needs_the_exact_status_success() {
        let ok = json!({"status": "success", "new_gold": 5, "new_coin": 3, "gold_deducted": 5, "coin_deducted": 0});
        let d = check_response(&ok).unwrap();
        assert_eq!((d.new_gold, d.gold_deducted), (Some(5), 5));

        // Khác LR → C1: thiếu `status` hay giá trị lạ đều là lỗi của server.
        assert_eq!(check_response(&json!({})), Err(NleFailure::Server(None)));
        assert_eq!(check_response(&json!({"status": "ok"})), Err(NleFailure::Server(None)));
        assert_eq!(
            check_response(&json!({"status": "error", "message": "Không đủ số dư"})),
            Err(NleFailure::Server(Some("Không đủ số dư".into())))
        );
        assert_eq!(check_response(&json!({"status": "error", "message": null})), Err(NleFailure::Server(None)));
        assert_eq!(check_response(&json!({"message": 42})), Err(NleFailure::Server(Some("42".into()))));
    }

    #[test]
    fn a_response_that_is_not_an_object_reports_the_python_attribute_error() {
        assert_eq!(
            check_response(&json!([1])),
            Err(NleFailure::BadResponse("'list' object has no attribute 'get'".into()))
        );
        assert_eq!(
            check_response(&json!("x")),
            Err(NleFailure::BadResponse("'str' object has no attribute 'get'".into()))
        );
        assert_eq!(
            check_response(&json!(null)),
            Err(NleFailure::BadResponse("'NoneType' object has no attribute 'get'".into()))
        );
    }

    #[test]
    fn result_file_must_be_a_non_empty_string() {
        assert_eq!(result_file(&json!({"result_file": "<xmeml/>"})).as_deref(), Some("<xmeml/>"));
        assert_eq!(result_file(&json!({"result_file": ""})), None);
        assert_eq!(result_file(&json!({"result_file": null})), None);
        assert_eq!(result_file(&json!({"result_file": {"a": 1}})), None);
        assert_eq!(result_file(&json!({})), None);
    }
}
