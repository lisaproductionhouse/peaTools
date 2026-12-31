//! Thẻ (card) có tiêu đề — khối bố cục chính của các màn hình.
//!
//! Mật độ gọn: lề / khoảng cách lấy từ `layout` (`CARD_PADDING`, `CARD_GAP`), ô icon 28px.
//! Thẻ chỉ có một điều khiển chính (vd. ô chọn thư mục) đặt điều khiển đó ngay trên hàng tiêu đề
//! bằng [`Card::inline`] để bớt một hàng; [`Card::with_lead`] bỏ luôn tiêu đề chữ để dành chỗ.

use std::rc::Rc;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{ActiveTheme, Icon, Sizable, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::ui::layout;

/// Bề rộng tối thiểu của điều khiển trên hàng tiêu đề (xem [`Card::inline`]). Thẻ hẹp hơn mức
/// này thì điều khiển tự xuống dòng ngay dưới tiêu đề, giống bố cục cũ.
const INLINE_MIN_WIDTH: Pixels = px(260.);

type DropHandler = Rc<dyn Fn(&ExternalPaths, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Card {
    title: SharedString,
    icon: Option<Lucide>,
    inline: Option<AnyElement>,
    /// Phần tử thay cho tiêu đề chữ (xem [`Card::with_lead`]).
    lead: Option<AnyElement>,
    aside: Option<AnyElement>,
    on_drop: Option<DropHandler>,
    children: Vec<AnyElement>,
}

impl Card {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            icon: None,
            inline: None,
            lead: None,
            aside: None,
            on_drop: None,
            children: Vec::new(),
        }
    }

    /// Thẻ không có tiêu đề chữ: ngay sau ô icon là `lead` (vd. công tắc chế độ). Thường đi cùng
    /// [`Card::inline`] để cả hàng chỉ gồm icon, `lead` và điều khiển chính.
    pub fn with_lead(lead: impl IntoElement) -> Self {
        let mut card = Self::new("");
        card.lead = Some(lead.into_any_element());
        card
    }

    pub fn icon(mut self, icon: Lucide) -> Self {
        self.icon = Some(icon);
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

    /// Cho phép kéo-thả file / thư mục từ Explorer vào bất cứ đâu trên thẻ.
    pub fn on_drop(
        mut self,
        handler: impl Fn(&ExternalPaths, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_drop = Some(Rc::new(handler));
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

        // Có `lead` thì phần tử đó đứng ngay sau ô icon, thay cho tiêu đề chữ.
        let heading = match self.lead {
            Some(lead) => lead,
            None => v_flex()
                .min_w_0()
                .gap_0p5()
                .child(
                    div()
                        .text_base()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(self.title),
                )
                .into_any_element(),
        };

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
                    .child(heading),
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
            // Kéo-thả: viền đổi màu khi đang kéo file ngang qua thẻ (như ô chọn đường dẫn).
            .when_some(self.on_drop, |this, handler| {
                this.on_drop::<ExternalPaths>(move |paths, window, cx| handler(paths, window, cx))
                    .drag_over::<ExternalPaths>(move |style, _, _, _| {
                        style.border_color(primary).bg(primary.opacity(0.08))
                    })
            })
    }
}
