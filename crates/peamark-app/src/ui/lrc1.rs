//! Trang LR → C1: chọn một file XMP/lrtemplate, gửi lên server và lưu file `.costyle` nhận về.

use eframe::egui::{Label, RichText, Ui};
use peamark_core::i18n::tr;

use super::{
    tool_common::{busy_indicator, log_view, path_row},
    widgets::{Tone, button, card, dim, title},
};
use crate::{
    app::{BrowseTarget, PeaMarkApp},
    theme::font,
};

/// Chiều cao ô nhật ký (chỉ hiện khi có dòng nào).
const LOG_HEIGHT: f32 = 130.0;

impl PeaMarkApp {
    pub(crate) fn ui_lr_page(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        let lang = self.lang();
        let st = &mut self.tools.lr;
        let busy = st.busy;
        let (mut browse, mut convert, mut save_again) = (false, false, false);

        card(ui, &pal, |ui| {
            ui.add(Label::new(title(tr(lang, "lbl_lr_title"), 17.0)).wrap());
            ui.add_space(2.0);
            ui.add(Label::new(dim(tr(lang, "lbl_lr_hint"), &pal)).wrap());
            ui.add_space(14.0);
            browse = path_row(ui, &pal, "lr_path", &mut st.path, !busy, tr(lang, "btn_browse_file"), |_| {});
            ui.add_space(14.0);
            // Tính sau khi ô đường dẫn được sửa ở khung hình này, để nút theo kịp chữ vừa gõ.
            let can_convert = st.can_convert();
            ui.horizontal(|ui| {
                convert = button(ui, &pal, Tone::Primary, tr(lang, "btn_convert_lr"), can_convert, 220.0).clicked();
                if busy {
                    busy_indicator(ui, &pal, tr(lang, "lbl_working"));
                }
            });
        });

        // Đã bị trừ phí nhưng chưa lưu được file: cho lưu lại mà không gọi server thêm lần nào.
        if st.unsaved.is_some() {
            ui.add_space(12.0);
            card(ui, &pal, |ui| {
                let notice =
                    RichText::new(format!("⚠ {}", tr(lang, "msg_lr_unsaved"))).font(font(14.0)).color(pal.warning);
                ui.add(Label::new(notice).wrap());
                ui.add_space(10.0);
                save_again = button(ui, &pal, Tone::Secondary, tr(lang, "btn_lr_save_again"), !busy, 0.0).clicked();
            });
        }

        if !st.log.lines().is_empty() {
            ui.add_space(12.0);
            log_view(ui, &pal, "lr_log", &st.log, LOG_HEIGHT, false);
        }

        if browse {
            self.browse_file(BrowseTarget::LrFile);
        }
        if convert {
            self.click_lr_convert();
        }
        if save_again {
            self.save_lr_result();
        }
    }
}
