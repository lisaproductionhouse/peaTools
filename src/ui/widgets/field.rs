//! Trường nhập (nhãn + điều khiển), dòng chú thích và hộp ghi chú.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{ActiveTheme, Icon, Sizable, h_flex, v_flex};
use gpui_kit::*;

/// Dòng chú thích nhỏ, màu nhạt.
pub fn hint(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_xs()
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

#[derive(Clone, Copy)]
pub enum Tone {
    Info,
    Success,
    Warning,
    Danger,
}

impl Tone {
    pub fn color(self, cx: &App) -> Hsla {
        let theme = cx.theme();
        match self {
            Tone::Info => theme.info,
            Tone::Success => theme.success,
            Tone::Warning => theme.warning,
            Tone::Danger => theme.danger,
        }
    }
}

/// Hộp ghi chú có icon, tô màu theo `tone`.
pub fn note(icon: Lucide, text: impl Into<SharedString>, tone: Tone, cx: &App) -> AnyElement {
    let color = tone.color(cx);

    h_flex()
        .w_full()
        .gap_2p5()
        .items_start()
        .px_3()
        .py_2()
        .rounded(cx.theme().radius)
        .border_1()
        .border_color(color.opacity(0.3))
        .bg(color.opacity(0.08))
        .child(
            div()
                .pt_0p5()
                .child(Icon::new(icon).small().text_color(color)),
        )
        .child(div().flex_1().min_w_0().text_sm().child(text.into()))
        .into_any_element()
}

/// Nhãn + điều khiển cùng một hàng (nhãn bên trái) để các mục nằm cạnh nhau, đỡ tốn chiều cao.
pub fn inline_field(label: impl Into<SharedString>, control: impl IntoElement) -> Div {
    h_flex()
        .flex_none()
        .gap_2()
        .items_center()
        .child(
            div()
                .flex_none()
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .child(label.into()),
        )
        .child(control)
}
