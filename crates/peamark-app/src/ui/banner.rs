//! Vẽ banner thông báo: nền màu hoặc ảnh, chữ chạy/nháy/gõ/đổi màu theo `peamark_core::banner`.

use eframe::egui::{
    self, Color32, CornerRadius, CursorIcon, Rect, Response, Sense, TextureHandle, Ui, Vec2, load::SizedTexture, pos2,
    vec2,
};
use peamark_core::banner::{self, Current, Style};

use crate::theme::font_bold;

/// Chiều cao banner.
pub const HEIGHT: f32 = 38.0;

const DEFAULT_BG: Color32 = Color32::from_rgb(0x2C, 0x3E, 0x50);

/// Màu kiểu Tk: `#rgb`, `#rrggbb`, `#rrrgggbbb`, `#rrrrggggbbbb` và vài tên màu thông dụng.
pub fn parse_color(s: &str) -> Option<Color32> {
    let s = s.trim();
    if let Some(hex) = s.strip_prefix('#') {
        if hex.is_empty() || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let per = match hex.len() {
            3 => 1,
            6 => 2,
            9 => 3,
            12 => 4,
            _ => return None,
        };
        // Mỗi kênh lấy byte cao: với 1 chữ số thì nhân 17 (0xF -> 0xFF).
        let channel = |i: usize| -> Option<u8> {
            let digits = &hex[i * per..(i + 1) * per];
            let v = u32::from_str_radix(digits, 16).ok()?;
            Some(match per {
                1 => (v * 17) as u8,
                2 => v as u8,
                3 => (v >> 4) as u8,
                _ => (v >> 8) as u8,
            })
        };
        return Some(Color32::from_rgb(channel(0)?, channel(1)?, channel(2)?));
    }
    let named = match s.to_ascii_lowercase().as_str() {
        "white" => (255, 255, 255),
        "black" => (0, 0, 0),
        "red" => (255, 0, 0),
        "green" => (0, 255, 0),
        "blue" => (0, 0, 255),
        "yellow" => (255, 255, 0),
        "orange" => (255, 165, 0),
        "gray" | "grey" => (190, 190, 190),
        "purple" => (160, 32, 240),
        "cyan" => (0, 255, 255),
        "magenta" => (255, 0, 255),
        "pink" => (255, 192, 203),
        "brown" => (165, 42, 42),
        "navy" => (0, 0, 128),
        "gold" => (255, 215, 0),
        _ => return None,
    };
    Some(Color32::from_rgb(named.0, named.1, named.2))
}

/// Phần ảnh hiển thị (toạ độ UV) để ảnh phủ kín khung và cắt đều hai bên (`ImageOps.fit` của Python).
pub fn cover_uv(image: Vec2, frame: Vec2) -> Rect {
    if image.x <= 0.0 || image.y <= 0.0 || frame.x <= 0.0 || frame.y <= 0.0 {
        return Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    }
    let scale = (frame.x / image.x).max(frame.y / image.y);
    let u = (frame.x / scale / image.x).min(1.0);
    let v = (frame.y / scale / image.y).min(1.0);
    Rect::from_min_max(pos2((1.0 - u) / 2.0, (1.0 - v) / 2.0), pos2((1.0 + u) / 2.0, (1.0 + v) / 2.0))
}

/// Khoảng chờ để vẽ lại cho kiểu hiệu ứng này (giây); `None` = đứng yên, chỉ vẽ lại khi đổi thông báo.
pub fn repaint_interval(style: Style) -> Option<f64> {
    match style {
        Style::Marquee => Some(1.0 / 30.0),
        Style::Flash | Style::Typewriter | Style::Pulse => Some(0.05),
        Style::Static => None,
    }
}

/// Vẽ banner. Trả về phản hồi để người gọi xử lý bấm (mở liên kết).
pub fn show(ui: &mut Ui, cur: &Current<'_>, texture: Option<&TextureHandle>) -> Response {
    let n = cur.notification;
    let style = Style::parse(&n.style);
    let bg = parse_color(&n.bg_color).unwrap_or(DEFAULT_BG);
    let fg = parse_color(&n.text_color).unwrap_or(Color32::WHITE);
    let clickable = !n.link.is_empty();

    let (rect, response) = ui.allocate_exact_size(
        vec2(ui.available_width(), HEIGHT),
        if clickable { Sense::click() } else { Sense::hover() },
    );
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let radius = CornerRadius::same(10);
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, radius, bg);

    // Kiểu `flash` ở pha ẩn: bản Python ẩn cả nhãn (gồm ảnh nền), chỉ còn màu nền của khung.
    let hidden = style == Style::Flash && !banner::flash_visible(cur.elapsed);
    if hidden {
        return finish(response, clickable);
    }

    if let Some(tex) = texture {
        let uv = cover_uv(tex.size_vec2(), rect.size());
        egui::Image::from_texture(SizedTexture::new(tex.id(), tex.size_vec2()))
            .uv(uv)
            .corner_radius(radius)
            .paint_at(ui, rect);
    }

    let font = font_bold(15.0);
    match style {
        Style::Marquee => {
            let galley = painter.layout_no_wrap(n.text.clone(), font, fg);
            let x = banner::marquee_x(cur.elapsed, galley.size().x as f64, rect.width() as f64) as f32;
            painter.galley(pos2(rect.left() + x, rect.center().y - galley.size().y / 2.0), galley, fg);
        }
        Style::Typewriter => {
            let count = banner::typewriter_len(n.text.chars().count(), cur.elapsed);
            let shown: String = n.text.chars().take(count).collect();
            centered_text(&painter, rect, shown, font, fg);
        }
        Style::Pulse => {
            let color = parse_color(banner::pulse_color(&n.text_color, cur.elapsed)).unwrap_or(fg);
            centered_text(&painter, rect, n.text.clone(), font, color);
        }
        Style::Flash | Style::Static => centered_text(&painter, rect, n.text.clone(), font, fg),
    }
    finish(response, clickable)
}

fn centered_text(painter: &egui::Painter, rect: Rect, text: String, font: egui::FontId, color: Color32) {
    if text.is_empty() {
        return;
    }
    let galley = painter.layout_no_wrap(text, font, color);
    painter.galley(rect.center() - galley.size() / 2.0, galley, color);
}

fn finish(response: Response, clickable: bool) -> Response {
    if clickable { response.on_hover_cursor(CursorIcon::PointingHand) } else { response }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_tk_hex_colors() {
        assert_eq!(parse_color("#ff4757"), Some(Color32::from_rgb(0xFF, 0x47, 0x57)));
        assert_eq!(parse_color("  #FFF "), Some(Color32::from_rgb(255, 255, 255)));
        assert_eq!(parse_color("#f80"), Some(Color32::from_rgb(0xFF, 0x88, 0x00)));
        assert_eq!(parse_color("#fff000aaa"), Some(Color32::from_rgb(0xFF, 0x00, 0xAA)));
        assert_eq!(parse_color("#ffff00008888"), Some(Color32::from_rgb(0xFF, 0x00, 0x88)));
        assert_eq!(parse_color("Red"), Some(Color32::from_rgb(255, 0, 0)));
    }

    #[test]
    fn rejects_bad_colors() {
        assert_eq!(parse_color(""), None);
        assert_eq!(parse_color("#"), None);
        assert_eq!(parse_color("#12"), None);
        assert_eq!(parse_color("#12345"), None);
        assert_eq!(parse_color("#gggggg"), None);
        assert_eq!(parse_color("not-a-color"), None);
    }

    #[test]
    fn cover_uv_crops_the_long_side_evenly() {
        // Ảnh 1000x100 vào khung 500x50 (cùng tỉ lệ): lấy cả ảnh.
        let uv = cover_uv(vec2(1000.0, 100.0), vec2(500.0, 50.0));
        assert_eq!((uv.min, uv.max), (pos2(0.0, 0.0), pos2(1.0, 1.0)));
        // Ảnh vuông vào khung dẹt 400x40: lấy dải giữa chiều cao (10%).
        let uv = cover_uv(vec2(100.0, 100.0), vec2(400.0, 40.0));
        assert!((uv.min.x - 0.0).abs() < 1e-6 && (uv.max.x - 1.0).abs() < 1e-6);
        assert!((uv.min.y - 0.45).abs() < 1e-6 && (uv.max.y - 0.55).abs() < 1e-6);
        // Ảnh rất dẹt vào khung vuông: lấy dải giữa chiều rộng.
        let uv = cover_uv(vec2(400.0, 40.0), vec2(40.0, 40.0));
        assert!((uv.min.x - 0.45).abs() < 1e-6 && (uv.max.x - 0.55).abs() < 1e-6);
        assert!((uv.min.y - 0.0).abs() < 1e-6 && (uv.max.y - 1.0).abs() < 1e-6);
        // Kích thước hỏng thì lấy cả ảnh, không chia cho 0.
        let uv = cover_uv(vec2(0.0, 0.0), vec2(10.0, 10.0));
        assert_eq!((uv.min, uv.max), (pos2(0.0, 0.0), pos2(1.0, 1.0)));
    }

    #[test]
    fn static_banners_need_no_animation_frames() {
        assert_eq!(repaint_interval(Style::Static), None);
        assert!(repaint_interval(Style::Marquee).is_some());
    }
}
