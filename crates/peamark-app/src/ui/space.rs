//! Trang Dung lượng: chọn các file/thư mục vừa với một hạn mức dung lượng (USB, Drive...).

use eframe::egui::{Checkbox, Label, Ui};
use peamark_core::i18n::{tooltip, tr};

use super::{
    tool_common::{busy_indicator, caption, log_height, log_view, path_row, small_edit, with_tip},
    widgets::{Tone, button, card, dim, icon_button, segmented},
};
use crate::app::{BrowseTarget, PeaMarkApp};

/// Phần chiều cao cửa sổ do các thành phần ngoài ô log chiếm (tiêu đề, thẻ nhập liệu, hàng nút, lề).
const RESERVED_HEIGHT: f32 = 560.0;

impl PeaMarkApp {
    pub(crate) fn ui_space_page(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        let lang = self.lang();
        let st = &mut self.tools.space;
        let busy = st.busy;
        let (mut browse, mut add, mut remove) = (None, false, None);

        card(ui, &pal, |ui| {
            caption(ui, &pal, tr(lang, "lbl_source_dirs"));
            ui.add_space(4.0);
            for i in 0..st.dirs.len() {
                let clicked =
                    path_row(ui, &pal, ("space_dir", i), &mut st.dirs[i], !busy, tr(lang, "btn_browse"), |ui| {
                        // Dòng đầu có nút "+", các dòng sau có nút "×" (như bản Python).
                        if i == 0 {
                            if icon_button(ui, &pal, "+").on_hover_text(tr(lang, "btn_add_dir")).clicked() {
                                add = true;
                            }
                        } else if icon_button(ui, &pal, "×").on_hover_text(tr(lang, "btn_remove_dir")).clicked() {
                            remove = Some(i);
                        }
                    });
                if clicked {
                    browse = Some(i);
                }
            }

            ui.add_space(14.0);
            ui.horizontal_wrapped(|ui| {
                ui.add(Label::new(dim(tr(lang, "lbl_scan_options"), &pal)));
                ui.add_enabled_ui(!busy, |ui| {
                    ui.add(Checkbox::new(&mut st.include_dirs, tr(lang, "chk_dir")));
                    ui.add(Checkbox::new(&mut st.include_video, tr(lang, "chk_vid")));
                    ui.add(Checkbox::new(&mut st.include_raw, tr(lang, "chk_raw")));
                    ui.add(Checkbox::new(&mut st.include_image, tr(lang, "chk_img")));
                });
            });

            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                // Lần lượt (true, mặc định) đứng trước, rồi tới Tổ hợp (false).
                let modes =
                    [(true, tr(lang, "btn_toggle_seq").to_string()), (false, tr(lang, "btn_toggle_knap").to_string())];
                let picked = ui
                    .scope(|ui| {
                        ui.add_enabled_ui(!busy, |ui| segmented(ui, &pal, "space_mode", &modes, st.sequential, 190.0))
                            .inner
                    })
                    .inner;
                if let Some(sequential) = picked {
                    st.sequential = sequential;
                }
                with_tip(
                    small_edit(ui, "space_start", &mut st.start_file, 120.0, tr(lang, "ph_start_file"), !busy),
                    tooltip(lang, "tt_entry_start_file"),
                );
                ui.add(Label::new(dim(tr(lang, "lbl_minus"), &pal)));
                small_edit(ui, "space_minus", &mut st.minus, 56.0, "", !busy);
                ui.add(Label::new(dim(tr(lang, "lbl_limit"), &pal)));
                small_edit(ui, "space_limit", &mut st.limit, 72.0, "", !busy);
                ui.add(Label::new(dim("GB", &pal)));
            });
            // Mô tả cách tính đang chọn.
            ui.add_space(6.0);
            ui.add(Label::new(dim(tooltip(lang, "tt_btn_toggle"), &pal)).wrap());
        });

        ui.add_space(12.0);
        let has_selection = !st.selected.is_empty();
        let (mut scan, mut reveal) = (false, false);
        ui.horizontal(|ui| {
            let width = ((ui.available_width() - ui.spacing().item_spacing.x) / 2.0).max(120.0);
            let response = button(ui, &pal, Tone::Primary, tr(lang, "btn_scan_opt"), !busy, width);
            scan = with_tip(response, tooltip(lang, "tt_btn_scan_opt")).clicked();
            let response = button(ui, &pal, Tone::Secondary, tr(lang, "btn_open_exp"), !busy && has_selection, width);
            reveal = with_tip(response, tooltip(lang, "tt_btn_open_exp")).clicked();
        });
        if busy {
            ui.add_space(8.0);
            ui.horizontal(|ui| busy_indicator(ui, &pal, tr(lang, "lbl_working")));
        }

        ui.add_space(12.0);
        log_view(ui, &pal, "space_log", &st.log, log_height(ui, RESERVED_HEIGHT), true);

        if let Some(i) = browse {
            self.browse_dir(BrowseTarget::Space(i));
        }
        if add {
            self.space_add_dir();
        }
        if let Some(i) = remove {
            self.space_remove_dir(i);
        }
        if scan {
            self.click_space_scan();
        }
        if reveal {
            self.click_space_reveal();
        }
    }
}
