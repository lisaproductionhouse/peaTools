//! Nhận diện thương hiệu: logo PeaTools.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{ActiveTheme, Icon, Sizable};
use gpui_kit::*;

/// Ô vuông bo góc màu xanh "hạt đậu" + biểu tượng mầm cây.
pub(super) fn logo_tile(size: Pixels, cx: &App) -> AnyElement {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(size)
        .rounded(size * 0.28)
        .bg(cx.theme().green)
        .child(
            Icon::new(Lucide::Sprout)
                .with_size(size * 0.56)
                .text_color(white()),
        )
        .into_any_element()
}
