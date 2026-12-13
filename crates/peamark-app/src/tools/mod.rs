//! Các công cụ: NLE Convert, Preset (LR → C1, C1 → C1, LR → LR), C1 → XMP Mix, Tạo list, Lọc file, Dọn dẹp, Dung lượng.
//!
//! Việc quét, chấm điểm, di chuyển và chuyển đổi file nằm ở `peamark_core::tools`. Ở đây là phần nối với ứng dụng: trạng
//! thái của biểu mẫu, các việc chạy trên luồng nền (trừ phí -> làm việc -> ghi log sử dụng, đúng thứ tự của bản Python;
//! các công cụ chuyển đổi thì server trừ phí ngay trong request chuyển đổi) và các sự kiện gửi về luồng giao diện để cập
//! nhật log và nút bấm.

pub mod c1xmp;
pub mod clean;
pub mod filter;
pub mod nle;
pub mod preset;
pub mod space;

use std::path::Path;

use peamark_core::{
    diag,
    i18n::{Lang, tr},
    service::{PayError, Service},
    session::Deduction,
    tools::{convert::ConvertFailure, pathutil},
};
use serde_json::Value;

use crate::worker::ToolOut;

/// Công cụ nào (để định tuyến log và trạng thái "đang chạy").
///
/// `BuildList` (tab Tạo list) và `Filter` (tab Lọc file) là hai tab của cùng một nhóm file: mỗi tab có thư mục dự án,
/// bộ đuôi file và log riêng, nhưng chung cờ "đang chạy" (xem `filter::FilterState`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolId {
    Space,
    Clean,
    BuildList,
    Filter,
    /// Tab Preset: LR → C1, C1 → C1 và LR → LR.
    Preset,
    /// Tab C1 → XMP Mix.
    C1Xmp,
    Nle,
}

/// Kiểu một dòng log, tương ứng các tag "header", "sub_title", "total", "success", "error" của bản Python; `Warning` là
/// kiểu mới của bản Rust cho điều đáng chú ý nhưng không phải lỗi (clip phải dùng timecode mặc định).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogKind {
    Plain,
    Header,
    Hint,
    Total,
    Success,
    Warning,
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogLine {
    pub kind: LogKind,
    pub text: String,
}

/// Ô log của một tab (`log_txt` của bản Python).
#[derive(Clone, Debug, Default)]
pub struct LogBox {
    lines: Vec<LogLine>,
    /// Tăng mỗi khi log bị xoá để bắt đầu nội dung mới (giao diện dùng nó để đặt lại vị trí cuộn).
    generation: u64,
}

impl LogBox {
    /// Ghi một đoạn (mỗi `\n` tách thành một dòng hiển thị cùng kiểu). `clear` xoá log cũ trước khi ghi.
    pub fn write(&mut self, kind: LogKind, text: &str, clear: bool) {
        if clear {
            self.clear();
        }
        self.lines.extend(text.split('\n').map(|part| LogLine { kind, text: part.to_string() }));
    }

    pub fn clear(&mut self) {
        self.lines.clear();
        self.generation += 1;
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn lines(&self) -> &[LogLine] {
        &self.lines
    }

    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// Toàn bộ nội dung, mỗi dòng một hàng (dùng trong test).
    #[cfg(test)]
    pub fn text(&self) -> String {
        self.lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n")
    }
}

/// Kết quả của một việc nền, gửi về luồng giao diện.
pub enum ToolEvent {
    /// Ghi vào log của công cụ.
    Log {
        tool: ToolId,
        kind: LogKind,
        text: String,
        clear: bool,
    },
    /// Công cụ đã chạy xong: mở lại các nút.
    Idle(ToolId),
    /// Đã trừ phí: áp số dư mới (chỉ khi vẫn là phiên đăng nhập đã gửi yêu cầu).
    Deducted {
        token: String,
        deduction: Deduction,
    },
    /// Trừ phí thất bại: hiện hộp thoại lỗi.
    PayFailed(PayError),
    Space(space::Event),
    Clean(clean::Event),
    Filter(filter::Event),
    Preset(preset::Event),
    C1Xmp(c1xmp::Event),
    Nle(nle::Event),
}

/// Trạng thái của các công cụ.
pub struct Tools {
    pub space: space::SpaceState,
    pub clean: clean::CleanState,
    pub filter: filter::FilterState,
    pub preset: preset::PresetState,
    pub c1x: c1xmp::C1xState,
    pub nle: nle::NleState,
}

impl Tools {
    /// `dir` là thư mục điền sẵn vào các ô đường dẫn (thư mục làm việc hiện tại như bản Python).
    pub fn new(dir: &str) -> Tools {
        Tools {
            space: space::SpaceState::new(dir),
            clean: clean::CleanState::new(dir),
            filter: filter::FilterState::new(dir),
            preset: preset::PresetState::default(),
            c1x: c1xmp::C1xState::default(),
            nle: nle::NleState::default(),
        }
    }

    pub fn log_mut(&mut self, tool: ToolId) -> &mut LogBox {
        match tool {
            ToolId::Space => &mut self.space.log,
            ToolId::Clean => &mut self.clean.log,
            ToolId::BuildList => &mut self.filter.list_log,
            ToolId::Filter => &mut self.filter.log,
            ToolId::Preset => &mut self.preset.log,
            ToolId::C1Xmp => &mut self.c1x.log,
            ToolId::Nle => &mut self.nle.log,
        }
    }

    pub fn set_busy(&mut self, tool: ToolId, busy: bool) {
        match tool {
            ToolId::Space => self.space.busy = busy,
            ToolId::Clean => self.clean.busy = busy,
            // Hai tab của nhóm file dùng chung một cờ: việc của tab này chạy thì nút của tab kia cũng bị khoá.
            ToolId::BuildList | ToolId::Filter => self.filter.busy = busy,
            ToolId::Preset => self.preset.busy = busy,
            ToolId::C1Xmp => self.c1x.busy = busy,
            ToolId::Nle => self.nle.busy = busy,
        }
    }
}

/// Thư mục làm việc hiện tại đã chuẩn hoá (`os.path.normpath(os.getcwd())`), rỗng nếu không đọc được.
pub fn default_dir() -> String {
    std::env::current_dir().map(|p| pathutil::normpath(&p).to_string_lossy().into_owned()).unwrap_or_default()
}

/// Thay `{khoá}` trong chuỗi giao diện bằng giá trị tương ứng.
pub fn fill(template: &str, args: &[(&str, &str)]) -> String {
    let mut out = template.to_string();
    for (key, value) in args {
        out = out.replace(&format!("{{{key}}}"), value);
    }
    out
}

/// Chuỗi dán vào ô đường dẫn đã bỏ khoảng trắng và dấu nháy kép quanh nó ("Copy as path" của Explorer thêm nháy).
pub fn clean_path_text(text: &str) -> &str {
    text.trim().trim_matches('"').trim()
}

/// Chuỗi người dùng nhập thành đường dẫn thư mục đã chuẩn hoá nếu đó đúng là một thư mục.
pub fn existing_dir(text: &str) -> Option<std::path::PathBuf> {
    (!text.is_empty() && Path::new(text).is_dir()).then(|| pathutil::normpath(Path::new(text)))
}

/// Loại đường dẫn cần kiểm tra ở một ô nhập.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathKind {
    File,
    Dir,
    /// File hoặc thư mục (`os.path.exists`).
    Exists,
}

/// Kết quả kiểm tra "ô này có trỏ tới file/thư mục thật không", nhớ theo chữ đã kiểm tra.
///
/// Bản Python kiểm tra mỗi khi nội dung ô đổi (`trace_add("write")`), không phải mỗi khung hình, và nút CHUYỂN ĐỔI giữ
/// nguyên trạng thái cho tới lần đổi kế tiếp. Nhớ theo chữ cho đúng hành vi đó, đồng thời giao diện không phải gọi hệ
/// thống tệp ở mỗi khung hình (ổ mạng chậm sẽ làm đơ cửa sổ). Lúc bấm nút luôn kiểm tra lại từ đầu.
#[derive(Clone, Debug, Default)]
pub struct PathCheck {
    seen: Option<(String, bool)>,
}

impl PathCheck {
    /// `os.path.isfile`, `isdir` hoặc `exists` của `text.strip()`; chỉ tính lại khi chữ đổi.
    pub fn ok(&mut self, text: &str, kind: PathKind) -> bool {
        if let Some((seen, ok)) = &self.seen
            && seen == text
        {
            return *ok;
        }
        let ok = path_is(text, kind);
        self.seen = Some((text.to_string(), ok));
        ok
    }

    /// Bắt tính lại ở lần hỏi kế tiếp (Python gọi lại `check_c1x_paths` khi đổi chế độ).
    pub fn forget(&mut self) {
        self.seen = None;
    }
}

/// `os.path.isfile(text.strip())` / `os.path.isdir(text.strip())` / `os.path.exists(text.strip())`.
pub fn path_is(text: &str, kind: PathKind) -> bool {
    let path = text.trim();
    !path.is_empty()
        && match kind {
            PathKind::File => Path::new(path).is_file(),
            PathKind::Dir => Path::new(path).is_dir(),
            PathKind::Exists => Path::new(path).exists(),
        }
}

/// Lý do hiện cho người dùng khi một phản hồi chuyển đổi không dùng được ("Lỗi Server" nếu server không nêu lý do).
pub fn convert_failure_text(lang: Lang, failure: ConvertFailure) -> String {
    match failure {
        ConvertFailure::Server(message) => message.unwrap_or_else(|| tr(lang, "msg_server_error").to_string()),
        ConvertFailure::BadResponse(text) => text,
    }
}

/// Số vừa trừ của một lần chạy, để gửi kèm `log_usage.php`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Amounts {
    pub gold: i64,
    pub coin: i64,
}

/// Việc trừ phí và ghi log sử dụng của một lần chạy (`process_deduction_api` và `log_usage_to_server`).
#[derive(Clone, Debug)]
pub struct Billing {
    pub token: String,
    /// Khoá giá trong `app_config.json` ("opt", "clean", "tools"...), cũng là `tool_key` gửi lên `deduct_balance.php`.
    pub key: &'static str,
    /// Giá lớn hơn 0 tại thời điểm bấm nút. Giá bằng 0 thì không gọi server.
    pub paid: bool,
}

impl Billing {
    /// Trừ phí trên luồng nền. `None` là thất bại (đã gửi `PayFailed`, nơi gọi dừng việc và mở khoá nút).
    ///
    /// Số vừa trừ được trả về để gắn vào log sử dụng của đúng lần chạy này. Bản Python giữ chúng trong biến toàn cục
    /// `last_gold_deducted` rồi đặt lại về 0 sau khi gửi log; hai cách khác nhau chỉ khi một lần trừ không kèm log
    /// (Tạo list ra rỗng) và lần ghi log kế tiếp là của một công cụ miễn phí, khi đó Python gửi nhầm số cũ.
    pub fn charge(&self, svc: &Service, out: &ToolOut) -> Option<Amounts> {
        if !self.paid {
            return Some(Amounts::default());
        }
        match svc.charge(&self.token, self.key) {
            Ok(deduction) => {
                let amounts = Amounts { gold: deduction.gold_deducted, coin: deduction.coin_deducted };
                out.send(ToolEvent::Deducted { token: self.token.clone(), deduction });
                Some(amounts)
            }
            Err(e) => {
                out.send(ToolEvent::PayFailed(e));
                None
            }
        }
    }

    /// `log_usage_to_server`: lỗi mạng chỉ in ra console như bản Python.
    pub fn log_usage(&self, svc: &Service, tool_name: &str, details: &Value, amounts: Amounts) {
        if let Err(e) = svc.log_usage(&self.token, tool_name, details, amounts.gold, amounts.coin) {
            diag::log(format!("Lỗi ghi log sử dụng ({tool_name}): {e}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_splits_lines_and_clears() {
        let mut log = LogBox::default();
        log.write(LogKind::Plain, "a\nb", false);
        log.write(LogKind::Error, "c", false);
        assert_eq!(log.text(), "a\nb\nc");
        assert_eq!(log.lines()[2].kind, LogKind::Error);
        log.write(LogKind::Header, "x", true);
        assert_eq!(log.text(), "x");
        log.write(LogKind::Plain, "", false); // đoạn rỗng là một dòng trống, như `log_txt("")`
        assert_eq!(log.lines().len(), 2);
        log.clear();
        assert!(log.is_empty());
    }

    #[test]
    fn fill_replaces_named_placeholders() {
        assert_eq!(fill("Di chuyển {n} file? ({n})", &[("n", "3")]), "Di chuyển 3 file? (3)");
        assert_eq!(fill("{a}-{b}", &[("a", "1"), ("b", "2")]), "1-2");
        assert_eq!(fill("không có", &[("n", "3")]), "không có");
    }

    #[test]
    fn path_check_remembers_the_answer_until_the_text_changes() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.xmp");
        let text = file.to_string_lossy().into_owned();
        let mut check = PathCheck::default();
        assert!(!check.ok(&text, PathKind::File), "file chưa có");
        // Tạo file sau đó: Python không kiểm tra lại khi chữ không đổi, nên nút vẫn bị khoá.
        std::fs::write(&file, b"x").unwrap();
        assert!(!check.ok(&text, PathKind::File));
        // Chữ đổi (dù chỉ thêm khoảng trắng) hoặc bị bắt quên thì kiểm tra lại.
        assert!(check.ok(&format!(" {text} "), PathKind::File), "khoảng trắng hai đầu được bỏ như `.strip()`");
        check.forget();
        assert!(check.ok(&format!(" {text} "), PathKind::File));
        assert!(!check.ok("", PathKind::File));
        assert!(check.ok(&dir.path().to_string_lossy(), PathKind::Dir));
        assert!(!check.ok(&text, PathKind::Dir), "file không phải thư mục");
        // `exists` nhận cả file lẫn thư mục. Kết quả nhớ theo chữ (không theo loại kiểm tra): mỗi ô chỉ dùng một loại, và
        // ô đổi loại (chế độ C1 → XMP) thì phải `forget()` như Python gọi lại `check_c1x_paths`.
        check.forget();
        assert!(check.ok(&text, PathKind::Exists));
        assert!(check.ok(&dir.path().to_string_lossy(), PathKind::Exists));
        assert!(!check.ok(&format!("{text}.khong_co"), PathKind::Exists));
    }

    #[test]
    fn convert_failure_text_prefers_the_server_message() {
        let vi = Lang::Vi;
        assert_eq!(convert_failure_text(vi, ConvertFailure::Server(Some("Không đủ số dư".into()))), "Không đủ số dư");
        assert_eq!(convert_failure_text(vi, ConvertFailure::Server(None)), tr(vi, "msg_server_error"));
        assert_eq!(convert_failure_text(vi, ConvertFailure::BadResponse("x".into())), "x");
    }

    #[test]
    fn existing_dir_checks_and_normalises() {
        let dir = tempfile::tempdir().unwrap();
        let text = format!("{}{}", dir.path().display(), std::path::MAIN_SEPARATOR);
        assert_eq!(existing_dir(&text).unwrap(), dir.path());
        assert!(existing_dir("").is_none());
        assert!(existing_dir(dir.path().join("missing").to_str().unwrap()).is_none());
        let file = dir.path().join("f.txt");
        std::fs::write(&file, b"x").unwrap();
        assert!(existing_dir(file.to_str().unwrap()).is_none(), "file không phải thư mục");
    }
}
