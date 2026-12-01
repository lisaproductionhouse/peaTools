//! Các thành phần giao diện dùng chung: nút, thẻ, nhãn giá, nút chọn dạng đoạn, mục thanh bên…

use eframe::egui::{
    Align2, Color32, CornerRadius, CursorIcon, Frame, Margin, Rect, Response, RichText, Sense, Stroke, StrokeKind, Ui,
    Vec2, vec2,
};

use crate::theme::{Palette, font, font_bold};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tone {
    Primary,
    Secondary,
    Danger,
}

/// Nút có màu theo bảng màu, đổi màu khi rê/bấm. `min_width` = 0 thì vừa chữ.
pub fn button(ui: &mut Ui, pal: &Palette, tone: Tone, text: &str, enabled: bool, min_width: f32) -> Response {
    button_h(ui, pal, tone, text, enabled, min_width, 38.0)
}

/// Như [`button`] nhưng chọn được chiều cao (thanh bên thu gọn khi cửa sổ thấp).
pub fn button_h(
    ui: &mut Ui,
    pal: &Palette,
    tone: Tone,
    text: &str,
    enabled: bool,
    min_width: f32,
    height: f32,
) -> Response {
    let (fill, hover, active, fg, border) = match tone {
        Tone::Primary => (pal.accent, pal.accent_hover, pal.accent_active, pal.on_accent, None),
        Tone::Danger => (pal.danger, pal.danger_hover, pal.danger_active, Color32::WHITE, None),
        Tone::Secondary => (pal.surface_hover, pal.surface_active, pal.border, pal.text, Some(pal.border)),
    };
    let fg = if enabled { fg } else { fg.gamma_multiply(0.55) };
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font_bold(14.0), fg);
    let size = vec2((galley.size().x + 36.0).max(min_width), height);
    let (rect, response) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    if ui.is_rect_visible(rect) {
        let color = if !enabled {
            fill.gamma_multiply(0.5)
        } else if response.is_pointer_button_down_on() {
            active
        } else if response.hovered() {
            hover
        } else {
            fill
        };
        let radius = CornerRadius::same(10);
        ui.painter().rect_filled(rect, radius, color);
        if let Some(border) = border {
            ui.painter().rect_stroke(rect, radius, Stroke::new(1.0, border), StrokeKind::Inside);
        }
        ui.painter().galley(rect.center() - galley.size() / 2.0, galley, fg);
    }
    if enabled { response.on_hover_cursor(CursorIcon::PointingHand) } else { response }
}

/// Giới hạn bề rộng nội dung ở `max`, nhưng không vượt chỗ đang có: `Ui::set_max_width` đặt cứng bề rộng, kể cả khi lớn
/// hơn chỗ trống, làm nội dung tràn ra ngoài cửa sổ hẹp.
pub fn cap_width(ui: &mut Ui, max: f32) {
    let width = ui.available_width().min(max);
    ui.set_max_width(width);
}

/// Thẻ nội dung: nền, viền và góc bo của bảng màu, rộng hết chỗ trống.
pub fn card<R>(ui: &mut Ui, pal: &Palette, add: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new()
        .fill(pal.surface)
        .stroke(Stroke::new(1.0, pal.border))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::same(20))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// Viên thuốc nhỏ (nhãn giá, trạng thái).
pub fn pill(ui: &mut Ui, text: &str, fg: Color32, bg: Color32) -> Response {
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font_bold(12.5), fg);
    let size = galley.size() + vec2(22.0, 9.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same((size.y / 2.0) as u8), bg);
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, fg);
    response
}

/// Đồng tiền nhỏ (Gold/Xu): đĩa tròn có vòng trong. Tự vẽ vì font không có biểu tượng 🪙.
pub fn coin_dot(ui: &mut Ui, color: Color32, diameter: f32) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(diameter, diameter), Sense::hover());
    let c = rect.center();
    ui.painter().circle_filled(c, diameter / 2.0, color);
    ui.painter().circle_stroke(c, diameter / 2.0 - 3.0, Stroke::new(1.2, Color32::from_black_alpha(70)));
    response
}

/// Vòng tròn có chữ cái đầu (ảnh đại diện).
pub fn avatar(ui: &mut Ui, pal: &Palette, letter: char, diameter: f32) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(diameter, diameter), Sense::hover());
    ui.painter().circle_filled(rect.center(), diameter / 2.0, pal.accent);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        letter.to_uppercase().to_string(),
        font_bold(diameter * 0.48),
        pal.on_accent,
    );
    response
}

/// Mục thanh bên: biểu tượng + tên; mục đang chọn có nền nhạt và vạch nhấn bên trái.
pub fn nav_item(
    ui: &mut Ui,
    pal: &Palette,
    icon: &str,
    label: &str,
    selected: bool,
    enabled: bool,
    height: f32,
) -> Response {
    let (rect, response) = ui
        .allocate_exact_size(vec2(ui.available_width(), height), if enabled { Sense::click() } else { Sense::hover() });
    if ui.is_rect_visible(rect) {
        let hovered = enabled && response.hovered();
        let bg = if selected {
            pal.accent_soft
        } else if hovered {
            pal.surface_hover
        } else {
            Color32::TRANSPARENT
        };
        ui.painter().rect_filled(rect, CornerRadius::same(10), bg);
        if selected {
            let bar = Rect::from_center_size(rect.left_center() + vec2(2.5, 0.0), vec2(4.0, 22.0));
            ui.painter().rect_filled(bar, CornerRadius::same(2), pal.accent);
        }
        let color = if !enabled {
            pal.text_dim.gamma_multiply(0.5)
        } else if selected {
            pal.accent
        } else {
            pal.text
        };
        ui.painter().text(rect.left_center() + vec2(24.0, 0.0), Align2::CENTER_CENTER, icon, font(18.0), color);
        ui.painter().text(
            rect.left_center() + vec2(46.0, 0.0),
            Align2::LEFT_CENTER,
            label,
            if selected { font_bold(14.5) } else { font(14.5) },
            color,
        );
    }
    if enabled { response.on_hover_cursor(CursorIcon::PointingHand) } else { response }
}

/// Nút biểu tượng vuông (đổi Sáng/Tối…).
pub fn icon_button(ui: &mut Ui, pal: &Palette, glyph: &str) -> Response {
    icon_button_sized(ui, pal, glyph, vec2(36.0, 34.0))
}

/// Như [`icon_button`] nhưng chọn được kích thước (nút − / + của ô chỉnh số).
pub fn icon_button_sized(ui: &mut Ui, pal: &Palette, glyph: &str, size: Vec2) -> Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        let bg = if response.is_pointer_button_down_on() {
            pal.surface_active
        } else if response.hovered() {
            pal.surface_hover
        } else {
            pal.input_bg
        };
        ui.painter().rect_filled(rect, CornerRadius::same(9), bg);
        ui.painter().rect_stroke(rect, CornerRadius::same(9), Stroke::new(1.0, pal.border), StrokeKind::Inside);
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, glyph, font(16.0), pal.text);
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Nút chọn một trong nhiều mục (ngôn ngữ, giao diện). Trả về mục vừa được bấm (nếu khác mục hiện tại).
pub fn segmented<T: Copy + PartialEq>(
    ui: &mut Ui,
    pal: &Palette,
    salt: &str,
    items: &[(T, String)],
    current: T,
    width: f32,
) -> Option<T> {
    let height = 34.0;
    let pad = 3.0;
    // Các ô bằng nhau và phải đủ chỗ cho nhãn dài nhất (bản EN/CN dài hơn bản VI): nới rộng nếu `width` chưa đủ.
    let widest = items
        .iter()
        .map(|(_, label)| ui.painter().layout_no_wrap(label.clone(), font_bold(13.0), Color32::PLACEHOLDER).size().x)
        .fold(0.0_f32, f32::max);
    let width = width.max((widest + 24.0) * items.len().max(1) as f32 + pad * 2.0);
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(10), pal.input_bg);
    ui.painter().rect_stroke(rect, CornerRadius::same(10), Stroke::new(1.0, pal.border), StrokeKind::Inside);

    let seg_w = (rect.width() - pad * 2.0) / items.len().max(1) as f32;
    let base_id = ui.make_persistent_id(salt);
    let mut picked = None;
    for (i, (value, label)) in items.iter().enumerate() {
        let seg = Rect::from_min_size(rect.min + vec2(pad + seg_w * i as f32, pad), vec2(seg_w, height - pad * 2.0));
        let response = ui.interact(seg, base_id.with(i), Sense::click());
        let selected = *value == current;
        let bg = if selected {
            pal.accent
        } else if response.hovered() {
            pal.surface_hover
        } else {
            Color32::TRANSPARENT
        };
        ui.painter().rect_filled(seg, CornerRadius::same(8), bg);
        let fg = if selected { pal.on_accent } else { pal.text };
        ui.painter().text(
            seg.center(),
            Align2::CENTER_CENTER,
            label,
            if selected { font_bold(13.0) } else { font(13.0) },
            fg,
        );
        if response.clicked() && !selected {
            picked = Some(*value);
        }
        response.on_hover_cursor(CursorIcon::PointingHand);
    }
    picked
}

/// Chữ phụ (màu nhạt, nhỏ).
pub fn dim(text: &str, pal: &Palette) -> RichText {
    RichText::new(text).color(pal.text_dim).size(13.0)
}

/// Chữ tiêu đề trong thẻ.
pub fn title(text: &str, size: f32) -> RichText {
    RichText::new(text).font(font_bold(size))
}

/// Cắt chuỗi ở `max` ký tự và thêm "…" (hiển thị email dài).
pub fn ellipsize(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let head: String = s.chars().take(max.saturating_sub(1)).collect();
    format!("{head}…")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ellipsize_counts_chars_not_bytes() {
        assert_eq!(ellipsize("abc", 5), "abc");
        assert_eq!(ellipsize("abcdef", 4), "abc…");
        assert_eq!(ellipsize("Việt Nam đẹp lắm", 6), "Việt …");
        assert_eq!(ellipsize("", 3), "");
    }

    /// Chạy một khung hình rỗng với màn hình rộng `width` và trả về kết quả của `add`.
    fn in_ui<R>(width: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
        let ctx = eframe::egui::Context::default();
        crate::theme::setup(&ctx);
        let screen = Rect::from_min_size(eframe::egui::pos2(0.0, 0.0), vec2(width, 300.0));
        let mut add = Some(add);
        let mut result = None;
        let out = ctx.run_ui(eframe::egui::RawInput { screen_rect: Some(screen), ..Default::default() }, |ui| {
            result = add.take().map(|add| add(ui));
        });
        out.drop_without_applying_deltas();
        result.expect("khung hình đã chạy")
    }

    #[test]
    fn cap_width_never_exceeds_the_room_available() {
        // Chỗ trống hẹp hơn mức trần: giữ nguyên chỗ trống (bản cũ đặt cứng 820 và làm nội dung tràn ra ngoài).
        let narrow = in_ui(600.0, |ui| {
            cap_width(ui, 820.0);
            ui.available_width()
        });
        assert!((narrow - 600.0).abs() < 1.0, "{narrow}");
        // Chỗ trống rộng hơn mức trần: bị chặn ở mức trần.
        let wide = in_ui(1400.0, |ui| {
            cap_width(ui, 820.0);
            ui.available_width()
        });
        assert!((wide - 820.0).abs() < 1.0, "{wide}");
    }

    #[test]
    fn segmented_widens_to_fit_its_longest_label() {
        let pal = Palette::of(peamark_core::config::Theme::Dark);
        let items = vec![(0u8, "Smart Combine".to_string()), (1, "Sequential".to_string())];
        let fitted = in_ui(800.0, |ui| {
            segmented(ui, &pal, "fit", &items, 0, 100.0);
            ui.min_rect().width()
        });
        assert!(fitted > 200.0, "nhãn dài hơn nửa bề rộng yêu cầu thì nút phải nới ra: {fitted}");
        // Đủ rộng sẵn thì giữ đúng bề rộng yêu cầu.
        let roomy = in_ui(800.0, |ui| {
            segmented(ui, &pal, "roomy", &items, 0, 400.0);
            ui.min_rect().width()
        });
        assert!((roomy - 400.0).abs() < 1.0, "{roomy}");
    }
}
