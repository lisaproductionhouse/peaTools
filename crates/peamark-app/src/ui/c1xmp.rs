//! Trang C1 → XMP: đồng bộ Exposure, Brightness, White Balance, Shadows, Saturation (và góc xoay Rotation ở C1 → LR) từ
//! file `.cos` (hoặc `.xmp`) vào file XMP, cả lô trong một lần chạy.

use eframe::egui::{Align2, Checkbox, Grid, Label, Margin, RichText, TextEdit, Ui, Vec2, vec2};
use peamark_core::{
    i18n::{Lang, tooltip, tr},
    tools::convert::{
        C1Mode, STEP_BRIGHTNESS, STEP_EXPOSURE, STEP_SATURATION, STEP_SHADOWS, STEP_TEMP, STEP_TINT, Stepper,
    },
};

use super::{
    tool_common::{busy_indicator, caption, indeterminate_bar, log_fill_height, log_view, path_row, with_tip},
    widgets::{Tone, button, card, dim, icon_button_sized, segmented},
};
use crate::{
    app::{BrowseTarget, PeaMarkApp},
    theme::Palette,
};

/// Từ bề rộng này trở lên, ô thư mục nguồn và ô file mẫu xếp cạnh nhau (đỡ tốn chiều cao).
const SIDE_BY_SIDE_FROM: f32 = 560.0;
/// Từ bề rộng này trở lên xếp 3 thông số mỗi hàng (như bản Python), hẹp hơn thì 2, hẹp nữa thì 1.
const THREE_COLUMNS_FROM: f32 = 660.0;
const TWO_COLUMNS_FROM: f32 = 470.0;
/// Kích thước nút − / + và ô số của bộ chỉnh.
const STEP_BUTTON: Vec2 = vec2(28.0, 30.0);
const STEP_FIELD_WIDTH: f32 = 52.0;

fn mode_hint_key(mode: C1Mode) -> &'static str {
    match mode {
        C1Mode::C1ToLr => "lbl_c1x_mode_c1lr",
        C1Mode::C1ToC1 => "lbl_c1x_mode_c1c1",
        C1Mode::LrToLr => "lbl_c1x_mode_lrlr",
    }
}

/// Ô đường dẫn có nhãn phía trên: trả về `true` khi bấm nút chọn.
fn labelled_path(
    ui: &mut Ui,
    pal: &Palette,
    label: &str,
    salt: &'static str,
    text: &mut String,
    enabled: bool,
    tip: &str,
) -> bool {
    caption(ui, pal, label);
    ui.add_space(4.0);
    path_row(ui, pal, salt, text, enabled, tip, |_| {})
}

/// Một thông số đồng bộ: ô tick (Tint không có) + bộ chỉnh bù trừ.
struct Cell<'a> {
    check: Option<&'a mut bool>,
    /// Ô tick bị khoá (WB ở C1 → C1, Brightness ở LR → LR).
    locked: bool,
    label_key: &'static str,
    tip_key: Option<&'static str>,
    salt: &'static str,
    text: &'a mut String,
    spec: Stepper,
}

/// Bộ chỉnh `[−][ô nhập][+]` (`make_stepper`): bấm nút thì cộng/trừ một bước và kẹp trong khoảng cho phép.
fn stepper(ui: &mut Ui, pal: &Palette, salt: &'static str, text: &mut String, spec: Stepper, enabled: bool) {
    ui.add_enabled_ui(enabled, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if icon_button_sized(ui, pal, "−", STEP_BUTTON).clicked() {
                *text = spec.press(text, -1);
            }
            ui.add(
                TextEdit::singleline(text)
                    .id_salt(salt)
                    .desired_width(STEP_FIELD_WIDTH)
                    .align(Align2::CENTER_CENTER)
                    .margin(Margin::symmetric(4, 7)),
            );
            if icon_button_sized(ui, pal, "+", STEP_BUTTON).clicked() {
                *text = spec.press(text, 1);
            }
        });
    });
}

fn cell(ui: &mut Ui, pal: &Palette, lang: Lang, busy: bool, cell: Cell<'_>) {
    let label = tr(lang, cell.label_key);
    match cell.check {
        Some(flag) => {
            let response = ui.add_enabled(!busy && !cell.locked, Checkbox::new(flag, label));
            if let Some(key) = cell.tip_key {
                with_tip(response, tooltip(lang, key));
            }
        }
        None => {
            ui.add(Label::new(RichText::new(label)));
        }
    }
    stepper(ui, pal, cell.salt, cell.text, cell.spec, !busy);
}

impl PeaMarkApp {
    pub(crate) fn ui_c1x_page(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        let lang = self.lang();
        let st = &mut self.tools.c1x;
        let busy = st.busy;
        let mut browse: Option<BrowseTarget> = None;
        let mut start = false;

        card(ui, &pal, |ui| {
            caption(ui, &pal, tr(lang, "lbl_c1x_mode"));
            ui.add_space(4.0);
            let modes: Vec<(C1Mode, String)> =
                C1Mode::ALL.iter().map(|mode| (*mode, tr(lang, mode.label_key()).to_string())).collect();
            let picked = ui
                .scope(|ui| {
                    ui.add_enabled_ui(!busy, |ui| segmented(ui, &pal, "c1x_mode", &modes, st.mode, 420.0)).inner
                })
                .inner;
            if let Some(mode) = picked {
                st.select_mode(mode);
            }
            ui.add_space(6.0);
            ui.add(Label::new(dim(tr(lang, mode_hint_key(st.mode)), &pal)).wrap());

            ui.add_space(14.0);
            let (folder_label, folder_tip) = (tr(lang, "lbl_c1x_folder"), tr(lang, "btn_browse"));
            let (template_label, template_tip) = (tr(lang, "lbl_c1x_template"), tr(lang, "btn_browse_file"));
            if !st.mode.needs_template() {
                // Hai chế độ ghi đè tại chỗ không cần file XMP mẫu.
                if labelled_path(ui, &pal, folder_label, "c1x_folder", &mut st.folder, !busy, folder_tip) {
                    browse = Some(BrowseTarget::C1xFolder);
                }
            } else if ui.available_width() >= SIDE_BY_SIDE_FROM {
                // Chế độ C1 → LR: thư mục nguồn và file mẫu cạnh nhau.
                ui.columns(2, |cols| {
                    if labelled_path(&mut cols[0], &pal, folder_label, "c1x_folder", &mut st.folder, !busy, folder_tip)
                    {
                        browse = Some(BrowseTarget::C1xFolder);
                    }
                    let template = &mut st.template;
                    if labelled_path(&mut cols[1], &pal, template_label, "c1x_template", template, !busy, template_tip)
                    {
                        browse = Some(BrowseTarget::C1xTemplate);
                    }
                });
            } else {
                if labelled_path(ui, &pal, folder_label, "c1x_folder", &mut st.folder, !busy, folder_tip) {
                    browse = Some(BrowseTarget::C1xFolder);
                }
                ui.add_space(12.0);
                if labelled_path(ui, &pal, template_label, "c1x_template", &mut st.template, !busy, template_tip) {
                    browse = Some(BrowseTarget::C1xTemplate);
                }
            }
        });

        ui.add_space(12.0);
        card(ui, &pal, |ui| {
            caption(ui, &pal, tr(lang, "lbl_c1x_params"));
            ui.add_space(8.0);
            let mode = st.mode;
            let (checks, offsets) = (&mut st.checks, &mut st.offsets);
            // Thứ tự của bản Python: hàng 1 Exposure, Brightness, WB (Temp); hàng 2 Tint, Shadows, Saturation.
            let cells = [
                Cell {
                    check: Some(&mut checks.exposure),
                    locked: false,
                    label_key: "chk_c1x_exposure",
                    tip_key: None,
                    salt: "c1x_exposure",
                    text: &mut offsets.exposure,
                    spec: STEP_EXPOSURE,
                },
                Cell {
                    check: Some(&mut checks.brightness),
                    locked: mode.brightness_locked(),
                    label_key: "chk_c1x_brightness",
                    tip_key: None,
                    salt: "c1x_brightness",
                    text: &mut offsets.brightness,
                    spec: STEP_BRIGHTNESS,
                },
                Cell {
                    check: Some(&mut checks.wb),
                    locked: mode.wb_locked(),
                    label_key: "chk_c1x_wb",
                    tip_key: None,
                    salt: "c1x_temp",
                    text: &mut offsets.temp,
                    spec: STEP_TEMP,
                },
                Cell {
                    check: None,
                    locked: false,
                    label_key: "lbl_c1x_tint",
                    tip_key: None,
                    salt: "c1x_tint",
                    text: &mut offsets.tint,
                    spec: STEP_TINT,
                },
                Cell {
                    check: Some(&mut checks.shadows),
                    locked: false,
                    label_key: "chk_c1x_shadows",
                    tip_key: None,
                    salt: "c1x_shadows",
                    text: &mut offsets.shadows,
                    spec: STEP_SHADOWS,
                },
                Cell {
                    check: Some(&mut checks.saturation),
                    locked: false,
                    label_key: "chk_c1x_saturation",
                    tip_key: Some("tt_chk_c1x_saturation"),
                    salt: "c1x_saturation",
                    text: &mut offsets.saturation,
                    spec: STEP_SATURATION,
                },
            ];
            let room = ui.available_width();
            let columns = if room >= THREE_COLUMNS_FROM {
                3
            } else if room >= TWO_COLUMNS_FROM {
                2
            } else {
                1
            };
            Grid::new("c1x_offsets").num_columns(columns * 2).spacing([22.0, 10.0]).show(ui, |ui| {
                for (i, one) in cells.into_iter().enumerate() {
                    cell(ui, &pal, lang, busy, one);
                    if (i + 1) % columns == 0 {
                        ui.end_row();
                    }
                }
            });
            // Góc xoay không có bù trừ nên chỉ có ô tick; bị khoá (và bỏ tick) ở hai chế độ ghi đè tại chỗ.
            ui.add_space(10.0);
            let rotation = Checkbox::new(&mut checks.rotation, tr(lang, "chk_c1x_rotation"));
            let response = ui.add_enabled(!busy && !mode.rotation_locked(), rotation);
            with_tip(response, tooltip(lang, "tt_chk_c1x_rotation"));
        });

        ui.add_space(12.0);
        let can_start = st.can_start();
        ui.horizontal(|ui| {
            let response = button(ui, &pal, Tone::Primary, tr(lang, "btn_c1x_convert"), can_start, 240.0);
            start = with_tip(response, tooltip(lang, "tt_btn_c1x_convert")).clicked();
            if busy {
                busy_indicator(ui, &pal, &progress_text(lang, st.sending));
            }
        });
        if busy {
            // Cả lô xử lý trong một lượt nên không biết trước phần trăm: dùng thanh chạy vô định.
            ui.add_space(8.0);
            indeterminate_bar(ui, &pal);
        }

        ui.add_space(12.0);
        log_view(ui, &pal, "c1x_log", &st.log, log_fill_height(ui), false);

        if let Some(target) = browse {
            match target {
                BrowseTarget::C1xFolder => self.browse_dir(target),
                _ => self.browse_file(target),
            }
        }
        if start {
            self.click_c1x_start();
        }
    }
}

/// "Đang gửi n file lên máy chủ để xử lý..." khi đã đọc xong file, "Đang xử lý..." trước đó.
fn progress_text(lang: Lang, sending: Option<usize>) -> String {
    match sending {
        Some(n) => crate::tools::fill(tr(lang, "msg_c1x_sending"), &[("n", &n.to_string())]),
        None => tr(lang, "lbl_working").to_string(),
    }
}
