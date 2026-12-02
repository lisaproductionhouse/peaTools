//! Thanh bên: logo, các tab công cụ, thẻ tài khoản, chọn ngôn ngữ và giao diện.

use chrono::Local;
use eframe::egui::{
    self, CentralPanel, CornerRadius, Frame, Label, Margin, Panel, RichText, ScrollArea, Sense, Stroke, Ui,
    load::SizedTexture, vec2,
};
use peamark_core::{
    config::Theme,
    consts::{ACCOUNT_URL, APP_NAME, APP_VERSION},
    i18n::{Lang, tooltip, tr},
};

use super::widgets::{Tone, avatar, button_h, coin_dot, dim, icon_button, nav_item, segmented};
use crate::{
    app::{Page, PeaMarkApp},
    platform::icon,
    theme::{font, font_bold},
};

/// Bề rộng cả thanh bên (điểm logic), gồm hai lề `SIDEBAR_PAD_X`.
pub(crate) const SIDEBAR_WIDTH: f32 = 244.0;

/// Lề trái và lề phải của nội dung thanh bên (điểm logic): nội dung rộng `SIDEBAR_WIDTH - 2 * SIDEBAR_PAD_X`.
pub(crate) const SIDEBAR_PAD_X: i8 = 14;

/// Cạnh logo ở góc trên thanh bên (điểm logic).
const LOGO_SIZE: f32 = 40.0;

/// Cạnh ảnh logo nạp vào GPU (điểm ảnh): gấp đôi cạnh logic, vừa nét ở màn hình 200% vừa thu nhỏ sạch ở 100%
/// (egui không tạo mipmap nên không nên thu nhỏ quá nhiều lần).
const LOGO_TEXTURE_PX: u32 = 80;

/// Nạp biểu tượng ứng dụng thành texture cho logo ở thanh bên (một lần, lúc khởi động).
pub(crate) fn load_logo(ctx: &egui::Context) -> egui::TextureHandle {
    let side = LOGO_TEXTURE_PX as usize;
    let image = egui::ColorImage::from_rgba_unmultiplied([side, side], &icon::rgba(LOGO_TEXTURE_PX));
    ctx.load_texture("app-logo", image, egui::TextureOptions::LINEAR)
}

/// Cửa sổ thấp hơn ngưỡng này (cao tối thiểu là 620 px) thì thanh bên thu gọn khoảng cách để các mục không bị thẻ tài
/// khoản đè lên; nếu vẫn chưa đủ chỗ thì danh sách mục cuộn được.
const COMPACT_BELOW: f32 = 700.0;

impl PeaMarkApp {
    pub(crate) fn ui_sidebar(&mut self, ui: &mut Ui) {
        let compact = ui.ctx().content_rect().height() < COMPACT_BELOW;
        let margin = Margin::symmetric(SIDEBAR_PAD_X, if compact { 12 } else { 16 });
        let frame = Frame::new().fill(self.pal.panel).inner_margin(margin);
        Panel::left("sidebar").exact_size(SIDEBAR_WIDTH).resizable(false).show_separator_line(true).frame(frame).show(
            ui,
            |ui| {
                Panel::bottom("sidebar_footer").frame(Frame::NONE).show_separator_line(false).show(ui, |ui| {
                    self.ui_sidebar_footer(ui, compact);
                });
                CentralPanel::no_frame().show(ui, |ui| {
                    self.ui_brand(ui);
                    ui.add_space(if compact { 12.0 } else { 22.0 });
                    ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| self.ui_nav(ui, compact));
                });
            },
        );
    }

    fn ui_brand(&self, ui: &mut Ui) {
        let pal = self.pal;
        ui.horizontal(|ui| {
            ui.add(egui::Image::from_texture(SizedTexture::new(self.logo.id(), vec2(LOGO_SIZE, LOGO_SIZE))));
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.add(Label::new(RichText::new(APP_NAME).font(font_bold(19.0))));
                ui.add(Label::new(dim(&format!("v{APP_VERSION}"), &pal)));
            });
        });
    }

    fn ui_nav(&mut self, ui: &mut Ui, compact: bool) {
        let pal = self.pal;
        let lang = self.lang();
        let height = if compact { 36.0 } else { 42.0 };
        // Bị khoá cập nhật: các công cụ không bấm được (Python tắt cả thanh tab); trang Cài đặt vẫn mở được.
        let locked = self.session.must_update();
        ui.spacing_mut().item_spacing.y = if compact { 2.0 } else { 4.0 };
        for page in Page::TOOLS {
            let selected = self.page == page;
            let response = nav_item(ui, &pal, page.icon(), tr(lang, page.title_key()), selected, !locked, height)
                .on_hover_text(tooltip(lang, page.tooltip_key()));
            if response.clicked() {
                self.page = page;
            }
        }
        let gap = if compact { 4.0 } else { 8.0 };
        ui.add_space(gap);
        let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
        ui.painter().rect_filled(line, CornerRadius::ZERO, pal.border);
        ui.add_space(gap);
        let page = Page::Settings;
        let response = nav_item(ui, &pal, page.icon(), tr(lang, page.title_key()), self.page == page, true, height)
            .on_hover_text(tooltip(lang, page.tooltip_key()));
        if response.clicked() {
            self.page = page;
        }
    }

    fn ui_sidebar_footer(&mut self, ui: &mut Ui, compact: bool) {
        let pal = self.pal;
        // Lấy bề rộng TRƯỚC khi vẽ thẻ tài khoản. Một widget vượt chỗ sẽ nới luôn bề rộng còn lại của `ui`
        // (`Region::expand_to_include_rect`), nên `available_width()` đo sau đó có thể rộng hơn thanh bên.
        let full_width = ui.available_width();
        ui.add_space(if compact { 4.0 } else { 8.0 });
        self.ui_account_card(ui, compact);
        ui.add_space(if compact { 8.0 } else { 12.0 });
        ui.horizontal(|ui| {
            let theme_button = 36.0;
            let width = full_width - theme_button - ui.spacing().item_spacing.x;
            let items: Vec<(Lang, String)> =
                vec![(Lang::Vi, "VI".to_string()), (Lang::En, "EN".to_string()), (Lang::Cn, "中文".to_string())];
            if let Some(lang) = segmented(ui, &pal, "lang", &items, self.lang(), width) {
                self.set_language(lang);
            }
            let glyph = if self.session.theme() == Theme::Dark { "🌙" } else { "☀" };
            let tip = match self.session.theme() {
                Theme::Dark => self.t("theme_light"),
                Theme::Light => self.t("theme_dark"),
            };
            if icon_button(ui, &pal, glyph).on_hover_text(tip).clicked() {
                self.toggle_theme();
            }
        });
    }

    fn ui_account_card(&mut self, ui: &mut Ui, compact: bool) {
        let pal = self.pal;
        let lang = self.lang();
        let (margin, avatar_size, button_height) = if compact { (8, 28.0, 30.0) } else { (12, 32.0, 38.0) };
        Frame::new()
            .fill(pal.surface)
            .stroke(Stroke::new(1.0, pal.border))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::same(margin))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                // Mọi chữ trong thẻ dùng `truncate()`: dài quá chỗ còn lại của hàng thì cắt bằng "…" chứ không kéo rộng
                // thẻ (nếu không, thẻ, nút Đăng xuất và hàng chọn ngôn ngữ bị đẩy ra ngoài mép phải thanh bên).
                let Some(email) = self.session.logged_in_user().map(str::to_owned) else {
                    ui.horizontal(|ui| {
                        avatar(ui, &pal, '?', avatar_size);
                        ui.add(
                            Label::new(RichText::new(tr(lang, "lbl_guest")).size(13.0).color(pal.text_dim)).truncate(),
                        );
                    });
                    ui.add_space(if compact { 6.0 } else { 8.0 });
                    let width = ui.available_width();
                    if button_h(ui, &pal, Tone::Secondary, tr(lang, "btn_register"), true, width, button_height)
                        .clicked()
                    {
                        self.open_url(ACCOUNT_URL);
                    }
                    return;
                };

                ui.horizontal(|ui| {
                    avatar(ui, &pal, email.chars().next().unwrap_or('?'), avatar_size);
                    // Email đầy đủ hiện ở gợi ý khi rê chuột.
                    let name = RichText::new(email.as_str()).font(font_bold(13.0)).color(pal.accent);
                    let response = ui
                        .add(Label::new(name).truncate().sense(Sense::click()))
                        .on_hover_text(&email)
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    if response.clicked() {
                        self.open_url(ACCOUNT_URL);
                    }
                });
                ui.add_space(if compact { 4.0 } else { 6.0 });

                let account = self.session.account().clone();
                let coin = self.session.coin_view(Local::now().naive_local());
                // Mỗi loại số dư một dòng riêng: dòng xu có thể dài ("3 Xu (30 ngày)") và không được xuống dòng giữa chừng.
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.horizontal(|ui| {
                    coin_dot(ui, pal.gold, 14.0);
                    let text = RichText::new(format!("{} Gold", account.gold)).font(font_bold(13.0)).color(pal.gold);
                    ui.add(Label::new(text).truncate());
                });
                if coin.coin > 0 {
                    ui.horizontal(|ui| {
                        coin_dot(ui, pal.coin, 14.0);
                        let mut text = format!("{} {}", coin.coin, tr(lang, "lbl_coin_unit"));
                        if let Some(days) = coin.days_left {
                            text.push_str(&format!(
                                " ({})",
                                tr(lang, "fmt_days_left").replace("{n}", &days.to_string())
                            ));
                        }
                        ui.add(Label::new(RichText::new(text).font(font(13.0)).color(pal.coin)).truncate());
                    });
                }
                ui.add_space(if compact { 6.0 } else { 8.0 });
                let width = ui.available_width();
                if button_h(ui, &pal, Tone::Danger, tr(lang, "btn_logout"), true, width, button_height).clicked() {
                    self.click_logout();
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_logo_texture_is_the_app_icon_at_the_loaded_size() {
        let ctx = egui::Context::default();
        let logo = load_logo(&ctx);
        assert_eq!(logo.size(), [LOGO_TEXTURE_PX as usize; 2]);
        // Cùng ảnh với biểu tượng cửa sổ/khay, chỉ khác cỡ: có điểm đặc, không phải ảnh trống.
        assert!(icon::rgba(LOGO_TEXTURE_PX).chunks_exact(4).any(|px| px[3] == 255));
    }
}
