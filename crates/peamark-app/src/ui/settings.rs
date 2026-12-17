//! Trang Cài đặt (tab "Về / Cài đặt" của bản Python): tài khoản, tuỳ chọn, thông tin phiên bản.
//!
//! Dàn trang gom gọn thành một cột: hai thẻ cùng bề rộng, mỗi thẻ là một biểu mẫu "nhãn | giá trị" với cột nhãn thẳng hàng
//! giữa hai thẻ. Thẻ Tài khoản là bảng chỉ đọc (Email, Gold, Xu, hạn của Xu; nút ĐĂNG XUẤT ở góc phải tiêu đề). Thẻ tuỳ chọn
//! gồm Ngôn ngữ, Giao diện (hai thanh chọn cùng bề rộng) và Hệ thống (hai ô tick xếp dưới một nhãn), rồi dòng phiên bản /
//! lần đồng bộ cuối nằm ngay cuối thẻ đó. Ở cửa sổ nhỏ nhất (900x620) trang đã đăng nhập vừa khung, không phải cuộn.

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
    theme::{Palette, font_bold},
};

/// Bề rộng tối đa của cột nội dung khi đã đăng nhập: hai thẻ cùng mép trái và mép phải, không căng hết cửa sổ.
pub(crate) const COLUMN_WIDTH: f32 = 640.0;
/// Chưa đăng nhập chỉ có thẻ đăng nhập và thẻ tuỳ chọn, nên cột hẹp hơn.
pub(crate) const GUEST_COLUMN_WIDTH: f32 = 460.0;
/// Cột nhãn của hai bảng (đủ cho "Xu hết hạn vào"), để giá trị và điều khiển của cả hai thẻ thẳng một mép.
const LABEL_COLUMN: f32 = 100.0;
/// Khoảng cách giữa cột nhãn và cột giá trị.
const LABEL_GAP: f32 = 20.0;
/// Bề rộng chung của hai thanh chọn Ngôn ngữ và Giao diện: mép phải của chúng thẳng hàng. Cột nhãn + khoảng cách + thanh chọn
/// (100 + 20 + 290) vừa trong ruột thẻ của cột khách (460 - 2 x 20), nên thẻ tuỳ chọn không rộng hơn thẻ đăng nhập.
const SEGMENT_WIDTH: f32 = 290.0;

/// Bỏ dấu hai chấm và khoảng trắng cuối của nhãn bản Python ("Tài khoản: ", "上次同步： ").
fn label_text(s: &str) -> &str {
    s.trim_end().trim_end_matches([':', '：']).trim_end()
}

/// Đường kẻ ngang mảnh ngăn hai phần trong một thẻ.
fn divider(ui: &mut Ui, pal: &Palette) {
    let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(line, CornerRadius::ZERO, pal.border);
}

impl PeaMarkApp {
    pub(crate) fn ui_settings(&mut self, ui: &mut Ui) {
        self.ui_page_header(ui, Page::Settings);
        ui.add_space(18.0);
        let column = if self.session.logged_in_user().is_some() { COLUMN_WIDTH } else { GUEST_COLUMN_WIDTH };
        ui.scope(|ui| {
            cap_width(ui, column);
            self.ui_settings_account(ui);
            ui.add_space(14.0);
            self.ui_settings_preferences(ui);
        });
        ui.add_space(8.0);
    }

    fn ui_settings_account(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        let lang = self.lang();
        let Some(email) = self.session.logged_in_user().map(str::to_owned) else {
            // Khách: biểu mẫu đăng nhập.
            card(ui, &pal, |ui| {
                ui.add(Label::new(title(tr(lang, "lbl_guest"), 16.0)));
                ui.add_space(10.0);
                self.ui_login_form(ui, "settings");
            });
            return;
        };

        let account = self.session.account().clone();
        let coin = self.session.coin_view(Local::now().naive_local());
        let mut coin_text = coin.coin.to_string();
        if let Some(days) = coin.days_left {
            coin_text.push_str(&format!(" ({})", tr(lang, "fmt_days_left").replace("{n}", &days.to_string())));
        }
        let expiry = match (&coin.expiry_text, coin.coin > 0) {
            (Some(text), _) => text.clone(),
            // Có coin nhưng không có hạn (`coin_expires_at` NULL).
            (None, true) => tr(lang, "lbl_expire_none").to_string(),
            (None, false) => "--/--/----".to_string(),
        };
        card(ui, &pal, |ui| {
            ui.horizontal(|ui| {
                ui.add(Label::new(title(label_text(tr(lang, "lbl_account_status")), 16.0)));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if button(ui, &pal, Tone::Danger, tr(lang, "btn_logout"), true, 0.0).clicked() {
                        self.click_logout();
                    }
                });
            });
            ui.add_space(6.0);
            // Hàng thấp hơn mặc định (32): bốn dòng chữ không cần ô bấm cao.
            ui.spacing_mut().interact_size.y = 22.0;
            Grid::new("account_grid").num_columns(2).min_col_width(LABEL_COLUMN).spacing([LABEL_GAP, 4.0]).show(
                ui,
                |ui| {
                    ui.add(Label::new(dim("Email", &pal)));
                    // Email dài thì cắt bớt ở mép thẻ (rê chuột để xem đủ) thay vì tràn ra ngoài.
                    ui.add(
                        Label::new(RichText::new(email.as_str()).font(font_bold(14.0)).color(pal.accent)).truncate(),
                    )
                    .on_hover_text(email.as_str());
                    ui.end_row();

                    ui.add(Label::new(dim("Gold", &pal)));
                    ui.add(Label::new(RichText::new(account.gold.to_string()).font(font_bold(14.0)).color(pal.gold)));
                    ui.end_row();

                    ui.add(Label::new(dim(tr(lang, "lbl_coin_unit"), &pal)));
                    ui.add(Label::new(RichText::new(coin_text).font(font_bold(14.0)).color(pal.coin)));
                    ui.end_row();

                    ui.add(Label::new(dim(label_text(tr(lang, "lbl_expire")), &pal)));
                    ui.add(Label::new(RichText::new(expiry).size(14.0)));
                    ui.end_row();
                },
            );
        });
    }

    /// Ngôn ngữ, giao diện sáng/tối, hệ thống (khởi động cùng Windows, thu nhỏ xuống khay) và dòng phiên bản.
    fn ui_settings_preferences(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        let lang = self.lang();
        card(ui, &pal, |ui| {
            // Hai ô tick xếp sát nhau hơn mặc định (hàng 32); thanh chọn tự có chiều cao riêng nên không bị ảnh hưởng.
            ui.spacing_mut().interact_size.y = 24.0;
            Grid::new("prefs_grid").num_columns(2).min_col_width(LABEL_COLUMN).spacing([LABEL_GAP, 10.0]).show(
                ui,
                |ui| {
                    ui.add(Label::new(dim(tr(lang, "lbl_language"), &pal)));
                    let languages: Vec<(Lang, String)> =
                        Lang::ALL.iter().map(|l| (*l, l.native_name().to_string())).collect();
                    if let Some(picked) = segmented(ui, &pal, "settings_lang", &languages, lang, SEGMENT_WIDTH) {
                        self.set_language(picked);
                    }
                    ui.end_row();

                    let theme_label = tr(lang, "lbl_theme").trim_start_matches("🎨");
                    ui.add(Label::new(dim(label_text(theme_label).trim_start(), &pal)));
                    let themes = [
                        (Theme::Dark, tr(lang, "theme_dark").to_string()),
                        (Theme::Light, tr(lang, "theme_light").to_string()),
                    ];
                    if let Some(picked) =
                        segmented(ui, &pal, "settings_theme", &themes, self.session.theme(), SEGMENT_WIDTH)
                    {
                        self.set_theme(picked);
                    }
                    ui.end_row();

                    // Hai tuỳ chọn của hệ thống xếp dưới một nhãn: nhãn thẳng hàng với ô tick đầu.
                    ui.add(Label::new(dim(tr(lang, "lbl_system"), &pal)));
                    let supported = platform::autostart_supported();
                    let mut autostart = self.autostart;
                    let response = ui
                        .add_enabled(supported, Checkbox::new(&mut autostart, tr(lang, "chk_autostart")))
                        .on_hover_text(tooltip(lang, "tt_chk_autostart"));
                    if response.changed() {
                        self.set_autostart(autostart);
                    }
                    ui.end_row();

                    ui.label("");
                    let mut tray = self.session.min_to_tray();
                    let response = ui
                        .add(Checkbox::new(&mut tray, tr(lang, "chk_tray")))
                        .on_hover_text(tooltip(lang, "tt_chk_tray"));
                    if response.changed() {
                        self.set_min_to_tray(tray);
                    }
                    ui.end_row();
                },
            );

            ui.add_space(14.0);
            divider(ui, &pal);
            ui.add_space(12.0);
            self.ui_settings_footer(ui);
        });
    }

    /// Phiên bản và lần đồng bộ cuối, một dòng nhỏ ở cuối thẻ tuỳ chọn.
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
