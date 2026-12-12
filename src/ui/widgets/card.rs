//! Thẻ (card) có tiêu đề — khối bố cục chính của các màn hình.
//!
//! Mật độ gọn: lề / khoảng cách lấy từ `layout` (`CARD_PADDING`, `CARD_GAP`), ô icon 28px.
//! Thẻ chỉ có một điều khiển chính (vd. ô chọn thư mục) đặt điều khiển đó ngay trên hàng tiêu đề
//! bằng [`Card::inline`] để bớt một hàng.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{ActiveTheme, Icon, Sizable, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::ui::layout;

/// Bề rộng tối thiểu của điều khiển trên hàng tiêu đề (xem [`Card::inline`]). Thẻ hẹp hơn mức
/// này thì điều khiển tự xuống dòng ngay dưới tiêu đề, giống bố cục cũ.
const INLINE_MIN_WIDTH: Pixels = px(260.);

#[derive(IntoElement)]
pub struct Card {
    title: SharedString,
    description: Option<SharedString>,
    icon: Option<Lucide>,
    inline: Option<AnyElement>,
    aside: Option<AnyElement>,
    children: Vec<AnyElement>,
}

impl Card {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            description: None,
            icon: None,
            inline: None,
            aside: None,
            children: Vec::new(),
        }
    }

    pub fn icon(mut self, icon: Lucide) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Điều khiển chính đặt ngay trên hàng tiêu đề, chiếm phần còn lại của hàng (vd. ô chọn
    /// thư mục) — gọn hơn một hàng so với đặt bên dưới tiêu đề.
    pub fn inline(mut self, control: impl IntoElement) -> Self {
        self.inline = Some(control.into_any_element());
        self
    }

    /// Phần phụ nằm bên phải tiêu đề (vd. một badge hoặc nút).
    pub fn aside(mut self, aside: impl IntoElement) -> Self {
        self.aside = Some(aside.into_any_element());
        self
    }
}

impl ParentElement for Card {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Card {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let primary = theme.primary;
        let has_inline = self.inline.is_some();

        let icon_tile = self.icon.map(|icon| {
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(28.))
                .rounded(px(8.))
                .bg(primary.opacity(0.12))
                .child(Icon::new(icon).small().text_color(primary))
        });

        let titles = v_flex()
            .min_w_0()
            .gap_0p5()
            .child(
                div()
                    .text_base()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.title),
            )
            .children(self.description.map(|text| {
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(text)
            }));

        // Có điều khiển trên hàng tiêu đề: tiêu đề giữ bề rộng tự nhiên, điều khiển lấp phần còn
        // lại; không đủ `INLINE_MIN_WIDTH` thì điều khiển xuống dòng (flex-wrap).
        let header = h_flex()
            .w_full()
            .gap_x_3()
            .gap_y_2()
            .items_center()
            .when(has_inline, |this| this.flex_wrap())
            .when(!has_inline, |this| this.justify_between())
            .child(
                h_flex()
                    .gap_3()
                    .items_center()
                    .min_w_0()
                    .when(has_inline, |this| this.flex_none())
                    .children(icon_tile)
                    .child(titles),
            )
            .children(
                self.inline
                    .map(|control| div().flex_1().min_w(INLINE_MIN_WIDTH).child(control)),
            )
            .children(self.aside);

        v_flex()
            .w_full()
            .gap(layout::CARD_GAP)
            .p(layout::CARD_PADDING)
            .rounded(theme.radius_lg)
            .border_1()
            .border_color(theme.border)
            .bg(theme.group_box)
            .child(header)
            .children(self.children)
    }
}
