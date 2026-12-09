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
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError, mpsc},
};

use peamark_core::{
    i18n::{Lang, tr},
    service::Service,
    tools::nle::{
        self, NleApp, NleFailure, NleMode,
        capcut::{self, ClipReport},
        relink::Relink,
        save,
        sony_meta::Embedded,
        timecode,
    },
};
use serde_json::json;

use super::{Amounts, Billing, LogBox, LogKind, PathCheck, PathKind, ToolEvent, ToolId, fill};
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

/// Tên của nguồn một giá trị đã đọc được (timecode không phải mặc định, hoặc fps), để hiện cho người dùng.
fn source_name(lang: Lang, label: &str) -> &str {
    match label {
        timecode::SRC_SIDECAR => tr(lang, "lbl_nle_src_sidecar"),
        timecode::SRC_SONY_META => tr(lang, "lbl_nle_src_embedded"),
        _ => tr(lang, "lbl_nle_src_unknown"),
    }
}

/// Vì sao một clip phải dùng timecode mặc định.
fn why_default(lang: Lang, clip: &ClipReport) -> String {
    if !clip.exists {
        return fill(tr(lang, "msg_nle_why_missing"), &[("path", &clip.path)]);
    }
    match &clip.embedded {
        Some(Embedded::Unreadable(e)) => fill(tr(lang, "msg_nle_why_unreadable"), &[("e", e)]),
        Some(Embedded::Found(_)) => tr(lang, "msg_nle_why_no_tc").to_string(),
        Some(Embedded::NoMetadata) | None => tr(lang, "msg_nle_why_no_meta").to_string(),
    }
}

/// Một dòng log cho một clip video: timecode, fps và nguồn của chúng, hoặc lý do phải dùng timecode mặc định.
fn clip_line(lang: Lang, clip: &ClipReport) -> (LogKind, String) {
    let meta = &clip.meta;
    let fps = if meta.fps == "0" { "?" } else { meta.fps.as_str() };
    if meta.src_tc == timecode::SRC_DEFAULT {
        let why = why_default(lang, clip);
        let args = [("tc", meta.tc.as_str()), ("fps", fps), ("name", clip.name.as_str()), ("why", why.as_str())];
        (LogKind::Warning, fill(tr(lang, "msg_nle_clip_default"), &args))
    } else {
        let args = [
            ("tc", meta.tc.as_str()),
            ("fps", fps),
            ("tc_src", source_name(lang, meta.src_tc)),
            ("fps_src", source_name(lang, meta.src_fps)),
            ("name", clip.name.as_str()),
        ];
        (LogKind::Plain, fill(tr(lang, "msg_nle_clip_ok"), &args))
    }
}

/// Log timecode/fps của từng clip video trong project CapCut vừa quét: một dòng đầu đề rồi mỗi clip một dòng. File không
/// phải video và file lặp lại (cùng đường dẫn, như video và âm thanh tách ra từ nó) bị bỏ qua; không có clip nào thì không
/// có dòng nào.
pub fn clip_log(lang: Lang, clips: &[ClipReport]) -> Vec<(LogKind, String)> {
    let mut seen = HashSet::new();
    let videos: Vec<&ClipReport> =
        clips.iter().filter(|clip| clip.meta.src_tc != timecode::SRC_SKIP && seen.insert(clip.path.as_str())).collect();
    if videos.is_empty() {
        return Vec::new();
    }
    let header = fill(tr(lang, "msg_nle_clips_header"), &[("n", &videos.len().to_string())]);
    let mut lines = vec![(LogKind::Header, header)];
    lines.extend(videos.into_iter().map(|clip| clip_line(lang, clip)));
    lines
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
                Ok(prepared) => {
                    for (kind, text) in clip_log(lang, &prepared.clips) {
                        out.log(ToolId::Nle, kind, text, false);
                    }
                    (prepared.payload, prepared.project_name)
                }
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

    // ----- log từng clip ------------------------------------------------------------------------------------------

    fn meta(tc: &str, fps: &str, src_tc: &'static str, src_fps: &'static str) -> timecode::MediaMeta {
        timecode::MediaMeta { tc: tc.to_string(), fps: fps.to_string(), src_tc, src_fps }
    }

    fn clip(path: &str, exists: bool, meta: timecode::MediaMeta, embedded: Option<Embedded>) -> ClipReport {
        let name = path.rsplit(['/', '\\']).next().unwrap().to_string();
        ClipReport { name, path: path.to_string(), exists, meta, embedded }
    }

    fn found(tc: Option<&str>, fps: Option<f64>) -> Option<Embedded> {
        Some(Embedded::Found(peamark_core::tools::nle::sony_meta::SonyMeta { tc: tc.map(str::to_string), fps }))
    }

    /// Một clip cho mỗi cách ra được dòng log: đọc được từ sidecar, từ file, hoặc phải dùng mặc định vì từng lý do.
    fn every_kind_of_clip() -> Vec<ClipReport> {
        let default = || meta(timecode::DEFAULT_TIMECODE, "0", timecode::SRC_DEFAULT, timecode::SRC_UNKNOWN);
        vec![
            clip("D:/a/C1.MP4", true, meta("04:37:55:10", "25", "sidecar", "sidecar"), None),
            clip(
                "D:/a/C2.MP4",
                true,
                meta("12:25:30:12", "24", timecode::SRC_SONY_META, timecode::SRC_SONY_META),
                found(Some("12:25:30:12"), Some(24.0)),
            ),
            clip("D:\\a\\C3.MP4", false, default(), Some(Embedded::Unreadable("Access is denied.".to_string()))),
            clip("D:/a/C4.MP4", true, default(), Some(Embedded::NoMetadata)),
            clip("D:/a/C5.MP4", true, default(), Some(Embedded::Unreadable("Access is denied.".to_string()))),
            clip(
                "D:/a/C6.MP4",
                true,
                meta(timecode::DEFAULT_TIMECODE, "25", "default", timecode::SRC_SONY_META),
                found(None, Some(25.0)),
            ),
        ]
    }

    #[test]
    fn the_log_has_a_header_and_one_line_per_distinct_video() {
        let first = clip("D:/a/C1.MP4", true, meta("04:37:55:10", "25", "sidecar", "sidecar"), None);
        let audio = clip("D:/a/voice.wav", true, meta("", "0", timecode::SRC_SKIP, timecode::SRC_UNKNOWN), None);
        let second = clip(
            "D:/a/C2.MP4",
            true,
            meta("12:25:30:12", "24", timecode::SRC_SONY_META, timecode::SRC_SONY_META),
            found(Some("12:25:30:12"), Some(24.0)),
        );
        // Cùng đường dẫn xuất hiện hai lần (video và âm thanh tách ra) thì chỉ một dòng; file không phải video bị bỏ.
        let lines = clip_log(Lang::Vi, &[first.clone(), audio.clone(), second, first]);
        assert_eq!(
            lines,
            [
                (LogKind::Header, "Timecode và fps của 2 clip video:".to_string()),
                (
                    LogKind::Plain,
                    "C1.MP4 → 04:37:55:10 · 25 fps   [timecode: file sidecar XML · fps: file sidecar XML]".to_string()
                ),
                (
                    LogKind::Plain,
                    "C2.MP4 → 12:25:30:12 · 24 fps   [timecode: metadata trong file video · fps: metadata trong file video]"
                        .to_string()
                ),
            ]
        );
        // Không có clip video nào thì không có dòng nào, kể cả đầu đề.
        assert!(clip_log(Lang::Vi, &[]).is_empty());
        assert!(clip_log(Lang::Vi, &[audio]).is_empty());
    }

    #[test]
    fn a_clip_on_the_default_timecode_is_a_warning_that_says_why() {
        let clips = every_kind_of_clip();
        let line = |index: usize| clip_line(Lang::Vi, &clips[index]);
        assert_eq!(
            line(2),
            (
                LogKind::Warning,
                "⚠ C3.MP4 → 01:00:00:00 (mặc định) · ? fps   [không thấy file trên máy này: D:\\a\\C3.MP4]".to_string()
            )
        );
        assert_eq!(
            line(3),
            (
                LogKind::Warning,
                "⚠ C4.MP4 → 01:00:00:00 (mặc định) · ? fps   [file không có metadata Sony NonRealTimeMeta \
                 (không phải clip Sony, hoặc đã bị xuất lại)]"
                    .to_string()
            )
        );
        assert_eq!(
            line(4),
            (
                LogKind::Warning,
                "⚠ C5.MP4 → 01:00:00:00 (mặc định) · ? fps   [không mở được file: Access is denied.]".to_string()
            )
        );
        // Có metadata nhưng không có timecode: fps vẫn đọc được và hiện ra.
        assert_eq!(
            line(5),
            (
                LogKind::Warning,
                "⚠ C6.MP4 → 01:00:00:00 (mặc định) · 25 fps   [metadata Sony không có timecode bắt đầu]".to_string()
            )
        );
        // Chưa đọc file mà vẫn mặc định (không xảy ra với clip thật) thì nói như file không có metadata.
        let unread = clip("D:/a/C7.MP4", true, meta(timecode::DEFAULT_TIMECODE, "0", "default", "unknown"), None);
        assert_eq!(clip_line(Lang::Vi, &unread).1, why_text(Lang::Vi, "msg_nle_why_no_meta", "C7.MP4"));
    }

    /// Dòng cảnh báo của clip `name` với lý do `why_key` (không điền chỗ trống nào).
    fn why_text(lang: Lang, why_key: &str, name: &str) -> String {
        let args = [("tc", "01:00:00:00"), ("fps", "?"), ("name", name), ("why", tr(lang, why_key))];
        fill(tr(lang, "msg_nle_clip_default"), &args)
    }

    #[test]
    fn the_sources_of_each_value_get_their_own_names_and_an_unknown_fps_is_a_question_mark() {
        // Timecode từ sidecar nhưng fps phải lấy từ file (và ngược lại); fps "0" là chưa biết.
        let mixed = clip("D:/a/C1.MP4", true, meta("00:02:00:00", "30", "sidecar", timecode::SRC_SONY_META), None);
        assert_eq!(
            clip_line(Lang::Vi, &mixed),
            (
                LogKind::Plain,
                "C1.MP4 → 00:02:00:00 · 30 fps   [timecode: file sidecar XML · fps: metadata trong file video]"
                    .to_string()
            )
        );
        let no_fps =
            clip("D:/a/C2.MP4", true, meta("12:30:59:24", "0", timecode::SRC_SONY_META, timecode::SRC_UNKNOWN), None);
        assert_eq!(
            clip_line(Lang::Vi, &no_fps),
            (
                LogKind::Plain,
                "C2.MP4 → 12:30:59:24 · ? fps   [timecode: metadata trong file video · fps: không rõ]".to_string()
            )
        );
        // fps lẻ giữ nguyên chữ của `timecode_map` (29.97, không phải 30).
        let ntsc = clip("D:/a/C3.MP4", true, meta("00:01:00:00", "29.97", "sidecar", "sidecar"), None);
        assert!(clip_line(Lang::Vi, &ntsc).1.contains("· 29.97 fps"));
    }

    #[test]
    fn every_language_fills_every_blank_and_reads_differently() {
        let clips = every_kind_of_clip();
        let mut seen = HashSet::new();
        for lang in Lang::ALL {
            let lines = clip_log(lang, &clips);
            assert_eq!(lines.len(), clips.len() + 1);
            for (kind, text) in &lines {
                assert!(!text.contains('{') && !text.contains('}'), "{lang:?} {kind:?}: {text}");
                assert!(!text.starts_with("msg_") && !text.starts_with("lbl_"), "thiếu khoá dịch: {text}");
            }
            seen.insert(lines.iter().map(|(_, text)| text.clone()).collect::<Vec<_>>());
        }
        assert_eq!(seen.len(), Lang::ALL.len(), "mỗi ngôn ngữ một bản dịch riêng");
    }
}
