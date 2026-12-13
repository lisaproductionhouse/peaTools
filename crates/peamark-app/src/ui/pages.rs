//! Khung các trang công cụ: dải thông báo, tiêu đề + nhãn giá, khoá cập nhật, yêu cầu đăng nhập.
//!
//! Ruột từng công cụ nằm ở `space.rs`, `clean.rs`, `filter.rs`, `preset.rs`, `c1xmp.rs`, `nle.rs`; ở đây là các cổng chặn
//! chung của chúng (đăng nhập, cập nhật).

use eframe::egui::{Align, Label, Layout, RichText, ScrollArea, Ui};
use peamark_core::{
    i18n::{tooltip, tr},
    session::cost_label,
};

use super::{
    banner as banner_ui,
    widgets::{Tone, button, cap_width, card, dim, pill},
};
use crate::{
    app::{Page, PeaMarkApp},
    theme::{font, font_bold},
};

/// Bề rộng tối đa của nội dung: màn hình rộng không kéo giãn biểu mẫu và thẻ ra quá xa.
const CONTENT_MAX_WIDTH: f32 = 820.0;

impl PeaMarkApp {
    /// Dải thông báo trên đầu vùng nội dung (chỉ khi có thông báo và đang đăng nhập hoặc bị khoá cập nhật).
    pub(crate) fn ui_banner_strip(&mut self, ui: &mut Ui) {
        if !self.banner_visible() {
            return;
        }
        let now = self.clock();
        let mut link = None;
        if let Some(cur) = self.banner.tick(now) {
            let texture = self.banner_textures.get(cur.notification.bg_image.trim());
            let response = banner_ui::show(ui, &cur, texture);
            if response.clicked() && !cur.notification.link.is_empty() {
                link = Some(cur.notification.link.clone());
            }
            ui.add_space(16.0);
        }
        if let Some(link) = link {
            self.open_url(&link);
        }
    }

    pub(crate) fn ui_page(&mut self, ui: &mut Ui) {
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            cap_width(ui, CONTENT_MAX_WIDTH);
            match self.page {
                Page::Settings => self.ui_settings(ui),
                page => self.ui_tool_page(ui, page),
            }
        });
    }

    fn ui_tool_page(&mut self, ui: &mut Ui, page: Page) {
        self.ui_page_header(ui, page);
        ui.add_space(18.0);
        if self.session.must_update() {
            self.ui_update_card(ui);
        } else if !self.session.is_logged_in() {
            self.ui_login_gate(ui);
        } else {
            match page {
                Page::Nle => self.ui_nle_page(ui),
                Page::Preset => self.ui_preset_page(ui),
                Page::C1Xmp => self.ui_c1x_page(ui),
                Page::BuildList => self.ui_build_list_page(ui),
                Page::Filter => self.ui_filter_page(ui),
                Page::Clean => self.ui_clean_page(ui),
                Page::Space => self.ui_space_page(ui),
                // Trang Cài đặt không đi qua cổng chặn của các công cụ (xem `ui_page`).
                Page::Settings => {}
            }
        }
    }

    /// Tiêu đề trang, mô tả (gợi ý của tab) và nhãn giá ở góc phải.
    pub(crate) fn ui_page_header(&self, ui: &mut Ui, page: Page) {
        let pal = self.pal;
        let lang = self.lang();
        ui.horizontal(|ui| {
            ui.add(Label::new(RichText::new(tr(lang, page.title_key())).font(font_bold(26.0))));
            if page.shows_cost() {
                let key = self.page_cost_key(page);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| self.cost_pill(ui, key));
            }
        });
        let hint = tooltip(lang, page.tooltip_key());
        if !hint.is_empty() {
            ui.add_space(2.0);
            ui.add(Label::new(dim(hint, &pal)).wrap());
        }
    }

    /// Khoá giá của nhãn giá trên đầu trang: Preset theo chế độ đang chọn (LR → C1 là `lr_c1`, hai chế độ sửa tại chỗ là
    /// `c1_xmp`), các trang khác theo `Page::cost_key`.
    fn page_cost_key(&self, page: Page) -> Option<&'static str> {
        match page {
            Page::Preset => Some(self.tools.preset.mode.cost_key()),
            page => page.cost_key(),
        }
    }

    /// Nhãn giá: "⚡ 5 Gold/Xu" nếu tính phí, "MIỄN PHÍ" nếu không (giá lấy từ server, mặc định theo `DEFAULT_COSTS`).
    /// Trang không có khoá giá (`None`, tức tab Lọc file) luôn miễn phí.
    fn cost_pill(&self, ui: &mut Ui, key: Option<&str>) {
        let pal = self.pal;
        let lang = self.lang();
        let costs = self.session.costs();
        if let Some(key) = key.filter(|key| costs.is_paid(key)) {
            let text = format!("⚡ {}", cost_label(lang, costs.cost(key), costs.mode(key)));
            pill(ui, &text, pal.warning, pal.warning.gamma_multiply(0.16));
        } else {
            pill(ui, tr(lang, "lbl_free"), pal.success, pal.success.gamma_multiply(0.16));
        }
    }

    /// Chưa đăng nhập: thẻ đăng nhập ngay tại trang (bản Python hiện hộp thoại `msg_login_req` rồi chuyển sang tab Cài đặt).
    fn ui_login_gate(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        let lang = self.lang();
        ui.scope(|ui| {
            cap_width(ui, 460.0);
            card(ui, &pal, |ui| {
                ui.add(Label::new(RichText::new("🔒").font(font(30.0))));
                ui.add_space(6.0);
                ui.add(Label::new(RichText::new(tr(lang, "lbl_login_hint")).font(font_bold(17.0))).wrap());
                ui.add_space(14.0);
                self.ui_login_form(ui, "gate");
            });
        });
    }

    /// Bị khoá vì có bản mới: chỉ còn nút tải bản cập nhật.
    fn ui_update_card(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        let lang = self.lang();
        ui.scope(|ui| {
            cap_width(ui, 520.0);
            card(ui, &pal, |ui| {
                ui.add(Label::new(RichText::new("⚠").font(font(30.0)).color(pal.warning)));
                ui.add_space(6.0);
                ui.add(Label::new(RichText::new(tr(lang, "title_update_required")).font(font_bold(18.0))));
                ui.add_space(8.0);
                ui.add(Label::new(RichText::new(tr(lang, "msg_update_required")).font(font(14.5))).wrap());
                ui.add_space(16.0);
                if button(ui, &pal, Tone::Primary, tr(lang, "btn_update_now"), true, 0.0).clicked() {
                    self.open_update_page();
                }
            });
        });
    }
}
