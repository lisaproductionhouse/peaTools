//! Trang Tạo list: ghi tên các file của thư mục dự án ra `<tên thư mục>.txt` theo các đuôi file đã chọn.
//!
//! Đây là nửa "TẠO LIST" của tab Lọc File ở bản Python, giờ là một tab riêng nằm ngay trên tab Lọc file. Thư mục dự án
//! vẫn dùng chung với tab Lọc file (`filter::project_dir_card`); bộ đuôi file (`FilterState::list_exts`, vẽ bằng
//! `filter::ext_row`) và log thì riêng của trang này.

use eframe::egui::Ui;
use peamark_core::i18n::tr;

use super::{
    filter::{ext_row, project_dir_card},
    tool_common::{busy_indicator, caption, log_fill_height, log_view},
    widgets::{Tone, button, card},
};
use crate::app::{BrowseTarget, PeaMarkApp};

impl PeaMarkApp {
    pub(crate) fn ui_build_list_page(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        let lang = self.lang();
        let st = &mut self.tools.filter;
        let busy = st.busy;
        let mut build = false;

        let browse = project_dir_card(ui, &pal, lang, "list_dir", st);

        ui.add_space(12.0);
        card(ui, &pal, |ui| {
            caption(ui, &pal, tr(lang, "f1_title"));
            ui.add_space(8.0);
            ext_row(ui, &pal, lang, "list_custom_ext", &mut st.list_exts, !busy);
            ui.add_space(10.0);
            build = button(ui, &pal, Tone::Primary, tr(lang, "btn_list"), !busy, 170.0).clicked();
        });
        if busy {
            ui.add_space(8.0);
            ui.horizontal(|ui| busy_indicator(ui, &pal, tr(lang, "lbl_working")));
        }

        ui.add_space(12.0);
        log_view(ui, &pal, "list_log", &st.list_log, log_fill_height(ui), false);

        if browse {
            self.browse_dir(BrowseTarget::Filter);
        }
        if build {
            self.click_build_list();
        }
    }
}
