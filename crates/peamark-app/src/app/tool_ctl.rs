//! Điều khiển các công cụ (Dung lượng, Dọn dẹp, Lọc file, Preset, C1 → XMP Mix, NLE Convert): đọc biểu mẫu, kiểm tra đầu
//! vào theo đúng thứ tự của bản Python, chạy việc nền và nhận kết quả để cập nhật log, nút bấm, số dư.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use chrono::Local;
use eframe::egui::ViewportCommand;
use peamark_core::{
    i18n::tr,
    service::PayError,
    tools::{
        clean::CleanParams,
        convert as convert_core,
        nle::{self as nle_core, NleApp, NleMode, capcut, save as nle_save},
        pathutil, pytext,
        space::{self as space_core, SpaceScan},
        transfer as transfer_core,
    },
};

use super::{ConfirmAction, Dialog, Page, PeaMarkApp, ToastKind};
use crate::{
    platform::FileType,
    tools::{
        Billing, LogKind, PathKind, ToolEvent, ToolId, c1xmp as c1xmp_tool, clean as clean_tool, clean_path_text,
        existing_dir, fill,
        filter::{
            self as filter_tool, BuildJob, Dropped, FilterMode, ListTarget, MoveJob, PendingMove, PrepareJob, Progress,
            Start, SyncMode, TransferJob,
        },
        nle::{self as nle_tool, Unsaved as NleUnsaved},
        path_is, preset as preset_tool, space as space_tool,
    },
};

/// Thời gian giữ thanh tiến trình sau chữ "Hoàn tất!" (`time.sleep(0.3)` của bản Python).
const PROGRESS_LINGER_SECS: f64 = 0.3;

/// Ô đường dẫn nào đang được chọn bằng nút 📁.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrowseTarget {
    Space(usize),
    Clean,
    /// Thư mục dự án của tab Tạo list (`FilterState::list_dir`).
    BuildList,
    /// Thư mục dự án của tab Lọc file (`FilterState::filter_dir`).
    Filter,
    /// Thư mục nguồn của chế độ Lọc & Sao chép (`TransferState::source`).
    TransferSource,
    /// Danh sách lọc là một thư mục (`TransferState::list`).
    TransferListDir,
    /// Danh sách lọc là một file .txt (`TransferState::list`).
    TransferListFile,
    /// Thư mục nguồn của tab Preset (cả ba chế độ).
    PresetFolder,
    /// Thư mục chứa file `.cos` của tab C1 → XMP Mix.
    C1xFolder,
    /// File Preset XMP mẫu của tab C1 → XMP Mix.
    C1xTemplate,
}

impl PeaMarkApp {
    /// Trừ phí và log sử dụng của một công cụ: giá lấy từ bảng giá của server tại thời điểm bấm nút.
    fn billing(&self, key: &'static str) -> Billing {
        Billing { token: self.session.token().to_string(), key, paid: self.session.costs().is_paid(key) }
    }

    fn warn(&mut self, key: &'static str) {
        self.dialog = Some(Dialog::Info { title_key: "dlg_warning", text: tr(self.lang(), key).to_string() });
    }

    // ----- Chọn thư mục / file --------------------------------------------------------------------------------

    /// Nút 📁 của một ô đường dẫn: `askdirectory()` rồi `normpath` (huỷ thì giữ nguyên).
    pub(crate) fn browse_dir(&mut self, target: BrowseTarget) {
        let transfer = &self.tools.filter.transfer;
        let (title_key, start) = match target {
            BrowseTarget::Space(i) => ("title_pick_dir", self.tools.space.dirs.get(i).cloned().unwrap_or_default()),
            BrowseTarget::Clean => ("title_pick_dir", self.tools.clean.dir.clone()),
            BrowseTarget::BuildList => ("title_pick_dir", self.tools.filter.list_dir.clone()),
            BrowseTarget::Filter => ("title_pick_dir", self.tools.filter.filter_dir.clone()),
            BrowseTarget::TransferSource => ("title_pick_dir", clean_path_text(&transfer.source).to_string()),
            // Đang là thư mục thì mở sẵn ở đó, không thì mở ở thư mục nguồn.
            BrowseTarget::TransferListDir => {
                let list = clean_path_text(&transfer.list);
                let start = if Path::new(list).is_dir() { list } else { clean_path_text(&transfer.source) };
                ("title_tr_pick_list_dir", start.to_string())
            }
            BrowseTarget::PresetFolder => ("title_pick_dir", self.tools.preset.folder.clone()),
            BrowseTarget::C1xFolder => ("title_pick_dir", self.tools.c1x.folder.clone()),
            BrowseTarget::C1xTemplate | BrowseTarget::TransferListFile => return,
        };
        let Some(picked) = (self.hooks.pick_folder)(tr(self.lang(), title_key), &start) else {
            return;
        };
        let text = pathutil::normpath(&picked).to_string_lossy().into_owned();
        match target {
            BrowseTarget::Space(i) => {
                if let Some(slot) = self.tools.space.dirs.get_mut(i) {
                    *slot = text;
                }
            }
            BrowseTarget::Clean => self.tools.clean.dir = text,
            BrowseTarget::BuildList => self.tools.filter.list_dir = text,
            BrowseTarget::Filter => self.tools.filter.filter_dir = text,
            BrowseTarget::TransferSource => self.tools.filter.transfer.source = text,
            BrowseTarget::TransferListDir => self.tools.filter.transfer.list = text,
            BrowseTarget::PresetFolder => self.tools.preset.folder = text,
            BrowseTarget::C1xFolder => self.tools.c1x.folder = text,
            BrowseTarget::C1xTemplate | BrowseTarget::TransferListFile => {}
        }
    }

    /// Nút chọn file: `askopenfilename(filetypes=[...])` rồi `normpath` (huỷ thì giữ nguyên). Dùng cho ô file XMP mẫu của
    /// tab C1 → XMP Mix và nút 📄 (danh sách lọc là file .txt) của chế độ Lọc & Sao chép; mọi ô khác là ô thư mục.
    pub(crate) fn browse_file(&mut self, target: BrowseTarget) {
        let lang = self.lang();
        let all_files: FileType<'_> = (tr(lang, "lbl_all_files"), &["*"]);
        let picked = match target {
            BrowseTarget::C1xTemplate => {
                let types = [(tr(lang, "lbl_xmp_files"), &["xmp"][..]), all_files];
                (self.hooks.pick_file)(None, None, &types)
            }
            BrowseTarget::TransferListFile => {
                let types = [(tr(lang, "lbl_text_files"), &["txt"][..]), all_files];
                (self.hooks.pick_file)(Some(tr(lang, "title_pick_txt")), None, &types)
            }
            _ => return,
        };
        let Some(picked) = picked else {
            return;
        };
        let text = pathutil::normpath(&picked).to_string_lossy().into_owned();
        match target {
            BrowseTarget::C1xTemplate => self.tools.c1x.template = text,
            BrowseTarget::TransferListFile => self.tools.filter.transfer.list = text,
            _ => {}
        }
    }

    // ----- Dung lượng -----------------------------------------------------------------------------------------

    /// Thêm một ô thư mục nguồn (nút "+").
    pub(crate) fn space_add_dir(&mut self) {
        self.tools.space.dirs.push(String::new());
    }

    /// Bỏ một ô thư mục nguồn (nút "x"); luôn giữ lại ít nhất một ô.
    pub(crate) fn space_remove_dir(&mut self, index: usize) {
        let dirs = &mut self.tools.space.dirs;
        if dirs.len() > 1 && index < dirs.len() {
            dirs.remove(index);
        }
    }

    /// Nút QUÉT & TÍNH TOÁN (`run_optimize`).
    pub(crate) fn click_space_scan(&mut self) {
        if self.tools.space.busy || !self.guard_tool_run() {
            return;
        }
        // Python xoá lựa chọn cũ ngay khi bấm nút, kể cả khi sau đó giá trị nhập sai.
        self.tools.space.selected.clear();
        let st = &self.tools.space;
        let limit_bytes = match space_core::parse_limit(&st.limit, &st.minus) {
            Ok(bytes) => bytes,
            Err(e) => {
                self.warn(space_tool::limit_error_key(e));
                return;
            }
        };
        let scan = SpaceScan {
            dirs: space_core::resolve_dirs(&st.dirs),
            include_dirs: st.include_dirs,
            include_video: st.include_video,
            include_raw: st.include_raw,
            include_image: st.include_image,
            start_stem: space_core::start_stem_of(&st.start_file),
        };
        let job = space_tool::Job {
            scan,
            limit_bytes,
            sequential: st.sequential,
            limit_text: st.limit.clone(),
            bill: self.billing("opt"),
            lang: self.lang(),
        };
        self.tools.space.busy = true;
        self.tasks.run_tool(ToolId::Space, move |svc, out| space_tool::run(svc, out, job));
    }

    /// Nút MỞ EXPLORER & CHỌN: thu nhỏ cửa sổ rồi mở từng thư mục và chọn các mục đã tính được.
    pub(crate) fn click_space_reveal(&mut self) {
        if self.tools.space.busy || self.tools.space.selected.is_empty() {
            return;
        }
        let items = self.tools.space.selected.clone();
        let reveal = self.hooks.reveal.clone();
        self.tools.space.busy = true;
        self.ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
        self.tasks.run_tool(ToolId::Space, move |_, out| space_tool::reveal(out, &reveal, &items));
    }

    // ----- Dọn dẹp --------------------------------------------------------------------------------------------

    fn clean_params(&self, dir: PathBuf) -> CleanParams {
        let st = &self.tools.clean;
        CleanParams { dir, mode: st.mode, keep: st.keep, dup_newest: st.dup_newest, dup_rename: st.dup_rename }
    }

    /// Nút QUÉT (`run_clean`): trừ phí `clean`, quét, ghi log sử dụng.
    pub(crate) fn click_clean_scan(&mut self) {
        if self.tools.clean.busy || !self.guard_tool_run() {
            return;
        }
        self.tools.clean.scan = Default::default();
        let Some(dir) = existing_dir(&self.tools.clean.dir) else {
            self.tools.clean.log.write(LogKind::Error, tr(self.lang(), "msg_invalid_dir"), true);
            return;
        };
        let job = clean_tool::Job {
            action: clean_tool::Action::Scan,
            params: self.clean_params(dir),
            scan: Default::default(),
            bill: self.billing("clean"),
            lang: self.lang(),
        };
        self.tools.clean.busy = true;
        self.tasks.run_tool(ToolId::Clean, move |svc, out| clean_tool::run(svc, out, job));
    }

    /// Nút DỜI VÀO TO_DELETE (`move_to_predel`).
    pub(crate) fn click_clean_predel(&mut self) {
        if !self.tools.clean.can_act() || !self.guard_tool_run() {
            return;
        }
        self.start_clean_action(clean_tool::Action::MoveToPredel);
    }

    /// Nút XÓA VĨNH VIỄN: hỏi xác nhận trước (`delete_clean_files`).
    pub(crate) fn click_clean_delete(&mut self) {
        if !self.tools.clean.can_act() || !self.guard_tool_run() {
            return;
        }
        self.dialog = Some(Dialog::Confirm {
            title_key: "title_confirm",
            text: peamark_core::i18n::tooltip(self.lang(), "tt_btn_delete").to_string(),
            action: ConfirmAction::CleanDelete,
        });
    }

    fn start_clean_action(&mut self, action: clean_tool::Action) {
        let Some(dir) = existing_dir(&self.tools.clean.dir) else {
            self.tools.clean.log.write(LogKind::Error, tr(self.lang(), "msg_invalid_dir"), true);
            return;
        };
        let job = clean_tool::Job {
            action,
            params: self.clean_params(dir),
            scan: self.tools.clean.scan.clone(),
            bill: self.billing("clean"),
            lang: self.lang(),
        };
        self.tools.clean.busy = true;
        self.tasks.run_tool(ToolId::Clean, move |svc, out| clean_tool::run(svc, out, job));
    }

    // ----- Tạo list và Lọc file ---------------------------------------------------------------------------------

    /// Nút XUẤT .TXT (nút TẠO LIST của bản Python, `run_build_list`), ở tab Tạo list: ghi `<tên thư mục>.txt` theo kiểu
    /// ngăn cách đang chọn. Kết quả ghi vào log của tab đó.
    pub(crate) fn click_build_list(&mut self) {
        self.start_list(ListTarget::File);
    }

    /// Nút SAO CHÉP, ở tab Tạo list: cùng quy trình với XUẤT .TXT (kiểm tra đầu vào, trừ phí `tools`, log sử dụng) và cùng
    /// nội dung theo kiểu ngăn cách đang chọn, nhưng chép danh sách vào clipboard thay vì ghi file `.txt`.
    pub(crate) fn click_copy_list(&mut self) {
        self.start_list(ListTarget::Clipboard);
    }

    fn start_list(&mut self, target: ListTarget) {
        if self.tools.filter.busy || !self.guard_tool_run() {
            return;
        }
        let lang = self.lang();
        // Chỉ đọc thư mục và bộ đuôi file của tab Tạo list.
        let Some(dir) = existing_dir(&self.tools.filter.list_dir) else {
            self.tools.filter.list_log.write(LogKind::Error, tr(lang, "msg_invalid_dir"), true);
            return;
        };
        let exts = self.tools.filter.list_exts.selected();
        if exts.is_empty() {
            self.tools.filter.list_log.write(LogKind::Error, tr(lang, "msg_no_ext"), true);
            return;
        }
        let format = self.tools.filter.list_format;
        let job = BuildJob { dir, exts, format, target, bill: self.billing("tools"), lang };
        self.tools.filter.busy = true;
        self.tasks.run_tool(ToolId::BuildList, move |svc, out| filter_tool::build_list(svc, out, job));
    }

    /// Ba nút lọc RAW (`_execute_smart_sync`), ở tab Lọc file: miễn phí và không ghi log sử dụng.
    ///
    /// THEO TXT mở hộp chọn file .txt và THEO THƯ MỤC mở hộp chọn thư mục khách trả về ngay đây, sau khi kiểm tra đăng
    /// nhập, thư mục dự án (và, với THEO THƯ MỤC, đuôi file) nhưng trước khi tạo `Selects` và quét RAW: quét thư mục lớn
    /// mất lâu, và dự án không có RAW sẽ kết thúc bằng lỗi trước khi người dùng kịp chọn. (Bản Python quét trước rồi mới
    /// hỏi.) Huỷ hộp chọn thì dừng im lặng: chưa quét, chưa tạo gì, không ghi log. TỰ ĐỘNG QUÉT không hỏi gì nên vẫn quét
    /// trước như Python.
    pub(crate) fn click_sync(&mut self, mode: SyncMode) {
        if self.tools.filter.busy || !self.guard_tool_run() {
            return;
        }
        let lang = self.lang();
        // Chỉ đọc thư mục và bộ đuôi file của tab Lọc file (chế độ TXT không dùng đuôi file, nhưng vẫn truyền đi như
        // Python).
        let Some(dir) = existing_dir(&self.tools.filter.filter_dir) else {
            self.tools.filter.log.write(LogKind::Error, tr(lang, "msg_invalid_dir"), true);
            return;
        };
        let exts = self.tools.filter.filter_exts.selected();
        let start = match mode {
            SyncMode::Txt => {
                let types = [(tr(lang, "lbl_text_files"), &["txt"][..])];
                let Some(txt) = (self.hooks.pick_file)(Some(tr(lang, "title_pick_txt")), None, &types) else {
                    return;
                };
                Start::Txt(txt)
            }
            SyncMode::Folder => {
                // Thiếu đuôi file thì báo ngay, đừng bắt người dùng chọn thư mục rồi mới báo (Python kiểm tra bước này
                // trước khi hỏi thư mục).
                if exts.is_empty() {
                    self.tools.filter.log.write(LogKind::Error, tr(lang, "msg_pick_ext"), true);
                    return;
                }
                let start_dir = &self.tools.filter.filter_dir;
                let Some(folder) = (self.hooks.pick_folder)(tr(lang, "title_pick_client_dir"), start_dir) else {
                    return;
                };
                Start::Folder(folder)
            }
            SyncMode::Image => Start::Image,
        };
        self.tools.filter.busy = true;
        self.tools.filter.progress = None;
        let job = PrepareJob { dir, start, exts, lang };
        self.tasks.run_tool(ToolId::Filter, move |_, out| filter_tool::prepare(out, job));
    }

    /// Nút BẮT ĐẦU của chế độ Lọc & Sao chép: miễn phí và không ghi log sử dụng.
    ///
    /// Kiểm tra đầu vào trước, theo thứ tự thư mục nguồn -> đuôi file -> danh sách lọc (lỗi ghi vào log của tab, như ba
    /// nút lọc RAW), rồi MỚI mở hộp chọn thư mục lưu: giao diện không có ô thư mục đích. Huỷ hộp chọn thì dừng im lặng,
    /// chưa quét và chưa tạo gì. Thư mục lưu trùng thư mục nguồn thì báo lỗi (chép một file lên chính nó là vô nghĩa).
    /// Từ đó mọi thứ chạy trên luồng nền (`filter_tool::transfer`) và không hỏi gì thêm: người dùng đã chọn rõ nơi lưu,
    /// hành động và cách xử lý trùng tên.
    pub(crate) fn click_transfer_start(&mut self) {
        if self.tools.filter.busy || !self.guard_tool_run() {
            return;
        }
        let lang = self.lang();
        let st = self.tools.filter.transfer.clone();
        let fail = |app: &mut PeaMarkApp, text: String| app.tools.filter.log.write(LogKind::Error, &text, true);

        let Some(source) = existing_dir(clean_path_text(&st.source)) else {
            fail(self, tr(lang, "msg_invalid_dir").to_string());
            return;
        };
        let exts = st.exts();
        if exts.is_empty() {
            fail(self, tr(lang, "msg_no_ext").to_string());
            return;
        }
        let list_text = clean_path_text(&st.list);
        let list = if list_text.is_empty() {
            None
        } else {
            let path = PathBuf::from(list_text);
            if !path.exists() {
                fail(self, fill(tr(lang, "msg_tr_list_missing"), &[("path", list_text)]));
                return;
            }
            // File .txt đọc nhanh nên kiểm tra luôn ở đây: file rỗng hay không phải văn bản thì báo trước khi hỏi nơi
            // lưu. Thư mục có thể rất lớn nên chỉ duyệt ở luồng nền.
            if path.is_file()
                && let Err(text) = filter_tool::load_list(lang, &path)
            {
                fail(self, text);
                return;
            }
            Some(pathutil::normpath(&path))
        };

        // Đầu vào đã hợp lệ: lỗi kiểm tra của lần bấm trước còn trên màn hình không còn đúng nữa (kết quả của một lần chạy
        // trước thì giữ lại, vì người dùng có thể còn muốn xem nếu huỷ hộp chọn bên dưới).
        if self.tools.filter.log.lines().first().is_some_and(|line| line.kind == LogKind::Error) {
            self.tools.filter.log.clear();
        }

        // Hộp chọn thư mục lưu mở sẵn ở nơi lưu lần trước, không có thì ở thư mục chứa thư mục nguồn.
        let start = if Path::new(&st.last_dest).is_dir() {
            st.last_dest.clone()
        } else {
            source.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()
        };
        let Some(picked) = (self.hooks.pick_folder)(tr(lang, "title_tr_pick_dest"), &start) else {
            return;
        };
        let dest = pathutil::normpath(&picked);
        if transfer_core::same_path(&dest, &source) {
            fail(self, tr(lang, "msg_tr_same_dir").to_string());
            return;
        }

        let filter = &mut self.tools.filter;
        filter.transfer.last_dest = dest.to_string_lossy().into_owned();
        filter.busy = true;
        filter.log.clear();
        filter.progress =
            Some(Progress { done: 0, total: 0, text: tr(lang, "msg_tr_scanning").to_string(), hide_at: None });
        let job = TransferJob {
            source,
            dest,
            exts,
            recursive: st.recursive,
            list,
            match_mode: st.match_mode,
            action: st.action,
            on_conflict: st.on_conflict,
            lang,
        };
        self.tasks.run_tool(ToolId::Filter, move |_, out| filter_tool::transfer(out, job));
    }

    /// Chỉ nhận kéo-thả khi đang ở chế độ Lọc & Sao chép của tab Lọc file, đã đăng nhập, không bị khoá cập nhật, không
    /// có hộp thoại nào đang mở và không có việc đang chạy.
    pub(crate) fn drop_target_active(&self) -> bool {
        self.page == Page::Filter
            && self.tools.filter.mode == FilterMode::Transfer
            && self.session.is_logged_in()
            && !self.session.must_update()
            && self.dialog.is_none()
            && !self.tools.filter.busy
    }

    /// Thư mục và file .txt kéo từ Explorer thả vào cửa sổ (`TransferState::apply_drop` quyết định mục nào vào ô nào).
    /// Báo lại bằng thông báo nhanh để người dùng biết mỗi mục đã vào đâu.
    pub(crate) fn handle_dropped_files(&mut self, ctx: &eframe::egui::Context) {
        let dropped: Vec<PathBuf> =
            ctx.input(|i| i.raw.dropped_files.iter().map(|file| file.path().to_path_buf()).collect());
        if dropped.is_empty() || !self.drop_target_active() {
            return;
        }
        let lang = self.lang();
        let results = self.tools.filter.transfer.apply_drop(&dropped);
        let mut lines: Vec<String> = results
            .iter()
            .filter_map(|result| match result {
                Dropped::Source(path) => Some(fill(tr(lang, "msg_tr_dropped_source"), &[("path", path)])),
                Dropped::List(path) => Some(fill(tr(lang, "msg_tr_dropped_list"), &[("path", path)])),
                Dropped::Ignored => None,
            })
            .collect();
        let ignored = results.iter().filter(|result| **result == Dropped::Ignored).count();
        let any_taken = !lines.is_empty();
        if ignored > 0 {
            lines.push(fill(tr(lang, "msg_tr_dropped_ignored"), &[("n", &ignored.to_string())]));
        }
        let kind = if any_taken { ToastKind::Info } else { ToastKind::Warning };
        self.toast(kind, lines.join("\n"));
    }

    /// Trả lời hộp thoại xác nhận.
    pub(crate) fn answer_confirm(&mut self, action: ConfirmAction, yes: bool) {
        match action {
            ConfirmAction::CleanDelete => {
                if yes {
                    self.start_clean_action(clean_tool::Action::Delete);
                }
            }
            ConfirmAction::FilterMove => {
                let Some(pending) = self.tools.filter.pending.take() else {
                    self.tools.filter.busy = false;
                    return;
                };
                if !yes {
                    self.tools.filter.busy = false;
                    return;
                }
                self.tools.filter.progress = Some(Progress {
                    done: 0,
                    total: pending.candidates.len(),
                    text: tr(self.lang(), "msg_prepare").to_string(),
                    hide_at: None,
                });
                let job = MoveJob { project: pending.project, candidates: pending.candidates };
                self.tasks.run_tool(ToolId::Filter, move |_, out| filter_tool::move_files(out, job));
            }
        }
    }

    // ----- Preset (LR → C1, C1 → C1, LR → LR) -----------------------------------------------------------------

    /// Hộp cảnh báo khi một ô bù trừ không phải số hợp lệ. Python đọc các ô bù trừ muộn hơn (trong luồng nền, lỗi hiện
    /// thành "lỗi gửi lô"); ở đây báo ngay, trước khi hỏi thư mục xuất hay đọc file, và cũng không tính phí.
    fn parse_offsets(&mut self, text: &convert_core::C1OffsetText) -> Option<convert_core::C1Offsets> {
        match text.parse() {
            Ok(offsets) => Some(offsets),
            Err(bad) => {
                let lang = self.lang();
                let field = tr(lang, bad.field.label_key()).trim_end_matches(':');
                let text = fill(tr(lang, "msg_c1x_bad_number"), &[("field", field), ("text", &bad.text)]);
                self.dialog = Some(Dialog::Info { title_key: "dlg_warning", text });
                None
            }
        }
    }

    /// Nút CHUYỂN ĐỔI / BẮT ĐẦU XỬ LÝ của tab Preset: cả ba chế độ chỉ cần thư mục nguồn (không dùng file XMP mẫu).
    ///
    /// - LR → C1: gửi từng file `.xmp`/`.lrtemplate` lên server (server trừ phí từng file) và ghi `.costyle` ngay trong
    ///   thư mục nguồn.
    /// - C1 → C1, LR → LR: cộng bù trừ thẳng vào các file `.cos`/`.xmp` trong thư mục nguồn, sao lưu bản gốc trước.
    ///
    /// Bản gốc bị ghi đè (file `.costyle` có sẵn hoặc file sửa tại chỗ) được chép vào thư mục con `backup_…` kèm thời
    /// gian ngay trong thư mục nguồn.
    pub(crate) fn click_preset_start(&mut self) {
        if self.tools.preset.busy || !self.guard_tool_run() {
            return;
        }
        let lang = self.lang();
        let mode = self.tools.preset.mode;
        let folder_text = self.tools.preset.folder.trim().to_string();
        if !path_is(&folder_text, PathKind::Dir) {
            self.warn("msg_preset_invalid_folder");
            return;
        }
        let folder = PathBuf::from(&folder_text);
        let batch_mode = mode.batch_mode();
        let listed = match batch_mode {
            Some(batch) => convert_core::source_files(&folder, batch),
            None => convert_core::lr_source_files(&folder),
        };
        let names = match listed {
            Ok(names) => names,
            Err(e) => {
                self.dialog = Some(Dialog::Info { title_key: "dlg_error", text: e.to_string() });
                return;
            }
        };
        if names.is_empty() {
            self.warn("msg_c1x_no_cos");
            return;
        }
        let backup_dir = folder.join(convert_core::backup_folder_name(Local::now().naive_local()));

        let Some(batch) = batch_mode else {
            let bill = self.billing(mode.cost_key());
            let job = preset_tool::LrJob { folder, names, backup_dir, bill, lang };
            let st = &mut self.tools.preset;
            st.busy = true;
            st.unsaved.clear();
            st.log.clear();
            self.tasks.run_tool(ToolId::Preset, move |svc, out| preset_tool::run_lr(svc, out, job));
            return;
        };
        let offset_text = self.tools.preset.offsets.clone();
        let Some(offsets) = self.parse_offsets(&offset_text) else {
            return;
        };
        // Góc xoay chỉ có ở luồng ghi vào bản sao của XMP mẫu (tab C1 → XMP Mix).
        let checks = convert_core::C1Checks { rotation: false, ..self.tools.preset.checks };
        let job = c1xmp_tool::Job {
            mode: batch,
            folder,
            names,
            checks,
            offsets,
            template: None,
            out_dir: backup_dir.clone(),
            backup_dir,
            bill: self.billing(mode.cost_key()),
            lang,
        };
        let st = &mut self.tools.preset;
        st.busy = true;
        st.log.clear();
        self.tasks.run_tool(ToolId::Preset, move |svc, out| c1xmp_tool::run(svc, out, job));
    }

    /// Nút LƯU LẠI KẾT QUẢ (LR → C1): ghi lại các file `.costyle` đã được trừ phí nhưng lần trước chưa ghi được ra đĩa,
    /// không gọi server thêm lần nào. Chạy ở luồng giao diện.
    pub(crate) fn click_preset_save_again(&mut self) {
        if self.tools.preset.busy {
            return;
        }
        let lang = self.lang();
        let pending = std::mem::take(&mut self.tools.preset.unsaved);
        let Some(first_folder) = pending.first().map(|item| item.folder.clone()) else {
            return;
        };
        let mut saved = 0usize;
        let mut first_error: Option<String> = None;
        let mut still_unsaved = Vec::new();
        for item in pending {
            let result = convert_core::write_costyle(&item.folder, &item.backup_dir, &item.name, &item.content);
            let log = &mut self.tools.preset.log;
            match result {
                Ok(_) => {
                    saved += 1;
                    log.write(LogKind::Success, &format!("✅ {}", item.name), false);
                }
                Err(e) => {
                    let line = fill(tr(lang, "msg_c1x_write_fail"), &[("name", &item.name), ("e", &e.to_string())]);
                    log.write(LogKind::Error, &line, false);
                    first_error.get_or_insert(format!("{}: {e}", item.name));
                    still_unsaved.push(item);
                }
            }
        }
        self.tools.preset.unsaved = still_unsaved;
        self.dialog = Some(match first_error {
            Some(text) => Dialog::Info { title_key: "dlg_error", text },
            None => {
                let done = fill(tr(lang, "msg_preset_saved_again"), &[("n", &saved.to_string())]);
                Dialog::Info { title_key: "dlg_success", text: format!("{done}\n{}", first_folder.to_string_lossy()) }
            }
        });
    }

    // ----- C1 → XMP Mix ---------------------------------------------------------------------------------------

    /// Nút BẮT ĐẦU XỬ LÝ (`start_c1_to_xmp_conversion`): luồng duy nhất của tab, C1 → LR (ghi vào bản sao của XMP mẫu).
    pub(crate) fn click_c1x_start(&mut self) {
        if self.tools.c1x.busy || !self.guard_tool_run() {
            return;
        }
        let lang = self.lang();
        let mode = convert_core::C1Mode::C1ToLr;
        let checks = self.tools.c1x.checks;
        let folder_text = self.tools.c1x.folder.trim().to_string();
        let template_text = self.tools.c1x.template.trim().to_string();
        if !path_is(&folder_text, PathKind::Dir) || !path_is(&template_text, PathKind::File) {
            self.warn("msg_c1x_invalid_paths");
            return;
        }
        let folder = PathBuf::from(&folder_text);
        let names = match convert_core::source_files(&folder, mode) {
            Ok(names) => names,
            Err(e) => {
                self.dialog = Some(Dialog::Info { title_key: "dlg_error", text: e.to_string() });
                return;
            }
        };
        if names.is_empty() {
            self.warn("msg_c1x_no_cos");
            return;
        }
        let offset_text = self.tools.c1x.offsets.clone();
        let Some(offsets) = self.parse_offsets(&offset_text) else {
            return;
        };

        // `askdirectory` rồi mới đọc file mẫu; huỷ thì thôi (im lặng).
        let Some(out_dir) = (self.hooks.pick_folder)(tr(lang, "msg_c1x_choose_output"), "") else {
            return;
        };
        let template = match pytext::read_text_strict(Path::new(&template_text)) {
            Ok(template) => template,
            Err(e) => {
                self.dialog = Some(Dialog::Info { title_key: "dlg_error", text: e.to_string() });
                return;
            }
        };
        // File `.xmp` trùng tên có sẵn trong thư mục xuất được sao lưu vào thư mục con kèm thời gian; thư mục đó chỉ được
        // tạo khi thật sự có file bị ghi đè.
        let backup_dir = out_dir.join(convert_core::backup_folder_name(Local::now().naive_local()));
        let job = c1xmp_tool::Job {
            mode,
            folder,
            names,
            checks,
            offsets,
            template: Some(template),
            out_dir,
            backup_dir,
            bill: self.billing("c1_xmp"),
            lang,
        };
        let c1x = &mut self.tools.c1x;
        c1x.busy = true;
        c1x.sending = None;
        c1x.log.clear();
        self.tasks.run_tool(ToolId::C1Xmp, move |svc, out| c1xmp_tool::run(svc, out, job));
    }

    // ----- NLE Convert ----------------------------------------------------------------------------------------

    /// Nút 📁 (`browse_path`): nguồn CapCut chọn thư mục project rồi tự điền FPS và DF/NDF từ file của project; nguồn
    /// khác chọn một file. Huỷ thì giữ nguyên.
    pub(crate) fn browse_nle(&mut self) {
        let lang = self.lang();
        if self.tools.nle.source == NleApp::CapCut {
            let Some(picked) = (self.hooks.pick_folder)(tr(lang, "title_pick_capcut"), "") else {
                return;
            };
            self.tools.nle.path = pathutil::normpath(&picked).to_string_lossy().into_owned();
            // Không đọc được hai file của project thì để nguyên hai ô (Python bỏ qua lỗi im lặng).
            if let Some(autofill) = capcut::autofill(&picked.to_string_lossy()) {
                self.tools.nle.apply_autofill(autofill);
            }
        } else {
            let all_files: FileType<'_> = (tr(lang, "lbl_all_files"), &["*"]);
            let xml: FileType<'_> = (tr(lang, "lbl_xml_files"), &["xml"]);
            let types = if self.tools.nle.source == NleApp::Fcp7 { vec![xml, all_files] } else { vec![all_files] };
            let Some(picked) = (self.hooks.pick_file)(None, None, &types) else {
                return;
            };
            self.tools.nle.path = pathutil::normpath(&picked).to_string_lossy().into_owned();
        }
    }

    /// Nút CHUYỂN ĐỔI (`run_conversion`): gửi lên server (server trừ phí), rồi hỏi nơi lưu kết quả.
    pub(crate) fn click_nle_convert(&mut self) {
        if self.tools.nle.busy || !self.guard_tool_run() {
            return;
        }
        let lang = self.lang();
        let st = &self.tools.nle;
        // Cùng một phần mềm ở hai bên: bỏ qua im lặng như Python.
        if st.source == st.dest {
            return;
        }
        // Kiểm tra theo thứ tự của Python: đường dẫn trống, chiều chưa hỗ trợ, rồi file/thư mục có thật không.
        let path = st.path.trim().to_string();
        if path.is_empty() {
            self.nle_error("dlg_error", tr(lang, "msg_nle_err_path").to_string());
            return;
        }
        let Some(mode) = st.mode() else {
            let text = fill(tr(lang, "msg_nle_unsupported"), &[("mode", &nle_core::mode_code(st.source, st.dest))]);
            self.nle_error("dlg_error", text);
            return;
        };
        let (found, missing_key) = match mode {
            NleMode::Fcp7ToCapCut => (Path::new(&path).is_file(), "msg_nle_err_xml"),
            NleMode::CapCutToFcp7 => (Path::new(&path).is_dir(), "msg_nle_err_cc"),
        };
        if !found {
            self.nle_error("dlg_error", tr(lang, missing_key).to_string());
            return;
        }
        let job = nle_tool::Job {
            mode,
            path,
            fps: st.fps.clone(),
            df_ndf: st.df_ndf.to_string(),
            relink: st.relink,
            memory: Arc::clone(&st.memory),
            bill: self.billing("nle"),
            lang,
        };
        let nle = &mut self.tools.nle;
        nle.busy = true;
        nle.unsaved = None;
        nle.log.clear();
        self.tasks.run_tool(ToolId::Nle, move |svc, out| nle_tool::run(svc, out, job));
    }

    /// Hộp "Lưu" (CapCut → FCP7) hoặc hộp chọn thư mục xuất (FCP7 → CapCut) rồi ghi kết quả. Chạy ở luồng giao diện, cả khi
    /// mới chuyển đổi xong lẫn khi người dùng bấm "LƯU LẠI KẾT QUẢ".
    pub(crate) fn save_nle_result(&mut self) {
        let Some(unsaved) = self.tools.nle.unsaved.clone() else {
            self.tools.nle.busy = false;
            return;
        };
        let lang = self.lang();
        match unsaved {
            NleUnsaved::Xml { parent_dir, name, text } => {
                // `asksaveasfilename(initialdir=<thư mục chứa project>, initialfile=<tên không trùng>)`.
                let suggested = nle_save::suggest_xml_name(&parent_dir, &name);
                let types = [("Final Cut Pro XML", &["xml"][..])];
                let picked = (self.hooks.pick_save)(&parent_dir, &suggested, &types);
                self.tools.nle.busy = false;
                // Huỷ hộp "Lưu": kết quả đã trả phí nên được giữ lại (xem `Unsaved`); giao diện hiện nút lưu lại.
                let Some(picked) = picked else {
                    return;
                };
                let path = convert_core::with_default_extension(picked, "xml");
                match nle_save::write_xml(&path, &text) {
                    Ok(()) => {
                        self.tools.nle.unsaved = None;
                        let done = tr(lang, "msg_nle_suc_xml");
                        self.nle_done(format!("{done}\n{}", path.display()), done.to_string());
                    }
                    Err(e) => self.nle_error("dlg_error", e),
                }
            }
            NleUnsaved::CapCut { timeline, files } => {
                let picked = (self.hooks.pick_folder)(tr(lang, "title_nle_output_dir"), "");
                self.tools.nle.busy = false;
                let Some(root) = picked else {
                    return;
                };
                match nle_save::write_capcut_project(&root, &timeline, &files) {
                    Ok(dir) => {
                        self.tools.nle.unsaved = None;
                        let text = format!("{}{}", tr(lang, "msg_nle_suc_cc"), dir.display());
                        self.nle_done(text.clone(), text);
                    }
                    Err(e) => {
                        let text = fill(tr(lang, "msg_nle_save_error"), &[("e", &e)]);
                        self.nle_error("dlg_file_error", text);
                    }
                }
            }
        }
    }

    /// Báo kết quả tốt của tab NLE: một dòng log và hộp thoại "Thành công".
    fn nle_done(&mut self, log_text: String, dialog_text: String) {
        self.tools.nle.log.write(LogKind::Success, &log_text, false);
        self.dialog = Some(Dialog::Info { title_key: "dlg_success", text: dialog_text });
    }

    /// Báo lỗi của tab NLE: một dòng trong log và hộp thoại lỗi (`messagebox.showerror`).
    fn nle_error(&mut self, title_key: &'static str, text: String) {
        self.tools.nle.log.write(LogKind::Error, &format!("❌ {text}"), false);
        self.dialog = Some(Dialog::Info { title_key, text });
    }

    fn on_nle_event(&mut self, event: nle_tool::Event) {
        match event {
            nle_tool::Event::NeedRelink { file_name, original, reply } => {
                // `askopenfilename(title="Không tìm thấy: <tên>\nĐường dẫn gốc: <đường dẫn>", initialfile=<tên>)`: tiêu đề
                // hộp thoại hệ thống chỉ có một dòng nên xuống dòng đổi thành dấu cách.
                let lang = self.lang();
                let title =
                    format!("{}{file_name}{}{original}", tr(lang, "msg_nle_not_found"), tr(lang, "msg_nle_orig_path"))
                        .replace('\n', " ");
                let picked = (self.hooks.pick_file)(Some(&title), Some(&file_name), &[]);
                // Luồng nền đang chờ câu trả lời; nó đã thoát thì không ai nhận.
                let _ = reply.send(picked);
            }
            nle_tool::Event::Converted(unsaved) => {
                self.tools.nle.unsaved = Some(unsaved);
                self.save_nle_result();
            }
            nle_tool::Event::Failed { title_key, text } => {
                self.tools.nle.busy = false;
                self.nle_error(title_key, text);
            }
        }
    }

    // ----- Nhận kết quả ---------------------------------------------------------------------------------------

    pub(super) fn on_tool_event(&mut self, event: ToolEvent) {
        match event {
            ToolEvent::Log { tool, kind, text, clear } => self.tools.log_mut(tool).write(kind, &text, clear),
            ToolEvent::Idle(tool) => self.tools.set_busy(tool, false),
            ToolEvent::Deducted { token, deduction } => {
                // Chỉ áp số dư nếu vẫn là phiên đã gửi yêu cầu (người dùng có thể đã đăng xuất/đăng nhập tài khoản khác).
                if self.session.is_logged_in() && self.session.token() == token {
                    self.session.apply_deduction(&deduction);
                }
            }
            ToolEvent::PayFailed(error) => self.show_pay_error(error),
            ToolEvent::Space(event) => self.on_space_event(event),
            ToolEvent::Clean(clean_tool::Event::Scanned(scan)) => {
                clean_tool::write_scan_log(&mut self.tools.clean.log, self.session.lang(), &scan);
                self.tools.clean.scan = scan;
            }
            ToolEvent::Filter(event) => self.on_filter_event(event),
            ToolEvent::Preset(event) => self.on_preset_event(event),
            ToolEvent::C1Xmp(event) => self.on_c1x_event(event),
            ToolEvent::Nle(event) => self.on_nle_event(event),
        }
    }

    /// `process_deduction_api` thất bại: hộp thoại lỗi như bản Python.
    fn show_pay_error(&mut self, error: PayError) {
        let lang = self.lang();
        self.dialog = Some(match error {
            PayError::Rejected(message) => Dialog::Info {
                title_key: "title_payment_failed",
                text: message.unwrap_or_else(|| tr(lang, "msg_unknown_error").to_string()),
            },
            PayError::Connection(e) => {
                Dialog::Info { title_key: "title_conn_error", text: format!("{}{e}", tr(lang, "msg_cannot_deduct")) }
            }
        });
    }

    fn on_space_event(&mut self, event: space_tool::Event) {
        match event {
            space_tool::Event::Picked { items, total } => {
                let lang = self.lang();
                let log = &mut self.tools.space.log;
                log.clear();
                for item in &items {
                    log.write(
                        LogKind::Plain,
                        &format!(" • {} ({})", item.name, space_core::format_gb(item.size)),
                        false,
                    );
                }
                log.write(LogKind::Plain, "", false);
                log.write(
                    LogKind::Total,
                    &format!("{}: {}", tr(lang, "lbl_total_caps"), space_core::format_gb(total)),
                    false,
                );
                self.tools.space.selected = items;
            }
            space_tool::Event::RevealFailed(e) => {
                let text = fill(tr(self.lang(), "msg_explorer_failed"), &[("e", &e)]);
                self.toast(ToastKind::Error, text);
            }
        }
    }

    fn on_filter_event(&mut self, event: filter_tool::Event) {
        use filter_tool::Event;
        let lang = self.lang();
        match event {
            Event::ConfirmMove { project, candidates } => {
                let text = fill(tr(lang, "msg_confirm_move"), &[("n", &candidates.len().to_string())]);
                self.tools.filter.pending = Some(PendingMove { project, candidates });
                self.dialog =
                    Some(Dialog::Confirm { title_key: "title_confirm", text, action: ConfirmAction::FilterMove });
            }
            Event::Progress { done, total, name } => {
                if let Some(p) = self.tools.filter.progress.as_mut() {
                    p.done = done;
                    p.total = total;
                    p.text = fill(
                        tr(lang, "msg_moving"),
                        &[("name", &name), ("i", &done.to_string()), ("n", &total.to_string())],
                    );
                }
            }
            Event::Moved(summary) => {
                let linger = self.clock() + PROGRESS_LINGER_SECS;
                if let Some(p) = self.tools.filter.progress.as_mut() {
                    p.done = p.total;
                    p.text = tr(lang, "msg_done_short").to_string();
                    p.hide_at = Some(linger);
                }
                let text = fill(
                    tr(lang, "msg_move_summary"),
                    &[("raw", &summary.moved_raw.to_string()), ("side", &summary.moved_side.to_string())],
                );
                self.tools.filter.log.write(LogKind::Success, &text, true);
            }
            // Clipboard thuộc luồng giao diện: egui chuyển lệnh này cho hệ điều hành ở cuối khung hình.
            Event::CopyList(text) => self.ctx.copy_text(text),
            Event::TransferProgress { done, total, text } => {
                if let Some(p) = self.tools.filter.progress.as_mut() {
                    p.done = done;
                    p.total = total;
                    p.text = text;
                }
            }
            Event::TransferFinished { show_done } => {
                let linger = self.clock() + PROGRESS_LINGER_SECS;
                match self.tools.filter.progress.as_mut() {
                    Some(p) if show_done => {
                        p.done = p.total;
                        p.text = tr(lang, "msg_done_short").to_string();
                        p.hide_at = Some(linger);
                    }
                    _ => self.tools.filter.progress = None,
                }
            }
        }
    }

    fn on_preset_event(&mut self, event: preset_tool::Event) {
        match event {
            preset_tool::Event::LrFinished { summary, error } => {
                let lang = self.lang();
                let st = &mut self.tools.preset;
                st.busy = false;
                // Kết quả đã trả phí nhưng chưa ghi được: giữ lại để nút "LƯU LẠI KẾT QUẢ" ghi lại mà không gọi server.
                st.unsaved = summary.unsaved.clone();
                self.dialog = Some(match error {
                    Some(text) => Dialog::Info { title_key: "dlg_error", text },
                    None => {
                        Dialog::Info { title_key: "dlg_success", text: preset_tool::lr_summary_text(lang, &summary) }
                    }
                });
            }
            // Hai chế độ sửa tại chỗ dùng chung bộ máy lô của tab C1 → XMP Mix (không có bước gửi lên server để tính WB).
            preset_tool::Event::Batch(c1xmp_tool::Event::Sending { .. }) => {}
            preset_tool::Event::Batch(c1xmp_tool::Event::Finished(result)) => {
                self.tools.preset.busy = false;
                self.dialog = Some(self.batch_dialog(result));
            }
        }
    }

    fn on_c1x_event(&mut self, event: c1xmp_tool::Event) {
        match event {
            c1xmp_tool::Event::Sending { n } => self.tools.c1x.sending = Some(n),
            c1xmp_tool::Event::Finished(result) => {
                self.tools.c1x.busy = false;
                self.tools.c1x.sending = None;
                self.dialog = Some(self.batch_dialog(result));
            }
        }
    }

    /// Hộp thoại khi một lô `.cos`/`.xmp` xong: tổng kết hoặc lỗi chung của lô.
    fn batch_dialog(&self, result: Result<c1xmp_tool::Summary, String>) -> Dialog {
        match result {
            Ok(summary) => {
                Dialog::Info { title_key: "dlg_success", text: c1xmp_tool::summary_text(self.lang(), &summary) }
            }
            Err(text) => Dialog::Info { title_key: "dlg_error", text },
        }
    }

    /// Mỗi nhịp: ẩn thanh tiến trình đã hết thời gian chờ. Trả thời gian còn lại tới lúc đó (để lên lịch vẽ lại).
    pub(super) fn tick_tools(&mut self) -> Option<std::time::Duration> {
        let now = self.clock();
        let progress = self.tools.filter.progress.as_ref()?;
        let hide_at = progress.hide_at?;
        if now >= hide_at {
            self.tools.filter.progress = None;
            None
        } else {
            Some(std::time::Duration::from_secs_f64(hide_at - now))
        }
    }
}
