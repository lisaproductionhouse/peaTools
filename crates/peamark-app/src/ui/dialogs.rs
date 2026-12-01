//! Hộp thoại (modal) và thông báo nhanh (toast).

use eframe::egui::{
    Align, Align2, Area, Color32, Context, CornerRadius, Frame, Id, Label, Layout, Margin, Modal, Order, RichText,
    Shadow, Stroke, vec2,
};
use peamark_core::i18n::tr;

use super::widgets::{Tone, button};
use crate::{
    app::{ConfirmAction, Dialog, PeaMarkApp, ToastKind},
    theme::{font, font_bold},
};

/// Các nút của một hộp thoại.
#[derive(Clone, Copy)]
enum Buttons {
    /// Một nút OK.
    Ok,
    /// Hủy / Cập nhật ngay.
    Update,
    /// Không / Có (`messagebox.askyesno`).
    YesNo(ConfirmAction),
}

impl PeaMarkApp {
    pub(crate) fn ui_dialogs(&mut self, ctx: &Context) {
        let Some(dialog) = self.dialog.clone() else {
            return;
        };
        let pal = self.pal;
        let lang = self.lang();
        let (heading, body, buttons) = match &dialog {
            Dialog::UpdateAvailable => {
                (tr(lang, "title_update_software"), tr(lang, "msg_update_available").to_string(), Buttons::Update)
            }
            Dialog::Info { title_key, text } => (tr(lang, title_key), text.clone(), Buttons::Ok),
            Dialog::Confirm { title_key, text, action } => (tr(lang, title_key), text.clone(), Buttons::YesNo(*action)),
        };

        let frame = Frame::new()
            .fill(pal.surface)
            .stroke(Stroke::new(1.0, pal.border))
            .corner_radius(CornerRadius::same(16))
            .inner_margin(Margin::same(24))
            .shadow(Shadow { offset: [0, 8], blur: 28, spread: 0, color: Color32::from_black_alpha(90) });
        let backdrop = Color32::from_black_alpha(if pal.dark { 150 } else { 90 });

        let mut open_update = false;
        let mut dismiss = false;
        let mut answer: Option<bool> = None;
        let modal = Modal::new(Id::unique("peamark_dialog")).frame(frame).backdrop_color(backdrop).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.add(Label::new(RichText::new(heading).font(font_bold(18.0))));
            ui.add_space(10.0);
            ui.add(Label::new(RichText::new(body).font(font(14.5)).color(pal.text)).wrap());
            ui.add_space(20.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| match buttons {
                Buttons::Update => {
                    if button(ui, &pal, Tone::Primary, tr(lang, "btn_update_now"), true, 0.0).clicked() {
                        open_update = true;
                    }
                    if button(ui, &pal, Tone::Secondary, tr(lang, "dlg_cancel"), true, 0.0).clicked() {
                        dismiss = true;
                    }
                }
                Buttons::Ok => {
                    if button(ui, &pal, Tone::Primary, tr(lang, "dlg_ok"), true, 90.0).clicked() {
                        dismiss = true;
                    }
                }
                Buttons::YesNo(action) => {
                    // Xoá vĩnh viễn dùng nút đỏ để khó bấm nhầm.
                    let tone = if action == ConfirmAction::CleanDelete { Tone::Danger } else { Tone::Primary };
                    if button(ui, &pal, tone, tr(lang, "dlg_yes"), true, 90.0).clicked() {
                        answer = Some(true);
                    }
                    if button(ui, &pal, Tone::Secondary, tr(lang, "dlg_no"), true, 90.0).clicked() {
                        answer = Some(false);
                    }
                }
            });
        });

        if open_update {
            self.open_update_page();
            self.dialog = None;
        } else if let Buttons::YesNo(action) = buttons {
            // Đóng bằng Esc hoặc bấm ra ngoài là "Không", như đóng hộp `askyesno` bằng nút X.
            if answer.is_some() || modal.should_close() {
                self.dialog = None;
                self.answer_confirm(action, answer.unwrap_or(false));
            }
        } else if dismiss || modal.should_close() {
            self.dialog = None;
        }
    }

    pub(crate) fn ui_toast(&mut self, ctx: &Context) {
        let Some(toast) = &self.toast else {
            return;
        };
        if self.hidden {
            return;
        }
        let pal = self.pal;
        let accent = match toast.kind {
            ToastKind::Info => pal.accent,
            ToastKind::Warning => pal.warning,
            ToastKind::Error => pal.danger,
        };
        let frame = Frame::new()
            .fill(pal.surface)
            .stroke(Stroke::new(1.5, accent))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::symmetric(16, 12))
            .shadow(Shadow { offset: [0, 4], blur: 16, spread: 0, color: Color32::from_black_alpha(70) });
        Area::new(Id::unique("peamark_toast"))
            .anchor(Align2::RIGHT_BOTTOM, vec2(-20.0, -20.0))
            .order(Order::Tooltip)
            .interactable(false)
            .show(ctx, |ui| {
                frame.show(ui, |ui| {
                    ui.set_max_width(360.0);
                    ui.add(Label::new(RichText::new(toast.text.as_str()).font(font(14.0)).color(pal.text)).wrap());
                });
            });
    }
}
