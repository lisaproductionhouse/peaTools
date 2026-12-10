//! Trang Preset: ba chế độ chuyển đổi thuần tuý (LR → C1, C1 → C1, LR → LR). Cả ba chỉ cần chọn thư mục nguồn, không dùng
//! file XMP mẫu. LR → C1 không có thông số; hai chế độ còn lại có thẻ "Thông số" như tab C1 → XMP Mix (xem
//! [`super::c1xmp::params_card`]).

use eframe::egui::{Label, RichText, Ui};
use peamark_core::{
    i18n::{tooltip, tr},
    tools::convert::PresetMode,
};

use super::{
    c1xmp::{Params, labelled_path, params_card},
    tool_common::{busy_indicator, caption, indeterminate_bar, log_fill_height, log_view, with_tip},
    widgets::{Tone, button, card, dim, segmented},
};
use crate::{
    app::{BrowseTarget, PeaMarkApp},
    theme::font,
};

impl PeaMarkApp {
    pub(crate) fn ui_preset_page(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        let lang = self.lang();
        let st = &mut self.tools.preset;
        let busy = st.busy;
        let (mut browse, mut start, mut save_again) = (false, false, false);

        card(ui, &pal, |ui| {
            caption(ui, &pal, tr(lang, "lbl_c1x_mode"));
            ui.add_space(4.0);
            let modes: Vec<(PresetMode, String)> =
                PresetMode::ALL.iter().map(|mode| (*mode, tr(lang, mode.label_key()).to_string())).collect();
            let picked = ui
                .scope(|ui| {
                    ui.add_enabled_ui(!busy, |ui| segmented(ui, &pal, "preset_mode", &modes, st.mode, 420.0)).inner
                })
                .inner;
            if let Some(mode) = picked {
                st.select_mode(mode);
            }
            ui.add_space(6.0);
            ui.add(Label::new(dim(tr(lang, st.mode.hint_key()), &pal)).wrap());

            ui.add_space(14.0);
            let label = tr(lang, "lbl_preset_folder");
            browse = labelled_path(ui, &pal, label, "preset_folder", &mut st.folder, !busy, tr(lang, "btn_browse"));
        });

        let mode = st.mode;
        if mode.has_params() {
            ui.add_space(12.0);
            let params = Params {
                ns: "preset",
                checks: &mut st.checks,
                offsets: &mut st.offsets,
                brightness_locked: mode.brightness_locked(),
                wb_locked: mode.wb_locked(),
                // Góc xoay chỉ có ở luồng ghi vào bản sao của XMP mẫu (tab C1 → XMP Mix).
                rotation: false,
            };
            params_card(ui, &pal, lang, busy, params);
        }

        ui.add_space(12.0);
        let can_start = st.can_start();
        let (label_key, tip_key) = match mode {
            PresetMode::LrToC1 => ("btn_convert_lr", "tt_btn_preset_lrc1"),
            PresetMode::C1ToC1 | PresetMode::LrToLr => ("btn_c1x_convert", "tt_btn_preset_inplace"),
        };
        ui.horizontal(|ui| {
            let response = button(ui, &pal, Tone::Primary, tr(lang, label_key), can_start, 240.0);
            start = with_tip(response, tooltip(lang, tip_key)).clicked();
            if busy {
                busy_indicator(ui, &pal, tr(lang, "lbl_working"));
            }
        });
        if busy {
            // Không biết trước phần trăm (số file thì biết nhưng mỗi file một request) nên dùng thanh chạy vô định.
            ui.add_space(8.0);
            indeterminate_bar(ui, &pal);
        }

        // LR → C1: đã bị trừ phí nhưng chưa ghi được file, cho ghi lại mà không gọi server thêm lần nào.
        if !st.unsaved.is_empty() {
            ui.add_space(12.0);
            card(ui, &pal, |ui| {
                let notice =
                    RichText::new(format!("⚠ {}", tr(lang, "msg_lr_unsaved"))).font(font(14.0)).color(pal.warning);
                ui.add(Label::new(notice).wrap());
                ui.add_space(10.0);
                save_again = button(ui, &pal, Tone::Secondary, tr(lang, "btn_lr_save_again"), !busy, 0.0).clicked();
            });
        }

        ui.add_space(12.0);
        log_view(ui, &pal, "preset_log", &st.log, log_fill_height(ui), false);

        if browse {
            self.browse_dir(BrowseTarget::PresetFolder);
        }
        if start {
            self.click_preset_start();
        }
        if save_again {
            self.click_preset_save_again();
        }
    }
}
