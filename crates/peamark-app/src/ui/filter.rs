//! Trang Lọc file: tạo danh sách file (.txt) và lọc RAW theo ảnh khách đã chọn.

use eframe::egui::{Checkbox, Label, Ui};
use peamark_core::{
    i18n::{tooltip, tr},
    tools::filter::BUILD_EXTS,
};

use super::{
    tool_common::{busy_indicator, caption, log_height, log_view, path_row, progress_block, small_edit, with_tip},
    widgets::{Tone, button, card, dim},
};
use crate::{
    app::{BrowseTarget, PeaMarkApp},
    tools::filter::SyncMode,
};

/// Phần chiều cao cửa sổ do các thành phần ngoài ô log chiếm.
const RESERVED_HEIGHT: f32 = 640.0;

impl PeaMarkApp {
    pub(crate) fn ui_filter_page(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        let lang = self.lang();
        let st = &mut self.tools.filter;
        let busy = st.busy;
        let (mut browse, mut build) = (false, false);
        let mut sync: Option<SyncMode> = None;

        card(ui, &pal, |ui| {
            caption(ui, &pal, tr(lang, "lbl_project_dir"));
            ui.add_space(4.0);
            browse = path_row(ui, &pal, "filter_dir", &mut st.dir, !busy, tr(lang, "btn_browse"), |_| {});
        });

        ui.add_space(12.0);
        card(ui, &pal, |ui| {
            caption(ui, &pal, tr(lang, "f1_title"));
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.add_enabled_ui(!busy, |ui| {
                    for (tick, ext) in st.exts.iter_mut().zip(BUILD_EXTS) {
                        ui.add(Checkbox::new(tick, ext));
                    }
                });
                ui.add(Label::new(dim(tr(lang, "lbl_custom"), &pal)));
                small_edit(ui, "filter_custom_ext", &mut st.custom_ext, 90.0, ".RAF", !busy);
            });
            ui.add_space(10.0);
            build = button(ui, &pal, Tone::Primary, tr(lang, "btn_list"), !busy, 170.0).clicked();
        });

        ui.add_space(12.0);
        card(ui, &pal, |ui| {
            caption(ui, &pal, tr(lang, "f2_title"));
            ui.add_space(8.0);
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
        log_view(ui, &pal, "filter_log", &st.log, log_height(ui, RESERVED_HEIGHT), false);

        if browse {
            self.browse_dir(BrowseTarget::Filter);
        }
        if build {
            self.click_build_list();
        }
        if let Some(mode) = sync {
            self.click_sync(mode);
        }
    }
}
