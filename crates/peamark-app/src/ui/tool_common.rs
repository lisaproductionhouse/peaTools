//! Thành phần dùng chung của các trang công cụ: hàng đường dẫn, hàng chọn đuôi file, ô log, thanh tiến trình, nút có gợi ý.

use eframe::egui::{
    Align, AsIdSalt, Checkbox, CornerRadius, Frame, Label, Layout, Margin, ProgressBar, Rect, Response, RichText,
    ScrollArea, Sense, Spinner, Stroke, StrokeKind, TextEdit, Ui, pos2, vec2,
};
use peamark_core::{
    i18n::{Lang, tooltip, tr},
    tools::transfer::QUICK_EXTS,
};

use super::widgets::{dim, icon_button};
use crate::{
    theme::{Palette, font, font_bold},
    tools::{LogBox, LogKind, LogLine, filter::ExtPick},
};

/// Log ngắn hơn mức này thì vẽ từng dòng tự xuống hàng (đọc và chép được nguyên đường dẫn dài). Dài hơn thì chỉ vẽ các
/// dòng đang nhìn thấy, mỗi dòng một hàng và cắt bớt phần thừa (Dọn dẹp có thể ra hàng nghìn dòng).
const WRAP_LIMIT: usize = 300;
/// Dòng dài hơn chừng này ký tự thì hiện nguyên dòng khi rê chuột (chỉ ở chế độ cắt bớt).
const TOOLTIP_CHARS: usize = 90;
const LOG_FONT_SIZE: f32 = 13.0;

/// Gắn gợi ý khi rê chuột nếu có nội dung (khoá thiếu thì `tooltip` trả chuỗi rỗng).
pub fn with_tip(response: Response, tip: &str) -> Response {
    if tip.is_empty() { response } else { response.on_hover_text(tip) }
}

/// Nhãn nhóm: chữ nhỏ, đậm, màu nhạt.
pub fn caption(ui: &mut Ui, pal: &Palette, text: &str) {
    ui.add(Label::new(RichText::new(text).font(font_bold(12.5)).color(pal.text_dim)));
}

/// Nhãn nhóm có gợi ý khi rê chuột vào chữ.
pub fn caption_tip(ui: &mut Ui, pal: &Palette, text: &str, tip: &str) {
    let label = Label::new(RichText::new(text).font(font_bold(12.5)).color(pal.text_dim)).sense(Sense::hover());
    with_tip(ui.add(label), tip);
}

/// Hàng đường dẫn: ô nhập kéo giãn hết chỗ rồi nút 📁; `extra` vẽ thêm nút ở bên phải (vd. "+" và "×").
/// Trả về `true` khi bấm nút chọn thư mục.
pub fn path_row(
    ui: &mut Ui,
    pal: &Palette,
    salt: impl AsIdSalt,
    text: &mut String,
    enabled: bool,
    browse_tip: &str,
    extra: impl FnOnce(&mut Ui),
) -> bool {
    path_row_hint(ui, pal, salt, text, enabled, browse_tip, "", extra)
}

/// Như [`path_row`] nhưng ô nhập có chữ gợi ý mờ khi còn trống.
#[allow(clippy::too_many_arguments)]
pub fn path_row_hint(
    ui: &mut Ui,
    pal: &Palette,
    salt: impl AsIdSalt,
    text: &mut String,
    enabled: bool,
    browse_tip: &str,
    hint: &str,
    extra: impl FnOnce(&mut Ui),
) -> bool {
    let mut browse = false;
    ui.horizontal(|ui| {
        // Vẽ từ phải sang trái: nút phụ, nút 📁, rồi ô nhập lấy hết phần còn lại.
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            extra(ui);
            ui.add_enabled_ui(enabled, |ui| {
                if icon_button(ui, pal, "📁").on_hover_text(browse_tip).clicked() {
                    browse = true;
                }
            });
            ui.add_enabled(
                enabled,
                TextEdit::singleline(text)
                    .id_salt(salt)
                    .hint_text(hint)
                    .desired_width(f32::INFINITY)
                    .margin(Margin::symmetric(12, 9)),
            );
        });
    });
    browse
}

/// Ô nhập một dòng có độ rộng cố định (hạn mức, tên file bắt đầu, đuôi file tuỳ chọn).
pub fn small_edit(
    ui: &mut Ui,
    salt: impl AsIdSalt,
    text: &mut String,
    width: f32,
    hint: &str,
    enabled: bool,
) -> Response {
    ui.add_enabled(
        enabled,
        TextEdit::singleline(text).id_salt(salt).hint_text(hint).desired_width(width).margin(Margin::symmetric(10, 7)),
    )
}

/// Chiều rộng ô nhập "Đuôi khác" của [`ext_row`]: đủ cho chữ gợi ý (`vd: cr2, mov, .txt`) và để cả hàng, từ "Tất cả" tới ô này,
/// nằm trên một dòng ở cửa sổ mặc định (1120×740).
const CUSTOM_EXTS_WIDTH: f32 = 160.0;

/// Hàng chọn đuôi file dùng chung của hai tab Lọc file và Tạo list (nên hai tab trông và hoạt động giống hệt nhau): ô "Tất
/// cả" (không phân biệt đuôi), các ô tick `QUICK_EXTS`, rồi ô nhập "Đuôi khác". Bật "Tất cả" thì các ô đứng sau nó bị khoá vì
/// không còn tác dụng (giữ nguyên lựa chọn để bật lại khi bỏ chọn "Tất cả"). Cả hàng bị khoá khi `enabled` là `false` (đang
/// có việc chạy). `salt` là muối Id của ô nhập; `all_tip` là gợi ý của ô "Tất cả", do từng tab nói theo thư mục của mình.
pub fn ext_row(
    ui: &mut Ui,
    pal: &Palette,
    lang: Lang,
    salt: &'static str,
    pick: &mut ExtPick,
    all_tip: &str,
    enabled: bool,
) {
    ui.horizontal_wrapped(|ui| {
        if !enabled {
            ui.disable();
        }
        let all = ui.add(Checkbox::new(&mut pick.all, tr(lang, "chk_all_exts")));
        with_tip(all, all_tip);
        if pick.all {
            ui.disable();
        }
        ui.add_space(8.0);
        for (tick, ext) in pick.ticks.iter_mut().zip(QUICK_EXTS) {
            ui.add(Checkbox::new(tick, ext));
        }
        ui.add_space(8.0);
        let tip = tooltip(lang, "tt_custom_exts");
        let label = ui.add(Label::new(dim(tr(lang, "lbl_custom_exts"), pal)).sense(Sense::hover()));
        with_tip(label, tip);
        let edit = small_edit(ui, salt, &mut pick.custom, CUSTOM_EXTS_WIDTH, tr(lang, "ph_custom_exts"), true);
        with_tip(edit, tip);
    });
}

/// "Đang xử lý..." kèm vòng quay, hiện cạnh các nút khi công cụ đang chạy việc nền.
pub fn busy_indicator(ui: &mut Ui, pal: &Palette, text: &str) {
    ui.add(Spinner::new().size(18.0));
    ui.add(Label::new(dim(text, pal)));
}

/// Chiều cao ô log theo chiều cao cửa sổ: `reserved` là phần các thành phần khác của trang chiếm.
pub fn log_height(ui: &Ui, reserved: f32) -> f32 {
    (ui.ctx().content_rect().height() - reserved).clamp(150.0, 720.0)
}

/// Khoảng chừa lại dưới ô log khi nó được kéo giãn tới đáy vùng nhìn thấy của trang.
const LOG_BOTTOM_GAP: f32 = 18.0;

/// Chiều cao ô log để nó vừa chạm đáy vùng nhìn thấy của trang, tính từ chỗ ô sắp được vẽ (nên tự co lại khi phía trên
/// thêm hàng, như thanh chạy). Chiều cao các thành phần phía trên đo từ đỉnh nội dung nên không đổi khi người dùng cuộn
/// trang. Cửa sổ quá thấp thì giữ chiều cao tối thiểu và trang cuộn được.
pub fn log_fill_height(ui: &Ui) -> f32 {
    let above = ui.cursor().top() - ui.min_rect().top();
    (ui.clip_rect().height() - above - LOG_BOTTOM_GAP).clamp(150.0, 720.0)
}

fn styled(line: &LogLine, pal: &Palette, uniform: bool) -> RichText {
    let text = RichText::new(line.text.as_str());
    // Ở chế độ cắt bớt mọi dòng phải cao bằng nhau (cuộn ảo tính vị trí theo chiều cao một hàng), nên chỉ đổi đậm/nhạt.
    let size = |bigger: f32| if uniform { LOG_FONT_SIZE } else { bigger };
    match line.kind {
        LogKind::Plain => text.font(font(LOG_FONT_SIZE)).color(pal.text),
        LogKind::Header => text.font(font_bold(size(14.0))).color(pal.accent),
        LogKind::Hint => text.font(font(LOG_FONT_SIZE)).color(pal.text_dim).italics(),
        LogKind::Total => text.font(font_bold(size(14.5))).color(pal.success),
        LogKind::Success => text.font(font(LOG_FONT_SIZE)).color(pal.success),
        LogKind::Warning => text.font(font(LOG_FONT_SIZE)).color(pal.warning),
        LogKind::Error => text.font(font(LOG_FONT_SIZE)).color(pal.danger),
    }
}

/// Ô log (`CTkTextbox` của bản Python): chỉ đọc, chọn và chép được chữ, mỗi kiểu dòng một màu.
///
/// Mỗi lần log mới bắt đầu là một vùng cuộn mới (theo `generation`): `follow_end` = đứng ở cuối (Dung lượng, nơi dòng
/// TỔNG nằm cuối), ngược lại đứng ở đầu (Dọn dẹp, nơi dòng "Tìm thấy N file" nằm đầu).
pub fn log_view(ui: &mut Ui, pal: &Palette, salt: &'static str, log: &LogBox, height: f32, follow_end: bool) {
    Frame::new()
        .fill(pal.input_bg)
        .stroke(Stroke::new(1.0, pal.border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 2.0;
            let area = ScrollArea::vertical()
                .id_salt((salt, log.generation()))
                .auto_shrink([false, false])
                .max_height(height)
                .stick_to_bottom(follow_end);
            let lines = log.lines();
            if lines.len() <= WRAP_LIMIT {
                area.show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    for line in lines {
                        ui.add(Label::new(styled(line, pal, false)).wrap());
                    }
                });
            } else {
                let row_height = ui.ctx().fonts_mut(|f| f.row_height(&font(LOG_FONT_SIZE)));
                area.show_rows(ui, row_height, lines.len(), |ui, range| {
                    for line in &lines[range] {
                        let response = ui.add(Label::new(styled(line, pal, true)).truncate());
                        if line.text.chars().count() > TOOLTIP_CHARS {
                            response.on_hover_text(line.text.as_str());
                        }
                    }
                });
            }
        });
}

/// Thanh tiến trình có dòng chữ phía trên ("Đang chuyển: IMG_001.ARW (3/120)").
pub fn progress_block(ui: &mut Ui, pal: &Palette, text: &str, fraction: f32) {
    ui.add(Label::new(RichText::new(text).font(font_bold(13.0)).color(pal.text)).truncate());
    ui.add_space(4.0);
    ui.add(
        ProgressBar::new(fraction.clamp(0.0, 1.0))
            .desired_height(12.0)
            .fill(pal.accent)
            .corner_radius(CornerRadius::same(6))
            .animate(false),
    );
}

/// Chu kỳ chạy qua lại của thanh vô định (giây).
const INDETERMINATE_PERIOD_SECS: f64 = 1.6;

/// Thanh tiến trình vô định (`CTkProgressBar(mode="indeterminate")`): một đoạn màu nhấn trượt qua lại trên nền thanh. Dùng
/// khi không biết trước tiến độ (cả lô chỉ có một request lên server).
pub fn indeterminate_bar(ui: &mut Ui, pal: &Palette) {
    let height = 12.0;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let radius = CornerRadius::same(6);
    ui.painter().rect_filled(rect, radius, pal.input_bg);
    ui.painter().rect_stroke(rect, radius, Stroke::new(1.0, pal.border), StrokeKind::Inside);

    let segment = (rect.width() * 0.28).min(rect.width());
    let t = ui.input(|i| i.time) / INDETERMINATE_PERIOD_SECS;
    // Sóng tam giác 0 -> 1 -> 0, làm mượt hai đầu để đoạn chạy chậm lại khi quay đầu.
    let wave = 1.0 - (2.0 * t.fract() - 1.0).abs();
    let eased = (wave * wave * (3.0 - 2.0 * wave)) as f32;
    let left = rect.left() + (rect.width() - segment) * eased;
    let bar = Rect::from_min_max(pos2(left, rect.top()), pos2(left + segment, rect.bottom()));
    ui.painter().rect_filled(bar, radius, pal.accent);
    ui.ctx().request_repaint();
}
