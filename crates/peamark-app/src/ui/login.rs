//! Biểu mẫu đăng nhập: dùng ở trang Cài đặt (khi chưa đăng nhập) và ở màn "cần đăng nhập" của các công cụ.

use eframe::egui::{Checkbox, Id, Key, Label, Margin, RichText, Spinner, TextEdit, Ui};
use peamark_core::{consts::ACCOUNT_URL, i18n::tr};

use super::widgets::{Tone, button, dim};
use crate::app::PeaMarkApp;

impl PeaMarkApp {
    /// `salt` phân biệt các biểu mẫu có thể cùng xuất hiện trong một khung hình (id ô nhập không được trùng nhau).
    ///
    /// Enter ở ô email nhảy sang ô mật khẩu, Enter ở ô mật khẩu gửi đăng nhập.
    pub(crate) fn ui_login_form(&mut self, ui: &mut Ui, salt: &'static str) {
        let pal = self.pal;
        let lang = self.lang();
        let busy = self.login_busy;
        let email_id = Id::unique((salt, "email"));
        let pass_id = Id::unique((salt, "pass"));
        let mut submit = false;

        ui.add(Label::new(dim(tr(lang, "lbl_user"), &pal)));
        ui.add_space(2.0);
        let email = ui.add_enabled(
            !busy,
            TextEdit::singleline(&mut self.email)
                .id(email_id)
                .hint_text("name@example.com")
                .desired_width(f32::INFINITY)
                .margin(Margin::symmetric(12, 9)),
        );
        if email.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            ui.memory_mut(|m| m.request_focus(pass_id));
        }
        ui.add_space(10.0);

        ui.add(Label::new(dim(tr(lang, "lbl_pass"), &pal)));
        ui.add_space(2.0);
        let pass = ui.add_enabled(
            !busy,
            TextEdit::singleline(&mut self.password)
                .id(pass_id)
                .password(true)
                .desired_width(f32::INFINITY)
                .margin(Margin::symmetric(12, 9)),
        );
        if pass.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            submit = true;
        }
        ui.add_space(10.0);

        ui.add_enabled(!busy, Checkbox::new(&mut self.remember, tr(lang, "chk_rem")));

        if let Some(warn) = &self.login_warn {
            ui.add_space(8.0);
            ui.add(Label::new(RichText::new(warn.as_str()).size(13.0).color(pal.danger)).wrap());
        }
        ui.add_space(12.0);

        let mut retry = false;
        ui.horizontal(|ui| {
            if button(ui, &pal, Tone::Primary, tr(lang, "btn_login"), !busy, 130.0).clicked() {
                submit = true;
            }
            if button(ui, &pal, Tone::Secondary, tr(lang, "btn_register"), true, 0.0).clicked() {
                self.open_url(ACCOUNT_URL);
            }
            if busy {
                ui.add(Spinner::new().size(20.0));
            } else if self.autologin_failed
                && button(ui, &pal, Tone::Secondary, tr(lang, "btn_retry"), true, 0.0).clicked()
            {
                retry = true;
            }
        });

        if retry {
            self.retry_saved_login();
        } else if submit {
            self.click_login();
        }
    }
}
