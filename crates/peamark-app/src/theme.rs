//! Giao diện: font Be Vietnam Pro, bảng màu Tối/Sáng, cỡ chữ và khoảng cách.
//!
//! Font đi kèm egui thiếu nhiều chữ Việt có dấu dựng sẵn (ạ, ợ, ế, ệ, ố, ụ…), nên Be Vietnam Pro (OFL 1.1) được nhúng
//! vào file .exe và đặt đầu danh sách font. Ký tự ngoài bảng (biểu tượng, chữ Hán) rơi xuống font mặc định của egui rồi
//! tới font hệ thống do eframe tìm theo yêu cầu.

use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, SystemTheme, TextStyle,
    Visuals, vec2,
};
use peamark_core::config::Theme;

const FONT_REGULAR: &[u8] = include_bytes!("../assets/fonts/BeVietnamPro-Regular.ttf");
const FONT_SEMIBOLD: &[u8] = include_bytes!("../assets/fonts/BeVietnamPro-SemiBold.ttf");

/// Họ font đậm (Be Vietnam Pro SemiBold) cho tiêu đề và nút.
pub fn bold_family() -> FontFamily {
    FontFamily::Name("bold".into())
}

pub fn font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn font_bold(size: f32) -> FontId {
    FontId::new(size, bold_family())
}

/// Bảng màu của app. Mọi màu tự vẽ đều lấy từ đây để Tối/Sáng đồng nhất.
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub dark: bool,
    /// Nền cửa sổ (vùng nội dung).
    pub bg: Color32,
    /// Nền thanh bên.
    pub panel: Color32,
    /// Nền thẻ (card).
    pub surface: Color32,
    pub surface_hover: Color32,
    pub surface_active: Color32,
    pub border: Color32,
    pub input_bg: Color32,
    pub text: Color32,
    pub text_dim: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_active: Color32,
    /// Nền nhạt cùng tông với màu nhấn (mục đang chọn).
    pub accent_soft: Color32,
    pub on_accent: Color32,
    pub danger: Color32,
    pub danger_hover: Color32,
    pub danger_active: Color32,
    pub success: Color32,
    pub warning: Color32,
    pub gold: Color32,
    pub coin: Color32,
}

impl Palette {
    pub fn of(theme: Theme) -> Palette {
        match theme {
            Theme::Dark => Palette {
                dark: true,
                bg: Color32::from_rgb(0x10, 0x12, 0x16),
                panel: Color32::from_rgb(0x17, 0x1A, 0x20),
                surface: Color32::from_rgb(0x1E, 0x22, 0x2A),
                surface_hover: Color32::from_rgb(0x27, 0x2C, 0x36),
                surface_active: Color32::from_rgb(0x30, 0x36, 0x42),
                border: Color32::from_rgb(0x2B, 0x30, 0x3A),
                input_bg: Color32::from_rgb(0x13, 0x16, 0x1B),
                text: Color32::from_rgb(0xE6, 0xE9, 0xEF),
                text_dim: Color32::from_rgb(0x90, 0x99, 0xA8),
                accent: Color32::from_rgb(0x4F, 0x8B, 0xFF),
                accent_hover: Color32::from_rgb(0x6B, 0x9D, 0xFF),
                accent_active: Color32::from_rgb(0x3E, 0x78, 0xE6),
                accent_soft: Color32::from_rgb(0x1F, 0x2E, 0x4D),
                on_accent: Color32::WHITE,
                danger: Color32::from_rgb(0xD8, 0x45, 0x4B),
                danger_hover: Color32::from_rgb(0xE8, 0x5C, 0x62),
                danger_active: Color32::from_rgb(0xBA, 0x37, 0x3D),
                success: Color32::from_rgb(0x3D, 0xD6, 0x8C),
                warning: Color32::from_rgb(0xF5, 0xA5, 0x24),
                gold: Color32::from_rgb(0xFF, 0xD2, 0x4A),
                coin: Color32::from_rgb(0xC9, 0xD1, 0xDC),
            },
            Theme::Light => Palette {
                dark: false,
                bg: Color32::from_rgb(0xF2, 0xF4, 0xF8),
                panel: Color32::from_rgb(0xFF, 0xFF, 0xFF),
                surface: Color32::from_rgb(0xFF, 0xFF, 0xFF),
                surface_hover: Color32::from_rgb(0xED, 0xF0, 0xF5),
                surface_active: Color32::from_rgb(0xE2, 0xE7, 0xEF),
                border: Color32::from_rgb(0xDC, 0xE1, 0xEA),
                input_bg: Color32::from_rgb(0xF7, 0xF8, 0xFB),
                text: Color32::from_rgb(0x1A, 0x1D, 0x24),
                text_dim: Color32::from_rgb(0x5C, 0x66, 0x77),
                accent: Color32::from_rgb(0x25, 0x63, 0xEB),
                accent_hover: Color32::from_rgb(0x3B, 0x76, 0xF0),
                accent_active: Color32::from_rgb(0x1D, 0x54, 0xCC),
                accent_soft: Color32::from_rgb(0xE3, 0xEC, 0xFD),
                on_accent: Color32::WHITE,
                danger: Color32::from_rgb(0xD9, 0x30, 0x36),
                danger_hover: Color32::from_rgb(0xE5, 0x48, 0x4D),
                danger_active: Color32::from_rgb(0xB8, 0x25, 0x2B),
                success: Color32::from_rgb(0x1F, 0x9D, 0x63),
                warning: Color32::from_rgb(0xC7, 0x77, 0x00),
                gold: Color32::from_rgb(0xB8, 0x86, 0x0B),
                coin: Color32::from_rgb(0x5B, 0x64, 0x72),
            },
        }
    }
}

fn visuals(p: &Palette) -> Visuals {
    let mut v = if p.dark { Visuals::dark() } else { Visuals::light() };
    let radius = CornerRadius::same(8);

    v.panel_fill = p.bg;
    v.window_fill = p.surface;
    v.window_stroke = Stroke::new(1.0, p.border);
    v.window_corner_radius = CornerRadius::same(14);
    v.menu_corner_radius = CornerRadius::same(10);
    v.extreme_bg_color = p.input_bg; // nền ô nhập
    v.faint_bg_color = p.surface_hover;
    v.hyperlink_color = p.accent;
    v.warn_fg_color = p.warning;
    v.error_fg_color = p.danger;
    v.selection.bg_fill = p.accent.gamma_multiply(0.45);
    v.selection.stroke = Stroke::new(1.0, p.accent);

    v.widgets.noninteractive.bg_fill = p.surface;
    v.widgets.noninteractive.weak_bg_fill = p.surface;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
    v.widgets.noninteractive.corner_radius = radius;

    v.widgets.inactive.bg_fill = p.surface_hover;
    v.widgets.inactive.weak_bg_fill = p.surface_hover;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, p.border);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, p.text);
    v.widgets.inactive.corner_radius = radius;

    v.widgets.hovered.bg_fill = p.surface_active;
    v.widgets.hovered.weak_bg_fill = p.surface_active;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, p.accent);
    v.widgets.hovered.fg_stroke = Stroke::new(1.5, p.text);
    v.widgets.hovered.corner_radius = radius;
    v.widgets.hovered.expansion = 0.0;

    v.widgets.active.bg_fill = p.surface_active;
    v.widgets.active.weak_bg_fill = p.surface_active;
    v.widgets.active.bg_stroke = Stroke::new(1.0, p.accent_active);
    v.widgets.active.fg_stroke = Stroke::new(1.5, p.text);
    v.widgets.active.corner_radius = radius;
    v.widgets.active.expansion = 0.0;

    v.widgets.open.bg_fill = p.surface_hover;
    v.widgets.open.weak_bg_fill = p.surface_hover;
    v.widgets.open.bg_stroke = Stroke::new(1.0, p.border);
    v.widgets.open.fg_stroke = Stroke::new(1.0, p.text);
    v.widgets.open.corner_radius = radius;
    v
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert("BeVietnamPro-Regular".to_owned(), Arc::new(FontData::from_static(FONT_REGULAR)));
    fonts.font_data.insert("BeVietnamPro-SemiBold".to_owned(), Arc::new(FontData::from_static(FONT_SEMIBOLD)));

    // Họ thường: Be Vietnam Pro đứng đầu, các font mặc định của egui (biểu tượng, emoji đơn sắc) làm dự phòng.
    let proportional = fonts.families.entry(FontFamily::Proportional).or_default();
    proportional.insert(0, "BeVietnamPro-Regular".to_owned());
    // Hack (egui đã nhúng sẵn cho họ đơn cách) bổ sung mũi tên "→" và ký hiệu toán học mà các font còn lại không có.
    if !proportional.iter().any(|name| name == "Hack") {
        proportional.push("Hack".to_owned());
    }
    let fallbacks: Vec<String> = proportional.iter().skip(1).cloned().collect();

    // Họ đậm: SemiBold đứng đầu rồi tới cùng dự phòng như họ thường.
    let mut bold = vec!["BeVietnamPro-SemiBold".to_owned(), "BeVietnamPro-Regular".to_owned()];
    bold.extend(fallbacks);
    fonts.families.insert(bold_family(), bold);

    ctx.set_fonts(fonts);
}

fn install_styles(ctx: &egui::Context) {
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Small, font(12.0)),
            (TextStyle::Body, font(14.0)),
            (TextStyle::Button, font_bold(14.0)),
            (TextStyle::Heading, font_bold(22.0)),
            (TextStyle::Monospace, FontId::new(13.0, FontFamily::Monospace)),
        ]
        .into();
        style.spacing.item_spacing = vec2(10.0, 8.0);
        style.spacing.button_padding = vec2(14.0, 7.0);
        style.spacing.interact_size = vec2(36.0, 32.0);
        style.spacing.icon_width = 18.0;
        style.spacing.icon_width_inner = 10.0;
        style.spacing.combo_width = 120.0;
        style.interaction.tooltip_delay = 0.35;
    });
}

/// Cài font, kiểu chữ và cả hai bộ màu (Tối/Sáng). Gọi một lần lúc khởi động.
pub fn setup(ctx: &egui::Context) {
    install_fonts(ctx);
    install_styles(ctx);
    ctx.set_visuals_of(egui::Theme::Dark, visuals(&Palette::of(Theme::Dark)));
    ctx.set_visuals_of(egui::Theme::Light, visuals(&Palette::of(Theme::Light)));
}

/// Chuyển sang Tối/Sáng, kể cả màu thanh tiêu đề của cửa sổ (Windows 10/11).
pub fn activate(ctx: &egui::Context, theme: Theme) {
    match theme {
        Theme::Dark => {
            ctx.set_theme(egui::Theme::Dark);
            ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(SystemTheme::Dark));
        }
        Theme::Light => {
            ctx.set_theme(egui::Theme::Light);
            ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(SystemTheme::Light));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palettes_differ_and_are_marked_correctly() {
        let (d, l) = (Palette::of(Theme::Dark), Palette::of(Theme::Light));
        assert!(d.dark && !l.dark);
        assert_ne!(d.bg, l.bg);
        assert_ne!(d.text, l.text);
        // Chữ phải đủ tương phản trên nền: dark chữ sáng nền tối, light ngược lại.
        let lum = |c: Color32| 0.2126 * c.r() as f32 + 0.7152 * c.g() as f32 + 0.0722 * c.b() as f32;
        assert!(lum(d.text) > lum(d.bg) + 120.0);
        assert!(lum(l.bg) > lum(l.text) + 120.0);
    }

    #[test]
    fn fonts_cover_vietnamese_letters_that_egui_defaults_lack() {
        // Các chữ có dấu dựng sẵn mà font mặc định của egui không có.
        let sample = "ạảấầậắặẹẻếềểễệịọỏốồổỗộớờởợụủứừửữựỵỷỹ ĐđƠơƯư";
        for (name, bytes) in [("Regular", FONT_REGULAR), ("SemiBold", FONT_SEMIBOLD)] {
            let face = ttf_cmap_has_all(bytes, sample);
            assert!(face, "Be Vietnam Pro {name} thiếu chữ Việt");
        }
    }

    /// Kiểm tra bảng cmap (định dạng 4 và 12) của file TTF có đủ các ký tự của `text`.
    fn ttf_cmap_has_all(data: &[u8], text: &str) -> bool {
        let be16 = |o: usize| u16::from_be_bytes([data[o], data[o + 1]]) as usize;
        let be32 = |o: usize| u32::from_be_bytes([data[o], data[o + 1], data[o + 2], data[o + 3]]) as usize;
        let num_tables = be16(4);
        let mut cmap = None;
        for i in 0..num_tables {
            let rec = 12 + i * 16;
            if &data[rec..rec + 4] == b"cmap" {
                cmap = Some(be32(rec + 8));
            }
        }
        let cmap = cmap.expect("cmap table");
        let n = be16(cmap + 2);
        let mut subtables = Vec::new();
        for i in 0..n {
            subtables.push(cmap + be32(cmap + 4 + i * 8 + 4));
        }
        let has = |c: u32| -> bool {
            subtables.iter().any(|&st| match be16(st) {
                4 => {
                    let segx2 = be16(st + 6);
                    let ends = st + 14;
                    let starts = ends + segx2 + 2;
                    let deltas = starts + segx2;
                    let ranges = deltas + segx2;
                    (0..segx2 / 2).any(|s| {
                        let (end, start) = (be16(ends + s * 2) as u32, be16(starts + s * 2) as u32);
                        if c < start || c > end {
                            return false;
                        }
                        let ro = be16(ranges + s * 2);
                        if ro == 0 {
                            return true; // glyph = (c + delta) mod 65536, luôn có nghĩa với đoạn hợp lệ
                        }
                        let gi = be16(ranges + s * 2 + ro + 2 * (c - start) as usize);
                        gi != 0
                    })
                }
                12 => {
                    let groups = be32(st + 12);
                    (0..groups).any(|g| {
                        let o = st + 16 + g * 12;
                        (be32(o) as u32..=be32(o + 4) as u32).contains(&c)
                    })
                }
                _ => false,
            })
        };
        text.chars().all(|c| has(c as u32))
    }
}
