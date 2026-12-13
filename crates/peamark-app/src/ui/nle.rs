//! Trang NLE Convert: chuyển project giữa CapCut và FCP7/Premiere (XML), cả hai chiều qua server.

use eframe::egui::{Checkbox, ComboBox, Label, Margin, RichText, TextEdit, Ui};
use peamark_core::{
    i18n::{Lang, tooltip, tr},
    tools::nle::{self, NleApp, NleMode},
};

use super::{
    tool_common::{busy_indicator, caption, log_view, path_row, with_tip},
    widgets::{Tone, button, card, dim, segmented},
};
use crate::{
    app::PeaMarkApp,
    theme::{Palette, font, font_bold},
};

/// Chiều cao ô nhật ký (chỉ hiện khi có dòng nào).
const LOG_HEIGHT: f32 = 130.0;
/// Bề rộng hai hộp chọn phần mềm (`width=200` của bản Python).
const APP_COMBO_WIDTH: f32 = 200.0;
const FPS_FIELD_WIDTH: f32 = 64.0;

/// Hộp chọn một phần mềm; trả về phần mềm mới nếu người dùng vừa đổi.
fn app_combo(ui: &mut Ui, salt: &'static str, current: NleApp) -> Option<NleApp> {
    let mut picked = current;
    ComboBox::from_id_salt(salt).width(APP_COMBO_WIDTH).selected_text(current.label()).show_ui(ui, |ui| {
        for app in NleApp::ALL {
            ui.selectable_value(&mut picked, app, app.label());
        }
    });
    (picked != current).then_some(picked)
}

/// Dòng chữ giải thích dưới hai hộp chọn: tuỳ chiều đang chọn, hoặc "sắp hỗ trợ" với chiều chưa có.
fn hint_text(lang: Lang, source: NleApp, dest: NleApp, mode: Option<NleMode>) -> String {
    match mode {
        Some(NleMode::CapCutToFcp7) => tr(lang, "lbl_nle_hint_capcut").to_string(),
        Some(NleMode::Fcp7ToCapCut) => tr(lang, "lbl_nle_hint").to_string(),
        None => format!("{}{} ➔ {}", tr(lang, "lbl_nle_coming_soon"), source.label(), dest.label()),
    }
}

/// Ô FPS: gõ tự do (như ô nhập của `CTkComboBox`) và nút ▾ mở danh sách các mức hay dùng.
fn fps_field(ui: &mut Ui, pal: &Palette, fps: &mut String, enabled: bool) {
    ui.add_enabled(
        enabled,
        TextEdit::singleline(fps).id_salt("nle_fps").desired_width(FPS_FIELD_WIDTH).margin(Margin::symmetric(8, 7)),
    );
    ui.add_enabled_ui(enabled, |ui| {
        ui.menu_button(RichText::new("▾").font(font(13.0)).color(pal.text), |ui| {
            for preset in nle::FPS_CHOICES {
                if ui.selectable_label(fps == preset, preset).clicked() {
                    *fps = preset.to_string();
                    ui.close();
                }
            }
        });
    });
}

impl PeaMarkApp {
    pub(crate) fn ui_nle_page(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        let lang = self.lang();
        let st = &mut self.tools.nle;
        let busy = st.busy;
        let (mut browse, mut convert, mut save_again) = (false, false, false);

        card(ui, &pal, |ui| {
            // Đổi phần mềm nguồn/đích thì ô đường dẫn bị xoá (đường dẫn của chiều cũ không còn đúng).
            let (mut new_source, mut new_dest) = (None, None);
            ui.add_enabled_ui(!busy, |ui| {
                ui.horizontal(|ui| {
                    new_source = app_combo(ui, "nle_source", st.source);
                    ui.add(Label::new(RichText::new("➔").font(font_bold(18.0)).color(pal.text_dim)));
                    new_dest = app_combo(ui, "nle_dest", st.dest);
                });
            });
            if let Some(app) = new_source {
                st.set_source(app);
            }
            if let Some(app) = new_dest {
                st.set_dest(app);
            }

            ui.add_space(8.0);
            ui.add(Label::new(dim(&hint_text(lang, st.source, st.dest, st.mode()), &pal)).wrap());
            let Some(mode) = st.mode() else {
                return;
            };

            ui.add_space(14.0);
            browse = path_row(ui, &pal, "nle_path", &mut st.path, !busy, tooltip(lang, "tt_btn_browse_nle"), |_| {});

            if mode == NleMode::CapCutToFcp7 {
                ui.add_space(14.0);
                // Thông số chỉ có nghĩa với chiều CapCut → FCP7: FPS và DF/NDF của timeline xuất ra.
                ui.horizontal_wrapped(|ui| {
                    caption(ui, &pal, tr(lang, "lbl_nle_fps"));
                    fps_field(ui, &pal, &mut st.fps, !busy);
                    ui.add_space(14.0);
                    caption(ui, &pal, tr(lang, "lbl_nle_tc"));
                    let items = [(nle::NDF, "NDF".to_string()), (nle::DF, "DF".to_string())];
                    let picked = ui
                        .add_enabled_ui(!busy, |ui| segmented(ui, &pal, "nle_df_ndf", &items, st.df_ndf, 120.0))
                        .inner;
                    if let Some(value) = picked {
                        st.df_ndf = value;
                    }
                });
                ui.add_space(10.0);
                let response = ui.add_enabled(!busy, Checkbox::new(&mut st.relink, tr(lang, "chk_nle_relink")));
                with_tip(response, tooltip(lang, "tt_chk_nle_relink"));
            }

            ui.add_space(14.0);
            // Tính sau khi ô đường dẫn được sửa ở khung hình này, để nút theo kịp chữ vừa gõ.
            let can_convert = st.can_convert();
            ui.horizontal(|ui| {
                let response = button(ui, &pal, Tone::Primary, tr(lang, "btn_nle_run"), can_convert, 220.0);
                convert = with_tip(response, tooltip(lang, "tt_btn_run_nle")).clicked();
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
            log_view(ui, &pal, "nle_log", &st.log, LOG_HEIGHT, false);
        }

        if browse {
            self.browse_nle();
        }
        if convert {
            self.click_nle_convert();
        }
        if save_again {
            self.save_nle_result();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hint_follows_the_direction() {
        let lang = Lang::Vi;
        let text = |source, dest| hint_text(lang, source, dest, NleMode::of(source, dest));
        assert_eq!(text(NleApp::CapCut, NleApp::Fcp7), tr(lang, "lbl_nle_hint_capcut"));
        assert_eq!(text(NleApp::Fcp7, NleApp::CapCut), tr(lang, "lbl_nle_hint"));
        // Chiều chưa hỗ trợ: lời "sắp hỗ trợ" (đã có dấu xuống dòng ở cuối) rồi tên hai phần mềm.
        assert_eq!(
            text(NleApp::Resolve, NleApp::CapCut),
            format!("{}DaVinci Resolve ➔ CapCut", tr(lang, "lbl_nle_coming_soon"))
        );
        // Cùng một phần mềm hai bên cũng là chiều chưa hỗ trợ.
        assert!(text(NleApp::CapCut, NleApp::CapCut).ends_with("CapCut ➔ CapCut"));
    }
}
