//! Trang Cài đặt (tab "Về / Cài đặt" của bản Python): tài khoản, tuỳ chọn, thông tin phiên bản.
//!
//! Dàn trang gọn để ở cửa sổ mặc định (1120x740) không phải cuộn: thẻ tài khoản, một thẻ tuỳ chọn, một dòng thông tin.

use chrono::Local;
use eframe::egui::{Align, Checkbox, CornerRadius, Grid, Label, Layout, RichText, Sense, Ui, vec2};
use peamark_core::{
    config::Theme,
    consts::APP_VERSION,
    i18n::{Lang, tooltip, tr},
};

use super::widgets::{Tone, button, cap_width, card, dim, segmented, title};
use crate::{
    app::{Page, PeaMarkApp},
    platform,
    theme::font_bold,
};

/// Bỏ dấu hai chấm và khoảng trắng cuối của nhãn bản Python ("Tài khoản: ", "上次同步： ").
fn label_text(s: &str) -> &str {
    s.trim_end().trim_end_matches([':', '：']).trim_end()
}

impl PeaMarkApp {
    pub(crate) fn ui_settings(&mut self, ui: &mut Ui) {
        self.ui_page_header(ui, Page::Settings);
        ui.add_space(18.0);
        self.ui_settings_account(ui);
        ui.add_space(14.0);
        self.ui_settings_preferences(ui);
        ui.add_space(14.0);
        self.ui_settings_footer(ui);
        ui.add_space(8.0);
    }

    fn ui_settings_account(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        let lang = self.lang();
        let Some(email) = self.session.logged_in_user().map(str::to_owned) else {
            // Khách: biểu mẫu đăng nhập.
            ui.scope(|ui| {
                cap_width(ui, 460.0);
                card(ui, &pal, |ui| {
                    ui.add(Label::new(title(tr(lang, "lbl_guest"), 16.0)));
                    ui.add_space(10.0);
                    self.ui_login_form(ui, "settings");
                });
            });
            return;
        };

        let account = self.session.account().clone();
        let coin = self.session.coin_view(Local::now().naive_local());
        card(ui, &pal, |ui| {
            ui.horizontal(|ui| {
                ui.add(Label::new(title(label_text(tr(lang, "lbl_account_status")), 16.0)));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if button(ui, &pal, Tone::Danger, tr(lang, "btn_logout"), true, 0.0).clicked() {
                        self.click_logout();
                    }
                });
            });
            ui.add_space(10.0);
            Grid::new("account_grid").num_columns(2).spacing([24.0, 10.0]).show(ui, |ui| {
                ui.add(Label::new(dim("Email", &pal)));
                ui.add(Label::new(RichText::new(email.as_str()).font(font_bold(14.0)).color(pal.accent)));
                ui.end_row();

                ui.add(Label::new(dim("Gold", &pal)));
                ui.add(Label::new(RichText::new(account.gold.to_string()).font(font_bold(14.0)).color(pal.gold)));
                ui.end_row();

                ui.add(Label::new(dim(tr(lang, "lbl_coin_unit"), &pal)));
                let mut coin_text = coin.coin.to_string();
                if let Some(days) = coin.days_left {
                    coin_text.push_str(&format!(" ({})", tr(lang, "fmt_days_left").replace("{n}", &days.to_string())));
                }
                ui.add(Label::new(RichText::new(coin_text).font(font_bold(14.0)).color(pal.coin)));
                ui.end_row();

                ui.add(Label::new(dim(label_text(tr(lang, "lbl_expire")), &pal)));
                let expiry = match (&coin.expiry_text, coin.coin > 0) {
                    (Some(text), _) => text.clone(),
                    // Có coin nhưng không có hạn (`coin_expires_at` NULL).
                    (None, true) => tr(lang, "lbl_expire_none").to_string(),
                    (None, false) => "--/--/----".to_string(),
                };
                ui.add(Label::new(RichText::new(expiry).size(14.0)));
                ui.end_row();
            });
        });
    }

    /// Ngôn ngữ, giao diện sáng/tối, khởi động cùng Windows, thu nhỏ xuống khay.
    fn ui_settings_preferences(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        let lang = self.lang();
        card(ui, &pal, |ui| {
            Grid::new("prefs_grid").num_columns(2).spacing([28.0, 14.0]).show(ui, |ui| {
                ui.add(Label::new(dim(tr(lang, "lbl_language"), &pal)));
                let languages: Vec<(Lang, String)> =
                    Lang::ALL.iter().map(|l| (*l, l.native_name().to_string())).collect();
                if let Some(picked) = segmented(ui, &pal, "settings_lang", &languages, lang, 330.0) {
                    self.set_language(picked);
                }
                ui.end_row();

                let theme_label = tr(lang, "lbl_theme").trim_start_matches("🎨");
                ui.add(Label::new(dim(label_text(theme_label).trim_start(), &pal)));
                let themes = [
                    (Theme::Dark, tr(lang, "theme_dark").to_string()),
                    (Theme::Light, tr(lang, "theme_light").to_string()),
                ];
                if let Some(picked) = segmented(ui, &pal, "settings_theme", &themes, self.session.theme(), 220.0) {
                    self.set_theme(picked);
                }
                ui.end_row();
            });

            ui.add_space(14.0);
            let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
            ui.painter().rect_filled(line, CornerRadius::ZERO, pal.border);
            ui.add_space(14.0);

            let supported = platform::autostart_supported();
            let mut autostart = self.autostart;
            let response = ui
                .add_enabled(supported, Checkbox::new(&mut autostart, tr(lang, "chk_autostart")))
                .on_hover_text(tooltip(lang, "tt_chk_autostart"));
            if response.changed() {
                self.set_autostart(autostart);
            }

            ui.add_space(8.0);
            let mut tray = self.session.min_to_tray();
            let response =
                ui.add(Checkbox::new(&mut tray, tr(lang, "chk_tray"))).on_hover_text(tooltip(lang, "tt_chk_tray"));
            if response.changed() {
                self.set_min_to_tray(tray);
            }
        });
    }

    /// Phiên bản và lần đồng bộ cuối, một dòng nhỏ ở cuối trang.
    fn ui_settings_footer(&self, ui: &mut Ui) {
        let pal = self.pal;
        let lang = self.lang();
        let synced = match self.last_sync {
            Some(t) => t.format("%H:%M:%S  %d/%m/%Y").to_string(),
            None => "--".to_string(),
        };
        ui.horizontal_wrapped(|ui| {
            ui.add(Label::new(
                RichText::new(format!("{} {APP_VERSION}", tr(lang, "lbl_version")))
                    .font(font_bold(13.0))
                    .color(pal.text_dim),
            ));
            ui.add(Label::new(dim(&format!("·  {} {synced}", tr(lang, "lbl_last_sync").trim_end()), &pal)));
        });
    }
}
