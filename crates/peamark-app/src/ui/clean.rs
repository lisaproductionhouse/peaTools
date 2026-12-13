//! Trang Dọn dẹp: tìm sidecar mồ côi, ảnh NON-RAW đã có file gốc, ảnh trùng; dời vào To_Delete hoặc xoá hẳn.

use eframe::egui::{Checkbox, Label, Ui};
use peamark_core::{
    i18n::{tooltip, tr},
    tools::clean::CleanMode,
};

use super::{
    tool_common::{busy_indicator, caption, log_height, log_view, path_row, with_tip},
    widgets::{Tone, button, card, dim, segmented},
};
use crate::app::{BrowseTarget, PeaMarkApp};

/// Phần chiều cao cửa sổ do các thành phần ngoài ô log chiếm.
const RESERVED_HEIGHT: f32 = 520.0;

fn mode_tip_key(mode: CleanMode) -> &'static str {
    match mode {
        CleanMode::Sidecar => "tt_rad_sidecar",
        CleanMode::NonRaw => "tt_rad_nonraw",
        CleanMode::Duplicate => "tt_rad_dup",
    }
}

impl PeaMarkApp {
    pub(crate) fn ui_clean_page(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        let lang = self.lang();
        let st = &mut self.tools.clean;
        let busy = st.busy;
        let mut browse = false;

        card(ui, &pal, |ui| {
            caption(ui, &pal, tr(lang, "lbl_project_dir"));
            ui.add_space(4.0);
            browse = path_row(ui, &pal, "clean_dir", &mut st.dir, !busy, tr(lang, "btn_browse"), |_| {});

            ui.add_space(14.0);
            let modes = [
                (CleanMode::Sidecar, tr(lang, "rad_sidecar").to_string()),
                (CleanMode::NonRaw, tr(lang, "rad_nonraw").to_string()),
                (CleanMode::Duplicate, tr(lang, "rad_dup").to_string()),
            ];
            let picked = ui
                .scope(|ui| {
                    ui.add_enabled_ui(!busy, |ui| segmented(ui, &pal, "clean_mode", &modes, st.mode, 480.0)).inner
                })
                .inner;
            if let Some(mode) = picked {
                st.mode = mode;
            }
            // Mô tả chế độ đang chọn.
            ui.add_space(6.0);
            ui.add(Label::new(dim(tooltip(lang, mode_tip_key(st.mode)), &pal)).wrap());

            match st.mode {
                CleanMode::Sidecar => {}
                CleanMode::NonRaw => {
                    ui.add_space(10.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.add(Label::new(dim(tr(lang, "lbl_keep"), &pal)));
                        ui.add_enabled_ui(!busy, |ui| {
                            let keep = &mut st.keep;
                            for (flag, name) in [
                                (&mut keep.dng, "DNG"),
                                (&mut keep.jpg, "JPG"),
                                (&mut keep.png, "PNG"),
                                (&mut keep.psd, "PSD"),
                                (&mut keep.tiff, "TIFF"),
                                (&mut keep.webp, "WEBP"),
                            ] {
                                ui.add(Checkbox::new(flag, name));
                            }
                        });
                    });
                }
                CleanMode::Duplicate => {
                    ui.add_space(10.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.add_enabled_ui(!busy, |ui| {
                            ui.add(Checkbox::new(&mut st.dup_newest, tr(lang, "chk_dup_newest")));
                            ui.add(Checkbox::new(&mut st.dup_rename, tr(lang, "chk_dup_rename")));
                        });
                    });
                }
            }
        });

        ui.add_space(12.0);
        let can_act = st.can_act();
        let (mut scan, mut predel, mut delete) = (false, false, false);
        ui.horizontal(|ui| {
            let width = ((ui.available_width() - ui.spacing().item_spacing.x * 2.0) / 3.0).max(110.0);
            scan = button(ui, &pal, Tone::Primary, tr(lang, "btn_scan_clean"), !busy, width).clicked();
            let response = button(ui, &pal, Tone::Secondary, tr(lang, "btn_predel"), can_act, width);
            predel = with_tip(response, tooltip(lang, "tt_btn_predel")).clicked();
            let response = button(ui, &pal, Tone::Danger, tr(lang, "btn_delete"), can_act, width);
            delete = with_tip(response, tooltip(lang, "tt_btn_delete")).clicked();
        });
        if busy {
            ui.add_space(8.0);
            ui.horizontal(|ui| busy_indicator(ui, &pal, tr(lang, "lbl_working")));
        }

        ui.add_space(12.0);
        // Dòng "Tìm thấy N file" nằm đầu log nên giữ ở đầu, không cuộn xuống cuối.
        log_view(ui, &pal, "clean_log", &st.log, log_height(ui, RESERVED_HEIGHT), false);

        if browse {
            self.browse_dir(BrowseTarget::Clean);
        }
        if scan {
            self.click_clean_scan();
        }
        if predel {
            self.click_clean_predel();
        }
        if delete {
            self.click_clean_delete();
        }
    }
}
