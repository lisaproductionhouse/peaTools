//! Tab NLE Convert: chuyển project giữa CapCut và FCP7/Premiere (XML) qua `capcut_to_fcp7.php` / `fcp7_to_capcut.php`
//! (`NLEConvertTab.run_conversion`).
//!
//! Server trừ phí ngay trong request chuyển đổi (không có `deduct_balance.php`) và trả số dư mới trong phản hồi. Thứ tự
//! các bước giống bản Python: đọc đầu vào (chiều CapCut → FCP7 còn quét timecode và tìm lại file media bị mất) -> gửi ->
//! áp số dư -> ghi log sử dụng -> hỏi nơi lưu -> ghi file. Hai bước cuối chạy ở luồng giao diện (hộp thoại hệ thống),
//! nên việc nền chỉ gửi kết quả về qua [`Event`].
//!
//! Việc relink cần hỏi người dùng GIỮA CHỪNG khi đang quét: luồng nền gửi [`Event::NeedRelink`] về luồng giao diện (nơi
//! mở được hộp thoại) rồi chờ câu trả lời.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError, mpsc},
};

use peamark_core::{
    i18n::{Lang, tr},
    service::Service,
    tools::nle::{self, NleApp, NleFailure, NleMode, capcut, relink::Relink, save},
};
use serde_json::json;

use super::{Amounts, Billing, LogBox, PathCheck, PathKind, ToolEvent};
use crate::worker::ToolOut;

/// Kết quả đã bị trừ phí nhưng chưa lưu được (người dùng huỷ hộp "Lưu"/chọn thư mục, hoặc ghi file lỗi).
///
/// Bản Python vứt kết quả trong hai trường hợp đó, người dùng phải trả phí lần nữa. Ở đây kết quả được giữ lại để lưu
/// lại bằng nút "LƯU LẠI KẾT QUẢ" mà không gọi server thêm lần nào.
#[derive(Clone, Debug, PartialEq)]
pub enum Unsaved {
    /// CapCut → FCP7: nội dung file XML. `parent_dir` (thư mục chứa project CapCut) là nơi hộp "Lưu" mở ra và nơi đặt tên
    /// không trùng; `name` là tên project đã làm sạch.
    Xml { parent_dir: String, name: String, text: String },
    /// FCP7 → CapCut: hai file của project mới, và tên timeline (lấy từ file XML) để đặt tên thư mục.
    CapCut { timeline: String, files: save::CapCutFiles },
}

/// Biểu mẫu của tab (các biến `*_var` của `NLEConvertTab`).
pub struct NleState {
    pub source: NleApp,
    pub dest: NleApp,
    /// Ô đường dẫn: thư mục project CapCut hoặc file XML.
    pub path: String,
    /// Ô FPS (nhập tự do, `cc_fps_var`); chỉ dùng ở chiều CapCut → FCP7.
    pub fps: String,
    /// `nle::DF` hoặc `nle::NDF` (`cc_df_ndf_var`).
    pub df_ndf: &'static str,
    /// Tìm lại file media bị mất (`relink_var`).
    pub relink: bool,
    pub check: PathCheck,
    pub busy: bool,
    pub log: LogBox,
    pub unsaved: Option<Unsaved>,
    /// Bộ nhớ relink, sống suốt phiên chạy của ứng dụng (`relink_folders_map` và `relink_paths`).
    pub memory: Arc<Mutex<Relink>>,
}

impl Default for NleState {
    fn default() -> NleState {
        NleState {
            source: NleApp::CapCut,
            dest: NleApp::Fcp7,
            path: String::new(),
            fps: nle::DEFAULT_FPS.to_string(),
            df_ndf: nle::NDF,
            relink: true,
            check: PathCheck::default(),
            busy: false,
            log: LogBox::default(),
            unsaved: None,
            memory: Arc::new(Mutex::new(Relink::new())),
        }
    }
}

impl NleState {
    /// Chiều chuyển đổi đang chọn; `None` là chiều chưa hỗ trợ (kể cả cùng một phần mềm hai bên).
    pub fn mode(&self) -> Option<NleMode> {
        NleMode::of(self.source, self.dest)
    }

    /// `on_app_change`: đổi phần mềm nguồn thì xoá ô đường dẫn (đường dẫn của chiều cũ không còn đúng).
    pub fn set_source(&mut self, app: NleApp) {
        if app != self.source {
            self.source = app;
            self.reset_path();
        }
    }

    pub fn set_dest(&mut self, app: NleApp) {
        if app != self.dest {
            self.dest = app;
            self.reset_path();
        }
    }

    fn reset_path(&mut self) {
        self.path.clear();
        self.check.forget();
    }

    /// Nút CHUYỂN ĐỔI bấm được khi ô là đường dẫn có thật (`check_nle_path`: `os.path.exists`) và công cụ đang rảnh.
    /// Khác bản Python, chiều chưa hỗ trợ không có nút chạy (trang chỉ hiện dòng "Sắp hỗ trợ"); `click_nle_convert` vẫn
    /// kiểm tra và báo "chưa được hỗ trợ" như Python cho chắc.
    pub fn can_convert(&mut self) -> bool {
        let exists = self.check.ok(&self.path, PathKind::Exists);
        exists && self.mode().is_some() && !self.busy
    }

    /// Điền FPS và DF/NDF đọc được từ project CapCut vừa chọn.
    pub fn apply_autofill(&mut self, fill: capcut::Autofill) {
        self.fps = fill.fps;
        self.df_ndf = fill.df_ndf;
    }
}

pub enum Event {
    /// Cần người dùng chỉ file media bị mất: giao diện mở hộp chọn file rồi trả lời qua `reply` (`None` là bỏ qua).
    NeedRelink { file_name: String, original: String, reply: mpsc::Sender<Option<PathBuf>> },
    /// Server đã chuyển đổi và trừ phí: giao diện hỏi nơi lưu rồi ghi file.
    Converted(Unsaved),
    /// Thất bại: hộp thoại lỗi có tiêu đề `title_key`. Lỗi do server báo mang tiêu đề "Lỗi Server" (`Server Error`);
    /// lỗi đọc file, mạng hay phản hồi hỏng là "Lỗi" (`Error`); kết quả nhận về không dựng được thành file là "Lỗi file"
    /// (`File Error`, như khối `try` bên trong của bản Python).
    Failed { title_key: &'static str, text: String },
}

pub struct Job {
    pub mode: NleMode,
    /// Thư mục project CapCut hoặc file XML (đã bỏ khoảng trắng hai đầu).
    pub path: String,
    /// Hai cài đặt gửi nguyên văn lên server (chỉ chiều CapCut → FCP7).
    pub fps: String,
    pub df_ndf: String,
    pub relink: bool,
    pub memory: Arc<Mutex<Relink>>,
    /// Chỉ dùng để ghi log sử dụng: phí do server tính trong chính request chuyển đổi.
    pub bill: Billing,
    pub lang: Lang,
}

/// Hỏi người dùng file media bị mất: gửi yêu cầu về luồng giao diện và chờ câu trả lời. Giao diện đã đóng hay người dùng
/// huỷ đều là `None`.
fn ask_relink(out: &ToolOut, file_name: &str, original: &str) -> Option<String> {
    let (reply, answer) = mpsc::channel();
    let request = Event::NeedRelink { file_name: file_name.to_string(), original: original.to_string(), reply };
    out.send(ToolEvent::Nle(request));
    answer.recv().ok().flatten().map(|picked| picked.to_string_lossy().into_owned())
}

/// Việc nền của nút CHUYỂN ĐỔI.
pub fn run(svc: &Service, out: &ToolOut, job: Job) {
    let Job { mode, path, fps, df_ndf, relink, memory, bill, lang } = job;
    let fail = |title_key: &'static str, text: String| out.send(ToolEvent::Nle(Event::Failed { title_key, text }));

    // 1. Nội dung gửi lên server: file XML nguyên văn, hoặc project CapCut kèm timecode đọc từ file media trên máy.
    let (file_data, project_name) = match mode {
        NleMode::Fcp7ToCapCut => match save::read_xml(Path::new(&path)) {
            Ok(xml) => (xml, String::new()),
            Err(e) => return fail("dlg_error", e),
        },
        NleMode::CapCutToFcp7 => {
            let mut ask = |file_name: &str, original: &str| ask_relink(out, file_name, original);
            let mut memory = memory.lock().unwrap_or_else(PoisonError::into_inner);
            let settings = capcut::Settings { fps: &fps, df_ndf: &df_ndf };
            match capcut::prepare(&path, relink, &mut memory, &mut ask, settings) {
                Ok(prepared) => (prepared.payload, prepared.project_name),
                Err(e) => return fail("dlg_error", e),
            }
        }
    };

    // 2. Gửi: server trừ phí ngay trong request này. `status` phải đúng là "success".
    let res = match svc.convert_nle(&bill.token, mode, &file_data) {
        Ok(res) => res,
        Err(e) => return fail("dlg_error", e.to_string()),
    };
    let deduction = match nle::check_response(&res) {
        Ok(deduction) => deduction,
        Err(NleFailure::Server(message)) => {
            return fail("msg_server_error", message.unwrap_or_else(|| tr(lang, "msg_server_error").to_string()));
        }
        Err(NleFailure::BadResponse(text)) => return fail("dlg_error", text),
    };
    let amounts = Amounts { gold: deduction.gold_deducted, coin: deduction.coin_deducted };
    out.send(ToolEvent::Deducted { token: bill.token.clone(), deduction });

    // 3. Kết quả chờ lưu. Server đã trừ phí nên nội dung rỗng/hỏng vẫn phải ghi log sử dụng (Python ghi ra file rỗng).
    let event = match nle::result_file(&res) {
        None => Event::Failed { title_key: "dlg_error", text: tr(lang, "msg_conv_empty_result").to_string() },
        Some(result) => match mode {
            NleMode::CapCutToFcp7 => Event::Converted(Unsaved::Xml {
                parent_dir: save::xml_parent_dir(&path),
                name: project_name,
                text: result,
            }),
            NleMode::Fcp7ToCapCut => match save::parse_capcut_result(&result) {
                Ok(files) => {
                    Event::Converted(Unsaved::CapCut { timeline: save::timeline_name(Path::new(&path)), files })
                }
                Err(e) => Event::Failed {
                    title_key: "dlg_file_error",
                    text: super::fill(tr(lang, "msg_nle_save_error"), &[("e", &e)]),
                },
            },
        },
    };
    out.send(ToolEvent::Nle(event));
    bill.log_usage(svc, "NLE Convert", &json!({"mode": mode.code()}), amounts);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_follow_the_python_tab() {
        let st = NleState::default();
        assert_eq!((st.source, st.dest), (NleApp::CapCut, NleApp::Fcp7));
        assert_eq!(st.mode(), Some(NleMode::CapCutToFcp7));
        assert_eq!((st.fps.as_str(), st.df_ndf, st.relink), ("30", "NDF", true));
        assert!(st.path.is_empty() && !st.busy && st.unsaved.is_none());
    }

    #[test]
    fn changing_the_direction_clears_the_path_only_when_it_changes() {
        let mut st = NleState { path: "C:/x".into(), ..NleState::default() };
        st.set_source(NleApp::CapCut);
        st.set_dest(NleApp::Fcp7);
        assert_eq!(st.path, "C:/x", "chọn lại đúng mục đang chọn thì giữ nguyên");

        st.set_source(NleApp::Fcp7);
        assert!(st.path.is_empty());
        assert_eq!(st.mode(), None, "FCP7 sang FCP7 không phải một chiều chuyển đổi");
        st.path = "D:/y".into();
        st.set_dest(NleApp::CapCut);
        assert!(st.path.is_empty());
        assert_eq!(st.mode(), Some(NleMode::Fcp7ToCapCut));
        // Hai cài đặt FPS và DF/NDF được giữ qua các lần đổi chiều (biến `cc_*_var` của Python).
        st.fps = "25".into();
        st.set_source(NleApp::Resolve);
        assert_eq!(st.fps, "25");
    }

    #[test]
    fn convert_button_needs_an_existing_path_a_supported_direction_and_an_idle_tool() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.xml");
        std::fs::write(&file, "x").unwrap();

        let mut st = NleState::default();
        assert!(!st.can_convert(), "ô trống");
        // `os.path.exists`: cả thư mục lẫn file đều được, khoảng trắng hai đầu được bỏ.
        st.path = format!("  {}  ", dir.path().display());
        assert!(st.can_convert());
        st.path = file.to_string_lossy().into_owned();
        assert!(st.can_convert());
        st.busy = true;
        assert!(!st.can_convert(), "đang chạy thì khoá nút");
        st.busy = false;
        st.set_dest(NleApp::Resolve);
        st.path = file.to_string_lossy().into_owned();
        assert!(!st.can_convert(), "chiều chưa hỗ trợ");
        st.set_source(NleApp::Fcp7);
        st.set_dest(NleApp::CapCut);
        st.path = dir.path().join("khong_co").to_string_lossy().into_owned();
        assert!(!st.can_convert(), "đường dẫn không có thật");
    }

    #[test]
    fn autofill_replaces_the_two_settings() {
        let mut st = NleState::default();
        st.apply_autofill(capcut::Autofill { fps: "29.97".into(), df_ndf: nle::DF });
        assert_eq!((st.fps.as_str(), st.df_ndf), ("29.97", "DF"));
    }
}
