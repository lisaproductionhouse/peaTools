//! Trang Lọc file: lọc RAW theo ảnh khách đã chọn (ba nút của `_execute_smart_sync`).
//!
//! Trang này và trang Tạo list (`build_list.rs`) là hai nửa của một tab ở bản Python. Hai trang dùng chung thư mục dự án
//! (`FilterState::dir`, vẽ bằng `project_dir_card`) nhưng mỗi trang có bộ đuôi file riêng (`ExtPick`, vẽ bằng `ext_row`):
//! hai chế độ "theo thư mục" và "tự động quét" chỉ đọc bộ của trang này (`FilterState::filter_exts`).

use eframe::egui::{Checkbox, Label, Ui};
use peamark_core::{
    i18n::{Lang, tooltip, tr},
    tools::filter::BUILD_EXTS,
};

use super::{
    tool_common::{busy_indicator, caption, log_fill_height, log_view, path_row, progress_block, small_edit, with_tip},
    widgets::{Tone, button, card, dim},
};
use crate::{
    app::{BrowseTarget, PeaMarkApp},
    theme::Palette,
    tools::filter::{ExtPick, FilterState, SyncMode},
};

/// Thẻ "Thư mục dự án" (ô nhập và nút chọn thư mục), ghi thẳng vào `FilterState::dir`. `salt` phải khác nhau giữa hai
/// trang để Id của ô nhập không trùng. Trả về `true` khi bấm nút chọn thư mục.
pub(super) fn project_dir_card(
    ui: &mut Ui,
    pal: &Palette,
    lang: Lang,
    salt: &'static str,
    st: &mut FilterState,
) -> bool {
    let enabled = !st.busy;
    let mut browse = false;
    card(ui, pal, |ui| {
        caption(ui, pal, tr(lang, "lbl_project_dir"));
        ui.add_space(4.0);
        browse = path_row(ui, pal, salt, &mut st.dir, enabled, tr(lang, "btn_browse"), |_| {});
    });
    browse
}

/// Hàng chọn đuôi file: các ô tick (`BUILD_EXTS`) rồi ô nhập đuôi tay "KHÁC:". Ghi thẳng vào bộ `pick` của trang gọi,
/// không đụng tới bộ của trang kia. `salt` phải khác nhau giữa hai trang để Id của ô nhập không trùng.
pub(super) fn ext_row(ui: &mut Ui, pal: &Palette, lang: Lang, salt: &'static str, pick: &mut ExtPick, enabled: bool) {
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

impl PeaMarkApp {
    pub(crate) fn ui_filter_page(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        let lang = self.lang();
        let st = &mut self.tools.filter;
        let busy = st.busy;
        let mut sync: Option<SyncMode> = None;

        let browse = project_dir_card(ui, &pal, lang, "filter_dir", st);

        ui.add_space(12.0);
        card(ui, &pal, |ui| {
            caption(ui, &pal, tr(lang, "f2_title"));
            ui.add_space(10.0);
            // Hai chế độ "theo thư mục" và "tự động quét" cần biết đuôi file của ảnh khách chọn (chế độ TXT thì không).
            ui.add(Label::new(dim(tr(lang, "lbl_filter_exts"), &pal)).wrap());
            ui.add_space(4.0);
            ext_row(ui, &pal, lang, "filter_custom_ext", &mut st.filter_exts, !busy);
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                let width = ((ui.available_width() - ui.spacing().item_spacing.x * 2.0) / 3.0).max(110.0);
                for (mode, label, tip) in [
                    (SyncMode::Folder, "btn_sync_folder", "tt_btn_sync_folder"),
                    (SyncMode::Txt, "btn_sync_txt", "tt_btn_sync_txt"),
                    (SyncMode::Image, "btn_sync_img", "tt_btn_sync_img"),
                ] {
                    let response = button(ui, &pal, Tone::Secondary, tr(lang, label), !busy, width);
                    if with_tip(response, tooltip(lang, tip)).clicked() {
                        sync = Some(mode);
                    }
                }
            });
            if let Some(progress) = &st.progress {
                ui.add_space(12.0);
                progress_block(ui, &pal, &progress.text, progress.fraction());
            }
        });
        if busy && st.progress.is_none() {
            ui.add_space(8.0);
            ui.horizontal(|ui| busy_indicator(ui, &pal, tr(lang, "lbl_working")));
        }

        ui.add_space(12.0);
        log_view(ui, &pal, "filter_log", &st.log, log_fill_height(ui), false);

        if browse {
            self.browse_dir(BrowseTarget::Filter);
        }
        if let Some(mode) = sync {
            self.click_sync(mode);
        }
    }
}
