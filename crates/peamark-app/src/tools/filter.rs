//! Hai tab của nhóm file: Tạo list (nút XUẤT .TXT, tức "TẠO LIST" / `run_build_list` của bản Python, và nút SAO CHÉP) và
//! Lọc file ("Lọc & Sao chép").
//!
//! Bản Python để Tạo list và lọc trong một tab nên dùng chung một thư mục dự án, một bộ đuôi file và một ô log. Bản này
//! tách thành hai tab theo yêu cầu của chủ dự án, mỗi tab có ô log và lựa chọn đuôi file riêng; hai tab chỉ còn chung cờ
//! "đang chạy" (`FilterState::busy`). Lựa chọn đuôi file của hai tab cùng một kiểu (`ExtPick`: "Tất cả", các ô tick
//! `QUICK_EXTS`, ô "Đuôi khác"), cùng một hàng giao diện và cùng một cách đọc ra `ExtFilter`; chỉ khác lựa chọn khởi đầu.
//!
//! Tab Lọc file (`TransferState`) học theo màn "Quản lý & Sao chép File RAW" của RAW Preset Toolkit: chọn thư mục nguồn,
//! danh sách lọc tuỳ chọn (file .txt hoặc thư mục), kiểu khớp, đuôi file ("Tất cả" hoặc các đuôi), sao chép hay di chuyển
//! và cách xử lý trùng tên. Không có ô thư mục đích: bấm BẮT ĐẦU mới mở hộp chọn thư mục lưu
//! (`PeaMarkApp::click_transfer_start`), rồi một việc nền quét -> lọc -> chép/dời có tiến trình (`transfer`). Việc nền
//! làm hết trong một lượt, không hỏi xác nhận, vì người dùng đã chọn rõ nơi lưu và cách xử lý trùng tên.
//!
//! Tab Tạo list xuất theo hai chế độ (`ListMode`): danh sách tên file, nối bằng một dấu phân cách tự điền hoặc xuống dòng
//! (`ListJoin`), hoặc cây thư mục gồm các file khớp đuôi và những thư mục chứa chúng.
//!
//! Chỉ tab Tạo list tính phí và ghi log sử dụng, và cả hai nút của nó (XUẤT .TXT, SAO CHÉP), ở cả hai chế độ, tính như
//! nhau. Tab Lọc file miễn phí và không ghi log sử dụng.

use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use peamark_core::{
    i18n::{Lang, tr},
    service::Service,
    tools::{
        filter::{self as core, DEFAULT_SEPARATOR, ListFormat, ListOutput},
        pathutil,
        transfer::{
            self as transfer_core, Action, ExtFilter, FilterList, ListError, MatchMode, OnConflict, Outcome,
            QUICK_EXTS, Summary,
        },
    },
};
use serde_json::json;

use super::{Billing, LogBox, LogKind, ToolEvent, ToolId, fill};
use crate::worker::ToolOut;

/// Thanh tiến trình của tab Lọc file (chép/dời file).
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

/// Đuôi được tick sẵn khi mở app ở tab Lọc file: RAW của Sony, Canon, Adobe và Nikon. `.jpeg`, `.mp4` và `.png` để người
/// dùng tự tick vì tab này chủ yếu dùng cho ảnh RAW.
const TRANSFER_TICKED: [&str; 4] = [".arw", ".cr3", ".dng", ".nef"];

/// Chữ điền sẵn ở ô "Đuôi khác" của tab Tạo list khi mở app: `jpg`, ảnh máy ảnh mà khách chọn, thứ mà tab này thường liệt
/// kê (trước đây là ô `.JPG` tick sẵn). Ô tick `.jpeg` không gộp `.jpg` nên đuôi này nằm ở ô nhập tay.
const LIST_CUSTOM: &str = "jpg";

/// Lựa chọn đuôi file dùng chung của hai tab Tạo list và Lọc file: ô "Tất cả", các ô tick theo thứ tự `QUICK_EXTS` và ô
/// nhập "Đuôi khác".
///
/// Hai tab dùng đúng kiểu này, cùng một hàng giao diện (`ui::tool_common::ext_row`) và cùng một cách đọc ra bộ lọc
/// ([`ExtPick::filter`]) nên không thể lệch nhau; chỉ khác lựa chọn khởi đầu ([`ExtPick::list_default`],
/// [`ExtPick::transfer_default`]). `Default` là lựa chọn trống: không tick ô nào, ô nhập trống.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExtPick {
    /// Ô "Tất cả": không phân biệt đuôi file, mọi file đều được quét ([`ExtFilter::Any`]), chỉ điều kiện lọc của tab (danh
    /// sách lọc, thư mục) quyết định. Khi bật, các ô tick và ô nhập đuôi bị khoá và không có tác dụng (giữ nguyên để bật lại
    /// khi bỏ chọn "Tất cả").
    pub all: bool,
    /// Các ô tick đuôi file, thứ tự `QUICK_EXTS`.
    pub ticks: [bool; QUICK_EXTS.len()],
    /// Đuôi khác (`.cr2`, `.raf`, `.jpg`, `.mov`, `.txt`...), cách nhau bởi dấu phẩy hoặc khoảng trắng, có hay không có dấu
    /// chấm.
    pub custom: String,
}

impl ExtPick {
    /// "Tất cả" tắt, chỉ tick các đuôi trong `ticked` (phải là đuôi của `QUICK_EXTS`), ô "Đuôi khác" điền sẵn `custom`.
    fn starting_with(ticked: &[&str], custom: &str) -> ExtPick {
        let mut ticks = [false; QUICK_EXTS.len()];
        for (tick, ext) in ticks.iter_mut().zip(QUICK_EXTS) {
            *tick = ticked.contains(&ext);
        }
        ExtPick { all: false, ticks, custom: custom.to_string() }
    }

    /// Lựa chọn khởi đầu của tab Tạo list: không tick ô nào, ô "Đuôi khác" điền sẵn `jpg`.
    pub fn list_default() -> ExtPick {
        ExtPick::starting_with(&[], LIST_CUSTOM)
    }

    /// Lựa chọn khởi đầu của tab Lọc file: tick bốn đuôi RAW (`.arw`, `.cr3`, `.dng`, `.nef`), ô "Đuôi khác" trống.
    pub fn transfer_default() -> ExtPick {
        ExtPick::starting_with(&TRANSFER_TICKED, "")
    }

    /// Đuôi file cần quét: [`ExtFilter::Any`] khi bật "Tất cả" (các ô còn lại không có tác dụng); không thì các ô đã tick
    /// (viết hoa) rồi các đuôi nhập tay. Ô nhập tay ghi "cách nhau bởi dấu phẩy" nhưng người dùng hay gõ `jpg; xmp` hay
    /// `*.jpg`: chấm phẩy và dấu sao không bao giờ nằm trong đuôi file nên coi như khoảng trắng (bộ tách dùng chung chỉ
    /// biết dấu phẩy và khoảng trắng, sẽ ra đuôi `.JPG;` hay `.*.JPG` không khớp gì). Không có đuôi nào (không tick ô nào,
    /// ô nhập trống) là `ExtFilter::Only` rỗng: nơi gọi báo "chưa chọn định dạng" thay vì quét.
    pub fn filter(&self) -> ExtFilter {
        if self.all {
            return ExtFilter::Any;
        }
        let checked: Vec<&str> = QUICK_EXTS.iter().zip(self.ticks).filter(|(_, on)| *on).map(|(ext, _)| *ext).collect();
        let mut exts = core::collect_exts(&checked, &self.custom.replace([';', '*'], " "));
        exts.retain(|ext| ext != "."); // "*." hay "." một mình không phải đuôi file nào
        ExtFilter::Only(exts)
    }
}

/// Một mục kéo-thả đã được xếp vào đâu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Dropped {
    /// Thành thư mục nguồn (đường dẫn đã chuẩn hoá).
    Source(String),
    /// Thành danh sách lọc.
    List(String),
    /// Không phải thư mục hay file .txt: bỏ qua.
    Ignored,
}

/// Có phải file danh sách (văn bản) không, theo đuôi.
fn is_list_file(path: &Path) -> bool {
    path.is_file()
        && path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("txt") || e.eq_ignore_ascii_case("csv"))
}

/// Các lựa chọn của tab Lọc file (Lọc & Sao chép).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransferState {
    /// Thư mục nguồn (ô nhập, kéo-thả). Khởi đầu để trống: thư mục làm việc hiện tại không có nghĩa gì ở đây.
    pub source: String,
    /// Danh sách lọc: file .txt hoặc thư mục. Trống là không lọc, lấy mọi file khớp đuôi.
    pub list: String,
    pub match_mode: MatchMode,
    /// Đuôi file cần quét, cùng kiểu với tab Tạo list. Với "Tất cả" thì quét mọi file và chỉ danh sách lọc quyết định.
    /// Khởi đầu: "Tất cả" tắt, tick bốn đuôi RAW ([`ExtPick::transfer_default`]).
    pub exts: ExtPick,
    /// Quét cả thư mục con của thư mục nguồn.
    pub recursive: bool,
    pub action: Action,
    pub on_conflict: OnConflict,
    /// Thư mục lưu của lần chạy trước: hộp chọn thư mục lưu mở sẵn ở đó. Chỉ nhớ trong phiên làm việc.
    pub last_dest: String,
}

impl Default for TransferState {
    fn default() -> Self {
        TransferState {
            source: String::new(),
            list: String::new(),
            match_mode: MatchMode::default(),
            exts: ExtPick::transfer_default(),
            recursive: true,
            action: Action::default(),
            on_conflict: OnConflict::default(),
            last_dest: String::new(),
        }
    }
}

impl TransferState {
    /// Xếp các đường dẫn kéo-thả từ Explorer vào ô thư mục nguồn và ô danh sách lọc (Windows không báo vị trí con trỏ lúc
    /// thả nên không biết người dùng nhắm ô nào, phải đoán):
    ///
    /// - file `.txt` (hay `.csv`) -> danh sách lọc;
    /// - thư mục -> thư mục nguồn nếu chưa có; không thì danh sách lọc nếu chưa có; còn lại thay thư mục nguồn. Kéo lại
    ///   chính thư mục nguồn thì không đụng gì tới danh sách;
    /// - mục khác bị bỏ qua.
    ///
    /// Thả hai thư mục cùng lúc (nguồn rồi danh sách) được xử lý theo thứ tự nhận.
    pub fn apply_drop(&mut self, paths: &[PathBuf]) -> Vec<Dropped> {
        paths
            .iter()
            .map(|path| {
                let text = pathutil::normpath(path).to_string_lossy().into_owned();
                if path.is_dir() {
                    let source_empty = self.source.trim().is_empty();
                    let is_source = !source_empty && transfer_core::same_path(path, Path::new(self.source.trim()));
                    if source_empty || is_source || !self.list.trim().is_empty() {
                        self.source = text.clone();
                        Dropped::Source(text)
                    } else {
                        self.list = text.clone();
                        Dropped::List(text)
                    }
                } else if is_list_file(path) {
                    self.list = text.clone();
                    Dropped::List(text)
                } else {
                    Dropped::Ignored
                }
            })
            .collect()
    }
}

/// Trạng thái của hai tab Tạo list và Lọc file: chung cờ "đang chạy", riêng các ô nhập, bộ đuôi file và log.
pub struct FilterState {
    /// Thư mục dự án của tab Tạo list (`tools_dir_var` của bản Python): ô nhập của tab đó, thư mục mà XUẤT .TXT và SAO
    /// CHÉP liệt kê.
    pub list_dir: String,
    /// Đuôi file của tab Tạo list: những đuôi mà XUẤT .TXT và SAO CHÉP liệt kê, hoặc "Tất cả" (mọi file). Khởi đầu: ô "Đuôi
    /// khác" điền sẵn `jpg` ([`ExtPick::list_default`]).
    pub list_exts: ExtPick,
    /// Tab Tạo list xuất danh sách tên file hay cây thư mục.
    pub list_mode: ListMode,
    /// Cách nối các tên file khi `list_mode` là danh sách file: dấu phân cách tự điền hay xuống dòng.
    pub list_join: ListJoin,
    /// Dấu phân cách tự điền (mặc định dấu phẩy). Giữ nguyên khi người dùng chuyển sang "Xuống dòng" để quay lại vẫn còn.
    pub list_separator: String,
    /// Các lựa chọn của tab Lọc file.
    pub transfer: TransferState,
    /// Một việc của một trong hai tab đang chạy: nút của cả hai tab bị khoá.
    pub busy: bool,
    /// Log của tab Lọc file.
    pub log: LogBox,
    /// Log của tab Tạo list.
    pub list_log: LogBox,
    pub progress: Option<Progress>,
}

impl FilterState {
    /// Tab Tạo list khởi đầu với thư mục `dir` (thư mục làm việc hiện tại, như `tools_dir_var` của bản Python). Tab Lọc
    /// file không có thư mục dự án: ô thư mục nguồn của nó để trống.
    pub fn new(dir: &str) -> FilterState {
        FilterState {
            list_dir: dir.to_string(),
            list_exts: ExtPick::list_default(),
            list_mode: ListMode::default(),
            list_join: ListJoin::default(),
            list_separator: DEFAULT_SEPARATOR.to_string(),
            transfer: TransferState::default(),
            busy: false,
            log: LogBox::default(),
            list_log: LogBox::default(),
            progress: None,
        }
    }
}

impl FilterState {
    /// Cách xuất tab Tạo list đang chọn, dùng cho cả XUẤT .TXT lẫn SAO CHÉP. Cây thư mục không dùng dấu phân cách; danh
    /// sách file lấy dấu phân cách tự điền hoặc xuống dòng tuỳ `list_join`. Chưa chắc dùng được: dấu phân cách rỗng không
    /// hợp lệ (`ListOutput::is_valid`), nơi gọi phải kiểm tra trước khi trừ phí.
    pub fn list_output(&self) -> ListOutput {
        match self.list_mode {
            ListMode::Tree => ListOutput::Tree,
            ListMode::Files => ListOutput::Names(match self.list_join {
                ListJoin::Separator => ListFormat::Separator(self.list_separator.clone()),
                ListJoin::Newline => ListFormat::Newline,
            }),
        }
    }
}

/// Chế độ xuất của tab Tạo list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ListMode {
    /// Danh sách tên các file nằm thẳng trong thư mục dự án.
    #[default]
    Files,
    /// Cây thư mục của thư mục dự án, cả thư mục con.
    Tree,
}

/// Cách nối các tên file trong danh sách (chỉ dùng ở chế độ `ListMode::Files`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ListJoin {
    /// Dấu phân cách tự điền (`FilterState::list_separator`), cả danh sách trên một hàng.
    #[default]
    Separator,
    /// Mỗi tên một hàng.
    Newline,
}

pub enum Event {
    /// Danh sách của nút SAO CHÉP đã sẵn sàng: giao diện đưa chữ này vào clipboard (`Context::copy_text`).
    CopyList(String),
    /// Lọc: tiến độ (chữ đã dựng sẵn theo ngôn ngữ và hành động).
    TransferProgress { done: usize, total: usize, text: String },
    /// Lọc đã xong (các dòng log đã gửi trước đó). `show_done` là thanh tiến trình hiện "Hoàn tất!" thêm một
    /// lúc rồi tự ẩn; không thì ẩn ngay (không có file nào được xử lý, hoặc lỗi).
    TransferFinished { show_done: bool },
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
    /// Đuôi file cần liệt kê, hoặc `ExtFilter::Any` khi chọn "Tất cả".
    pub exts: ExtFilter,
    /// Cách xuất đang chọn (`FilterState::list_output`), dùng cho cả file lẫn clipboard.
    pub output: ListOutput,
    pub target: ListTarget,
    pub bill: Billing,
    pub lang: Lang,
}

/// Trừ phí rồi xuất danh sách hoặc cây thư mục: ghi `<tên thư mục>.txt` / `<tên thư mục>_tree.txt` (XUẤT .TXT) hoặc chép
/// vào clipboard (SAO CHÉP), theo `job.target`.
///
/// Hai nút, và cả hai chế độ, đi cùng một quy trình (kiểm tra đầu vào ở `click_*`, trừ phí `tools`, quét thư mục, log sử
/// dụng "Build List") và cùng một nội dung (`core::list_content`); chỉ khác nơi nhận. Giống bản Python: tính phí ngay cả
/// khi không có file nào khớp, và chỉ ghi log sử dụng khi xuất được nội dung.
pub fn build_list(svc: &Service, out: &ToolOut, job: BuildJob) {
    let BuildJob { dir, exts, output, target, bill, lang } = job;
    let tool = ToolId::BuildList;
    let Some(amounts) = bill.charge(svc, out) else {
        out.idle(tool);
        return;
    };
    // `Ok(Some(dòng báo thành công))`, `Ok(None)` khi không có file nào khớp, `Err(dòng báo lỗi)`.
    let result: Result<Option<String>, String> = match target {
        ListTarget::File => match core::build_list(&dir, &exts, &output) {
            Ok(path) => Ok(path.map(|path| fill(tr(lang, "msg_list_created"), &[("path", &path.to_string_lossy())]))),
            Err(e) => Err(fill(tr(lang, "msg_write_error"), &[("e", &e.to_string())])),
        },
        ListTarget::Clipboard => match core::list_content(&dir, &exts, &output) {
            Ok(None) => Ok(None),
            Ok(Some(listing)) => {
                let done = if output == ListOutput::Tree { "msg_tree_copied" } else { "msg_list_copied" };
                let done = fill(tr(lang, done), &[("n", &listing.files.to_string())]);
                // Clipboard thuộc luồng giao diện: gửi chữ về đó rồi mới báo thành công.
                out.send(ToolEvent::Filter(Event::CopyList(listing.text)));
                Ok(Some(done))
            }
            Err(e) => Err(fill(tr(lang, "msg_project_error"), &[("e", &e.to_string())])),
        },
    };
    match result {
        Ok(Some(done)) => {
            out.log(tool, LogKind::Success, done, true);
            out.idle(tool);
            bill.log_usage(svc, "Build List", &json!({"extensions": exts.labels()}), amounts);
        }
        Ok(None) => {
            // "Tất cả" mà vẫn không có gì: thư mục không có file nào, không phải do đuôi file.
            let key = if exts == ExtFilter::Any { "msg_list_empty_all" } else { "msg_list_empty" };
            out.log(tool, LogKind::Hint, tr(lang, key), true);
            out.idle(tool);
        }
        Err(text) => {
            out.log(tool, LogKind::Error, text, true);
            out.idle(tool);
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Lọc & Sao chép
// ---------------------------------------------------------------------------------------------------------------

/// Mọi thứ việc nền cần, đã kiểm tra ở `PeaMarkApp::click_transfer_start` (thư mục nguồn có thật, có đuôi file hoặc
/// "Tất cả", danh sách lọc có tồn tại, thư mục lưu đã chọn và khác thư mục nguồn).
pub struct TransferJob {
    pub source: PathBuf,
    pub dest: PathBuf,
    pub exts: ExtFilter,
    pub recursive: bool,
    /// File .txt hoặc thư mục dùng làm danh sách lọc; `None` là không lọc.
    pub list: Option<PathBuf>,
    pub match_mode: MatchMode,
    pub action: Action,
    pub on_conflict: OnConflict,
    pub lang: Lang,
}

/// Số dòng chi tiết tối đa trong log (file bỏ qua, đổi tên, ghi đè, lỗi); phần còn lại gộp thành "… và N dòng nữa".
const MAX_DETAIL_LINES: usize = 100;
/// Số mục danh sách không có file khớp được liệt kê tối đa.
const MAX_MISSING_LINES: usize = 20;

/// Kết quả một lần Lọc & Sao chép, đủ để dựng các dòng log.
pub struct TransferReport {
    pub summary: Summary,
    /// Các mục danh sách không có file nào khớp.
    pub missing: Vec<String>,
    pub dest: PathBuf,
    pub action: Action,
    pub match_mode: MatchMode,
}

fn count_text(lang: Lang, key: &'static str, n: usize) -> String {
    fill(tr(lang, key), &[("n", &n.to_string())])
}

/// Các dòng "mục trong danh sách không có file nào khớp" kèm gợi ý đổi kiểu khớp (rỗng nếu không thiếu mục nào). Gợi ý
/// chỉ hiện khi đang khớp đủ tên lẫn đuôi mà có mục ghi tên không kèm đuôi: lỗi hay gặp nhất của danh sách khách gửi.
fn missing_lines(lang: Lang, missing: &[String], mode: MatchMode) -> Vec<(LogKind, String)> {
    if missing.is_empty() {
        return Vec::new();
    }
    let mut lines = vec![(LogKind::Warning, count_text(lang, "msg_tr_missing", missing.len()))];
    lines.extend(missing.iter().take(MAX_MISSING_LINES).map(|name| (LogKind::Plain, format!("   • {name}"))));
    if missing.len() > MAX_MISSING_LINES {
        lines.push((LogKind::Hint, count_text(lang, "msg_tr_more", missing.len() - MAX_MISSING_LINES)));
    }
    if mode == MatchMode::Exact && missing.iter().any(|name| !transfer_core::has_file_extension(name)) {
        lines.push((LogKind::Hint, tr(lang, "msg_tr_hint_name_only").to_string()));
    }
    lines
}

fn item_line(lang: Lang, item: &transfer_core::Item) -> (LogKind, String) {
    let name = item.name.as_str();
    match &item.outcome {
        Outcome::Skipped => (LogKind::Plain, fill(tr(lang, "msg_tr_item_skipped"), &[("name", name)])),
        // Ghi đè là việc làm mất file cũ nên được tô màu cảnh báo.
        Outcome::Overwritten => (LogKind::Warning, fill(tr(lang, "msg_tr_item_overwritten"), &[("name", name)])),
        Outcome::Renamed(new) => {
            (LogKind::Plain, fill(tr(lang, "msg_tr_item_renamed"), &[("name", name), ("new", new)]))
        }
        Outcome::Failed(e) => (LogKind::Error, fill(tr(lang, "msg_tr_item_failed"), &[("name", name), ("e", e)])),
        Outcome::SourceKept(e) => {
            (LogKind::Error, fill(tr(lang, "msg_tr_item_source_kept"), &[("name", name), ("e", e)]))
        }
        // File thành công bình thường không có trong `Summary::notable`.
        Outcome::Done => (LogKind::Plain, name.to_string()),
    }
}

/// Các dòng log tổng kết: dòng kết quả, dòng đếm (chỉ những số khác 0), chi tiết từng file đáng chú ý, rồi các mục danh
/// sách không có file khớp.
pub fn report_lines(lang: Lang, report: &TransferReport) -> Vec<(LogKind, String)> {
    let s = &report.summary;
    let key = match report.action {
        Action::Copy => "msg_tr_done_copy",
        Action::Move => "msg_tr_done_move",
    };
    let head = fill(
        tr(lang, key),
        &[("done", &s.done.to_string()), ("total", &s.total.to_string()), ("dest", &report.dest.to_string_lossy())],
    );
    let mut lines = vec![(if s.failed > 0 { LogKind::Warning } else { LogKind::Total }, head)];
    let counts: Vec<String> = [
        ("lbl_tr_cnt_skipped", s.skipped),
        ("lbl_tr_cnt_renamed", s.renamed),
        ("lbl_tr_cnt_overwritten", s.overwritten),
        ("lbl_tr_cnt_failed", s.failed),
    ]
    .into_iter()
    .filter(|(_, n)| *n > 0)
    .map(|(key, n)| count_text(lang, key, n))
    .collect();
    if !counts.is_empty() {
        lines.push((LogKind::Plain, counts.join(" · ")));
    }
    lines.extend(s.notable.iter().take(MAX_DETAIL_LINES).map(|item| item_line(lang, item)));
    if s.notable.len() > MAX_DETAIL_LINES {
        lines.push((LogKind::Hint, count_text(lang, "msg_tr_more", s.notable.len() - MAX_DETAIL_LINES)));
    }
    lines.extend(missing_lines(lang, &report.missing, report.match_mode));
    lines
}

/// Nạp danh sách lọc (file .txt hoặc thư mục). Lỗi là câu báo sẵn bằng ngôn ngữ của người dùng: danh sách không có tên
/// nào cũng là lỗi, không bao giờ hiểu là "không lọc" (người dùng sẽ vô tình chép cả thư mục).
pub fn load_list(lang: Lang, path: &Path) -> Result<FilterList, String> {
    match FilterList::load(path) {
        Ok(list) if list.is_empty() => Err(tr(lang, "msg_tr_list_empty").to_string()),
        Ok(list) => Ok(list),
        Err(ListError::NotText) => Err(tr(lang, "msg_tr_list_not_text").to_string()),
        Err(ListError::Io(e)) => Err(fill(tr(lang, "msg_tr_list_read_error"), &[("e", &e.to_string())])),
    }
}

/// Việc nền của Lọc & Sao chép: nạp danh sách -> quét và lọc -> chép/di chuyển có tiến trình -> ghi log tổng kết. Miễn phí
/// và không ghi log sử dụng.
pub fn transfer(out: &ToolOut, job: TransferJob) {
    let tool = ToolId::Filter;
    let lang = job.lang;
    let finish = |show_done: bool| {
        out.send(ToolEvent::Filter(Event::TransferFinished { show_done }));
        out.idle(tool);
    };
    let write = |lines: Vec<(LogKind, String)>| {
        for (i, (kind, text)) in lines.into_iter().enumerate() {
            out.log(tool, kind, text, i == 0);
        }
    };
    let fail = |text: String| {
        write(vec![(LogKind::Error, text)]);
        finish(false);
    };

    let list = match &job.list {
        None => None,
        Some(path) => match load_list(lang, path) {
            Ok(list) => Some(list),
            Err(text) => return fail(text),
        },
    };
    let filter = list.as_ref().map(|list| (list, job.match_mode));
    let plan = transfer_core::plan(&job.source, &job.dest, &job.exts, job.recursive, filter);

    if plan.files.is_empty() {
        let first = if plan.scanned == 0 {
            // "Tất cả" mà vẫn không có file nào: thư mục nguồn trống, không phải do đuôi file.
            let key = if job.exts == ExtFilter::Any { "msg_tr_none_scanned_all" } else { "msg_tr_none_scanned" };
            tr(lang, key).to_string()
        } else {
            count_text(lang, "msg_tr_none_matched", plan.scanned)
        };
        let mut lines = vec![(LogKind::Warning, first)];
        lines.extend(missing_lines(lang, &plan.missing, job.match_mode));
        write(lines);
        finish(false);
        return;
    }

    let progress_key = match job.action {
        Action::Copy => "msg_tr_copying",
        Action::Move => "msg_tr_moving",
    };
    let progress_text = |name: &str, done: usize, total: usize| {
        fill(tr(lang, progress_key), &[("name", name), ("i", &done.to_string()), ("n", &total.to_string())])
    };
    let total = plan.files.len();
    let first_name = plan.files.first().map(|p| pathutil::basename(p)).unwrap_or_default();
    out.send(ToolEvent::Filter(Event::TransferProgress { done: 0, total, text: progress_text(&first_name, 0, total) }));

    let mut last_sent: Option<Instant> = None;
    let result = transfer_core::run(&plan.files, &job.dest, job.action, job.on_conflict, |done, total, name| {
        // Không đẩy từng file một khi có hàng nghìn file: tối đa ~25 lần cập nhật mỗi giây.
        let due = last_sent.is_none_or(|t| t.elapsed() >= Duration::from_millis(40));
        if due || done == total {
            last_sent = Some(Instant::now());
            out.send(ToolEvent::Filter(Event::TransferProgress {
                done,
                total,
                text: progress_text(name, done, total),
            }));
        }
    });
    match result {
        Ok(summary) => {
            let report = TransferReport {
                summary,
                missing: plan.missing,
                dest: job.dest,
                action: job.action,
                match_mode: job.match_mode,
            };
            write(report_lines(lang, &report));
            finish(true);
        }
        Err(e) => fail(fill(tr(lang, "msg_tr_dest_error"), &[("e", &e.to_string())])),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use peamark_core::tools::transfer::Item;

    use super::*;

    fn dir(path: &Path) -> PathBuf {
        fs::create_dir_all(path).unwrap();
        path.to_path_buf()
    }

    fn file(path: &Path) -> PathBuf {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "x").unwrap();
        path.to_path_buf()
    }

    fn text(path: &Path) -> String {
        pathutil::normpath(path).to_string_lossy().into_owned()
    }

    fn only(list: &[&str]) -> ExtFilter {
        ExtFilter::Only(list.iter().map(|s| s.to_string()).collect())
    }

    #[test]
    fn transfer_defaults_pick_the_raw_extensions_and_the_safe_choices() {
        let st = TransferState::default();
        assert!(!st.exts.all, "\"Tất cả\" khởi đầu tắt");
        assert_eq!(st.exts, ExtPick::transfer_default());
        assert_eq!(st.exts.filter(), only(&[".ARW", ".CR3", ".DNG", ".NEF"]));
        assert!(st.recursive && st.source.is_empty() && st.list.is_empty() && st.last_dest.is_empty());
        assert_eq!((st.match_mode, st.action, st.on_conflict), (MatchMode::Exact, Action::Copy, OnConflict::Skip));
    }

    #[test]
    fn the_list_default_keeps_listing_jpg_through_the_other_extensions_box() {
        let pick = ExtPick::list_default();
        assert!(!pick.all && pick.ticks.iter().all(|on| !on) && pick.custom == "jpg");
        assert_eq!(pick.filter(), only(&[".JPG"]));
        assert_eq!(FilterState::new("/x").list_exts, pick);
    }

    #[test]
    fn the_default_picks_only_tick_extensions_that_exist() {
        let ticked = |pick: &ExtPick| -> Vec<&'static str> {
            QUICK_EXTS.iter().zip(pick.ticks).filter(|(_, on)| *on).map(|(ext, _)| *ext).collect()
        };
        assert_eq!(ticked(&ExtPick::transfer_default()), TRANSFER_TICKED, "mỗi đuôi tick sẵn phải có trong QUICK_EXTS");
        assert!(ticked(&ExtPick::list_default()).is_empty());
        assert_eq!(ExtPick::default(), ExtPick { all: false, ticks: [false; QUICK_EXTS.len()], custom: String::new() });
        assert!(ExtPick::default().filter().is_empty(), "lựa chọn trống không quét gì");
    }

    #[test]
    fn extensions_follow_the_ticks_then_the_custom_field() {
        // `.arw` và `.nef` là ô thứ nhất và thứ sáu của `QUICK_EXTS`.
        let mut pick = ExtPick {
            ticks: [true, false, false, false, false, true, false],
            custom: "jpg, .xmp  cos".into(),
            ..ExtPick::default()
        };
        assert_eq!(pick.filter(), only(&[".ARW", ".NEF", ".JPG", ".XMP", ".COS"]));
        pick.ticks = [false; QUICK_EXTS.len()];
        pick.custom.clear();
        assert!(pick.filter().is_empty());
    }

    #[test]
    fn all_extensions_ignores_the_ticks_and_the_custom_field_but_keeps_them_for_later() {
        let mut pick = ExtPick { all: true, ticks: [false; QUICK_EXTS.len()], custom: "jpg".into() };
        assert_eq!(pick.filter(), ExtFilter::Any);
        assert!(!pick.filter().is_empty(), "\"Tất cả\" không bao giờ là rỗng, kể cả khi không tick ô nào");
        pick.all = false;
        assert_eq!(pick.filter(), only(&[".JPG"]));
    }

    #[test]
    fn custom_extensions_tolerate_semicolons_and_wildcards() {
        let mut pick = ExtPick::default();
        for typed in ["jpg;xmp", "*.jpg, *.xmp", " .JPG ;  xmp; ", "jpg xmp"] {
            pick.custom = typed.into();
            assert_eq!(pick.filter(), only(&[".JPG", ".XMP"]), "{typed:?}");
        }
        // Chỉ có dấu phân cách và dấu sao: không đuôi nào (không thành đuôi ".;", ".*" hay ".").
        for typed in [" , ; ", "*", "*.", ";;", ".", ", ,"] {
            pick.custom = typed.into();
            assert!(pick.filter().is_empty(), "{typed:?}");
        }
        // Các gợi ý của ô nhập (và `.cr2`, `.raf`, `.jpg` thay cho các ô tick đã bỏ) dùng được ngay.
        pick.custom = "cr2, mov, .txt".into();
        assert_eq!(pick.filter(), only(&[".CR2", ".MOV", ".TXT"]));
        pick.custom = ".raf .jpg".into();
        assert_eq!(pick.filter(), only(&[".RAF", ".JPG"]));
    }

    #[test]
    fn dropped_folders_fill_the_source_then_the_list() {
        let tmp = tempfile::tempdir().unwrap();
        let (shoot, picks, other) =
            (dir(&tmp.path().join("shoot")), dir(&tmp.path().join("picks")), dir(&tmp.path().join("other")));
        let mut st = TransferState::default();
        // Hai thư mục thả cùng lúc: nguồn rồi danh sách.
        let dropped = st.apply_drop(&[shoot.clone(), picks.clone()]);
        assert_eq!(dropped, [Dropped::Source(text(&shoot)), Dropped::List(text(&picks))]);
        assert_eq!((st.source.as_str(), st.list.as_str()), (text(&shoot).as_str(), text(&picks).as_str()));
        // Đủ cả hai ô: thư mục mới thay thư mục nguồn, danh sách giữ nguyên.
        assert_eq!(st.apply_drop(std::slice::from_ref(&other)), [Dropped::Source(text(&other))]);
        assert_eq!((st.source.as_str(), st.list.as_str()), (text(&other).as_str(), text(&picks).as_str()));
    }

    #[test]
    fn a_dropped_text_file_is_always_the_list() {
        let tmp = tempfile::tempdir().unwrap();
        let (shoot, picks) = (dir(&tmp.path().join("shoot")), dir(&tmp.path().join("picks")));
        let (txt, csv) = (file(&tmp.path().join("khach.TXT")), file(&tmp.path().join("khach.csv")));
        let mut st = TransferState::default();
        st.apply_drop(std::slice::from_ref(&shoot));
        st.apply_drop(&[picks]);
        assert_eq!(st.apply_drop(std::slice::from_ref(&txt)), [Dropped::List(text(&txt))]);
        assert_eq!(st.list, text(&txt));
        assert_eq!(st.apply_drop(std::slice::from_ref(&csv)), [Dropped::List(text(&csv))]);
        assert_eq!(st.source, text(&shoot), "file danh sách không đụng tới thư mục nguồn");
    }

    #[test]
    fn dropping_the_source_again_leaves_the_list_alone_and_other_items_are_ignored() {
        let tmp = tempfile::tempdir().unwrap();
        let shoot = dir(&tmp.path().join("shoot"));
        let photo = file(&tmp.path().join("DSC0001.ARW"));
        let mut st = TransferState::default();
        st.apply_drop(std::slice::from_ref(&shoot));
        assert_eq!(st.apply_drop(std::slice::from_ref(&shoot)), [Dropped::Source(text(&shoot))]);
        assert!(st.list.is_empty(), "thả lại chính thư mục nguồn không biến nó thành danh sách lọc");
        assert_eq!(st.apply_drop(&[photo, tmp.path().join("khong_co")]), [Dropped::Ignored, Dropped::Ignored]);
        assert_eq!(st.source, text(&shoot));
    }

    fn report(summary: Summary, missing: &[&str], mode: MatchMode) -> TransferReport {
        TransferReport {
            summary,
            missing: missing.iter().map(|s| s.to_string()).collect(),
            dest: PathBuf::from("/out"),
            action: Action::Copy,
            match_mode: mode,
        }
    }

    fn texts(lines: &[(LogKind, String)]) -> Vec<&str> {
        lines.iter().map(|(_, t)| t.as_str()).collect()
    }

    #[test]
    fn a_clean_run_reports_one_total_line() {
        let summary = Summary { total: 3, done: 3, ..Summary::default() };
        let lines = report_lines(Lang::Vi, &report(summary, &[], MatchMode::Exact));
        assert_eq!(
            lines,
            [(
                LogKind::Total,
                fill(tr(Lang::Vi, "msg_tr_done_copy"), &[("done", "3"), ("total", "3"), ("dest", "/out")])
            )]
        );
    }

    #[test]
    fn a_busy_run_lists_counts_details_and_missing_entries_in_order() {
        let summary = Summary {
            total: 5,
            done: 3,
            overwritten: 1,
            renamed: 1,
            skipped: 1,
            failed: 1,
            notable: vec![
                Item { name: "a.ARW".into(), outcome: Outcome::Overwritten },
                Item { name: "b.ARW".into(), outcome: Outcome::Renamed("b_1.ARW".into()) },
                Item { name: "c.ARW".into(), outcome: Outcome::Skipped },
                Item { name: "d.ARW".into(), outcome: Outcome::Failed("denied".into()) },
            ],
        };
        let lines = report_lines(Lang::En, &report(summary, &["x.ARW", "y"], MatchMode::Exact));
        let kinds: Vec<LogKind> = lines.iter().map(|(k, _)| *k).collect();
        assert_eq!(
            kinds,
            [
                LogKind::Warning, // kết quả (có lỗi)
                LogKind::Plain,   // các số đếm
                LogKind::Warning, // ghi đè
                LogKind::Plain,   // đổi tên
                LogKind::Plain,   // bỏ qua
                LogKind::Error,   // lỗi
                LogKind::Warning, // tiêu đề các mục thiếu
                LogKind::Plain,
                LogKind::Plain,
                LogKind::Hint, // gợi ý "chỉ trùng tên" vì có mục `y` không có đuôi
            ]
        );
        let t = texts(&lines);
        assert_eq!(t[1], "Skipped 1 · Renamed 1 · Overwritten 1 · Failed 1");
        assert!(t[3].contains("b.ARW → b_1.ARW"), "{}", t[3]);
        assert!(t[5].contains("d.ARW") && t[5].contains("denied"), "{}", t[5]);
        assert_eq!((t[7], t[8]), ("   • x.ARW", "   • y"));
    }

    #[test]
    fn the_name_only_hint_needs_exact_mode_and_an_extensionless_entry() {
        let lines = |mode, missing: &[&str]| report_lines(Lang::Vi, &report(Summary::default(), missing, mode));
        let has_hint = |l: &[(LogKind, String)]| l.iter().any(|(_, t)| t == tr(Lang::Vi, "msg_tr_hint_name_only"));
        assert!(has_hint(&lines(MatchMode::Exact, &["DSC0001"])));
        assert!(!has_hint(&lines(MatchMode::Exact, &["DSC0001.JPG"])), "mục đã có đuôi thì gợi ý không đúng chỗ");
        assert!(!has_hint(&lines(MatchMode::NameOnly, &["DSC0001"])), "đã ở kiểu chỉ trùng tên");
    }

    #[test]
    fn long_detail_and_missing_lists_are_capped() {
        let notable: Vec<Item> =
            (0..150).map(|i| Item { name: format!("f{i}.ARW"), outcome: Outcome::Skipped }).collect();
        let summary = Summary { total: 150, skipped: 150, notable, ..Summary::default() };
        let missing: Vec<String> = (0..45).map(|i| format!("m{i}.ARW")).collect();
        let missing: Vec<&str> = missing.iter().map(String::as_str).collect();
        let lines = report_lines(Lang::En, &report(summary, &missing, MatchMode::NameOnly));
        // 1 kết quả + 1 số đếm + 100 chi tiết + 1 "và N nữa" + 1 tiêu đề + 20 mục + 1 "và N nữa".
        assert_eq!(lines.len(), 1 + 1 + 100 + 1 + 1 + 20 + 1);
        assert_eq!(lines[102].1, "… and 50 more");
        assert_eq!(lines.last().unwrap().1, "… and 25 more");
    }

    #[test]
    fn every_transfer_message_exists_in_every_language() {
        let keys = [
            "msg_tr_missing",
            "msg_tr_more",
            "msg_tr_hint_name_only",
            "msg_tr_done_copy",
            "msg_tr_done_move",
            "lbl_tr_cnt_skipped",
            "lbl_tr_cnt_renamed",
            "lbl_tr_cnt_overwritten",
            "lbl_tr_cnt_failed",
            "msg_tr_item_skipped",
            "msg_tr_item_overwritten",
            "msg_tr_item_renamed",
            "msg_tr_item_failed",
            "msg_tr_item_source_kept",
            "msg_tr_list_empty",
            "msg_tr_list_not_text",
            "msg_tr_list_read_error",
            "msg_tr_dest_error",
            "msg_tr_none_scanned",
            "msg_tr_none_scanned_all",
            "msg_tr_none_matched",
            "msg_tr_copying",
            "msg_tr_moving",
            "chk_all_exts",
            "lbl_custom_exts",
            "ph_custom_exts",
            "msg_list_empty_all",
        ];
        for lang in Lang::ALL {
            for key in keys {
                assert_ne!(tr(lang, key), key, "thiếu chữ cho {key}");
            }
        }
    }
}
