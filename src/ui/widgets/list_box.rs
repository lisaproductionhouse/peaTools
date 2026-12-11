//! Khung danh sách có cuộn (nhật ký, file rác, kết quả...) và trạng thái rỗng.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{ActiveTheme, Icon, h_flex, v_flex};
use gpui_kit::*;

/// Khung bo góc: thanh tiêu đề (tuỳ chọn) + vùng cuộn chứa các dòng.
pub fn list_frame(
    id: impl Into<ElementId>,
    max_height: Pixels,
    header: Option<AnyElement>,
    rows: Vec<AnyElement>,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();

    v_flex()
        .w_full()
        .rounded(theme.radius)
        .border_1()
        .border_color(theme.border)
        .overflow_hidden()
        .children(header)
        .child(
            div()
                .id(id)
                .max_h(max_height)
                .overflow_y_scroll()
                .child(v_flex().w_full().children(rows)),
        )
        .into_any_element()
}

/// Một dòng của danh sách (viền trên để ngăn cách).
pub fn list_row(cx: &App) -> Div {
    h_flex()
        .w_full()
        .gap_3()
        .px_4()
        .py_2()
        .items_center()
        .border_t_1()
        .border_color(cx.theme().border)
}

/// Thanh tiêu đề cột của danh sách.
pub fn list_header(cx: &App) -> Div {
    let theme = cx.theme();

    h_flex()
        .w_full()
        .gap_3()
        .px_4()
        .py_2()
        .items_center()
        .bg(theme.muted.opacity(0.5))
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.muted_foreground)
}

/// Trạng thái rỗng: icon + một dòng chữ, viền nét đứt.
pub fn empty_state(icon: Lucide, text: impl Into<SharedString>, cx: &App) -> AnyElement {
    let theme = cx.theme();

    v_flex()
        .w_full()
        .items_center()
        .justify_center()
        .gap_2()
        .py_6()
        .rounded(theme.radius)
        .border_1()
        .border_dashed()
        .border_color(theme.border)
        .text_sm()
        .text_color(theme.muted_foreground)
        .child(Icon::new(icon))
        .child(text.into())
        .into_any_element()
}
