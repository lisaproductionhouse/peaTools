//! Trang Tạo list: liệt kê các file của thư mục dự án theo các đuôi file đã chọn, rồi xuất ra file `.txt` (nút XUẤT .TXT)
//! hoặc chép thẳng vào clipboard (nút SAO CHÉP), cùng một cách xuất. Có hai chế độ: danh sách tên file (các tên nối bằng
//! một dấu phân cách tự điền hoặc xuống dòng) và cây thư mục (cả thư mục con).
//!
//! Đây là nửa "TẠO LIST" của tab Lọc File ở bản Python, giờ là một tab riêng nằm ngay trên tab Lọc file. Thư mục dự án
//! (`FilterState::list_dir`, vẽ bằng `project_dir_card`), bộ đuôi file (`FilterState::list_exts`, vẽ bằng `ext_row`),
//! cách xuất (`FilterState::list_mode`, `list_join` và `list_separator`, vẽ bằng `output_rows`) và log đều riêng của
//! trang này.

use eframe::egui::{Checkbox, Grid, Label, Sense, Ui};
use peamark_core::{
    i18n::{Lang, tooltip, tr},
    tools::filter::BUILD_EXTS,
};

use super::{
    tool_common::{busy_indicator, caption, log_fill_height, log_view, path_row, small_edit, with_tip},
    widgets::{Tone, button, card, dim},
};
use crate::{
    app::{BrowseTarget, PeaMarkApp},
    theme::Palette,
    tools::filter::{ExtPick, FilterState, ListJoin, ListMode, ListTarget},
};

/// Thẻ "Thư mục dự án" (ô nhập và nút chọn thư mục), ghi thẳng vào thư mục `dir` (`FilterState::list_dir`). `salt` là
/// muối Id của ô nhập. Ô nhập bị khoá khi `enabled` là `false` (đang có việc chạy). Trả về `true` khi bấm nút chọn thư
/// mục.
fn project_dir_card(
    ui: &mut Ui,
    pal: &Palette,
    lang: Lang,
    salt: &'static str,
    dir: &mut String,
    enabled: bool,
) -> bool {
    let mut browse = false;
    card(ui, pal, |ui| {
        caption(ui, pal, tr(lang, "lbl_project_dir"));
        ui.add_space(4.0);
        browse = path_row(ui, pal, salt, dir, enabled, tr(lang, "btn_browse"), |_| {});
    });
    browse
}

/// Hàng chọn đuôi file: các ô tick (`BUILD_EXTS`) rồi ô nhập đuôi tay "KHÁC:". Ghi thẳng vào bộ `pick`. `salt` là muối
/// Id của ô nhập.
fn ext_row(ui: &mut Ui, pal: &Palette, lang: Lang, salt: &'static str, pick: &mut ExtPick, enabled: bool) {
    ui.horizontal_wrapped(|ui| {
        ui.add_enabled_ui(enabled, |ui| {
            for (tick, ext) in pick.ticks.iter_mut().zip(BUILD_EXTS) {
                ui.add(Checkbox::new(tick, ext));
            }
        });
        ui.add(Label::new(dim(tr(lang, "lbl_custom"), pal)));
        small_edit(ui, salt, &mut pick.custom, 90.0, ".RAF", enabled);
    });
}

/// Chiều rộng của hai nút XUẤT .TXT và SAO CHÉP.
const BUTTON_WIDTH: f32 = 170.0;

/// Chiều cao một dòng chọn cách xuất: thấp hơn mặc định của giao diện để cả trang vẫn gọn trong cửa sổ nhỏ nhất (900×620)
/// và dòng đầu của ô log, nơi hai nút báo kết quả, còn nằm trong tầm nhìn.
const FORMAT_ROW_HEIGHT: f32 = 22.0;

/// Chiều rộng ô nhập dấu phân cách (dấu phân cách thường chỉ một vài ký tự).
const SEPARATOR_WIDTH: f32 = 84.0;

/// Hai hàng chọn cách xuất, canh thẳng cột:
///
/// - "Kiểu xuất": danh sách file hay cây thư mục (`FilterState::list_mode`);
/// - "Định dạng danh sách": dấu phân cách tự điền (ô nhập đi liền, `FilterState::list_separator`) hay xuống dòng
///   (`FilterState::list_join`). Hàng này chỉ có nghĩa với danh sách file nên bị làm mờ ở chế độ cây thư mục, và ô nhập mờ
///   khi chọn "Xuống dòng"; chữ đã nhập vẫn giữ nguyên để quay lại không phải gõ lại.
///
/// Cả hai hàng bị khoá khi `enabled` là `false` (đang có việc chạy).
fn output_rows(ui: &mut Ui, pal: &Palette, lang: Lang, st: &mut FilterState, enabled: bool) {
    ui.scope(|ui| {
        ui.spacing_mut().interact_size.y = FORMAT_ROW_HEIGHT;
        Grid::new("list_output_rows").num_columns(2).spacing([20.0, 4.0]).show(ui, |ui| {
            ui.add(Label::new(dim(tr(lang, "lbl_list_mode"), pal)));
            ui.add_enabled_ui(enabled, |ui| {
                ui.horizontal(|ui| {
                    let files = ui.radio_value(&mut st.list_mode, ListMode::Files, tr(lang, "opt_list_mode_files"));
                    with_tip(files, tooltip(lang, "tt_list_mode_files"));
                    let tree = ui.radio_value(&mut st.list_mode, ListMode::Tree, tr(lang, "opt_list_mode_tree"));
                    with_tip(tree, tooltip(lang, "tt_list_mode_tree"));
                });
            });
            ui.end_row();

            // Nhãn luôn sáng (không bị làm mờ cùng hàng) để rê chuột vào vẫn đọc được vì sao hàng này mờ.
            let label = ui.add(Label::new(dim(tr(lang, "lbl_list_format"), pal)).sense(Sense::hover()));
            with_tip(label, tooltip(lang, "tt_list_format"));
            ui.add_enabled_ui(enabled && st.list_mode == ListMode::Files, |ui| {
                ui.horizontal(|ui| {
                    let separator =
                        ui.radio_value(&mut st.list_join, ListJoin::Separator, tr(lang, "opt_list_separator"));
                    with_tip(separator, tooltip(lang, "tt_list_separator"));
                    let hint = tr(lang, "ph_list_separator");
                    let edit = small_edit(
                        ui,
                        "list_separator",
                        &mut st.list_separator,
                        SEPARATOR_WIDTH,
                        hint,
                        st.list_join == ListJoin::Separator,
                    );
                    with_tip(edit, tooltip(lang, "tt_list_separator"));
                    let newline = ui.radio_value(&mut st.list_join, ListJoin::Newline, tr(lang, "opt_list_newline"));
                    with_tip(newline, tooltip(lang, "tt_list_newline"));
                });
            });
            ui.end_row();
        });
    });
}

impl PeaMarkApp {
    pub(crate) fn ui_build_list_page(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        let lang = self.lang();
        let st = &mut self.tools.filter;
        let busy = st.busy;
        let mut action: Option<ListTarget> = None;

        let browse = project_dir_card(ui, &pal, lang, "list_dir", &mut st.list_dir, !busy);

        ui.add_space(12.0);
        card(ui, &pal, |ui| {
            caption(ui, &pal, tr(lang, "f1_title"));
            ui.add_space(8.0);
            ext_row(ui, &pal, lang, "list_custom_ext", &mut st.list_exts, !busy);

            ui.add_space(10.0);
            output_rows(ui, &pal, lang, st, !busy);

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                let export = button(ui, &pal, Tone::Primary, tr(lang, "btn_list"), !busy, BUTTON_WIDTH);
                if with_tip(export, tooltip(lang, "tt_btn_list")).clicked() {
                    action = Some(ListTarget::File);
                }
                let copy = button(ui, &pal, Tone::Secondary, tr(lang, "btn_copy_list"), !busy, BUTTON_WIDTH);
                if with_tip(copy, tooltip(lang, "tt_btn_copy_list")).clicked() {
                    action = Some(ListTarget::Clipboard);
                }
            });
        });
        if busy {
            ui.add_space(8.0);
            ui.horizontal(|ui| busy_indicator(ui, &pal, tr(lang, "lbl_working")));
        }

        ui.add_space(12.0);
        log_view(ui, &pal, "list_log", &st.list_log, log_fill_height(ui), false);

        if browse {
            self.browse_dir(BrowseTarget::BuildList);
        }
        match action {
            Some(ListTarget::File) => self.click_build_list(),
            Some(ListTarget::Clipboard) => self.click_copy_list(),
            None => {}
        }
    }
}
