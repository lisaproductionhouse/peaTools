//! Thẻ (card) có tiêu đề — khối bố cục chính của các màn hình.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{ActiveTheme, Icon, Sizable, h_flex, v_flex};
use gpui_kit::*;

#[derive(IntoElement)]
pub struct Card {
    title: SharedString,
    description: Option<SharedString>,
    icon: Option<Lucide>,
    aside: Option<AnyElement>,
    children: Vec<AnyElement>,
}

impl Card {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            description: None,
            icon: None,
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

    /// Phần phụ nằm bên phải tiêu đề (vd. một badge hoặc nút).
    #[allow(dead_code)]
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

        let icon_tile = self.icon.map(|icon| {
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(34.))
                .rounded(px(9.))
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

        v_flex()
            .w_full()
            .gap_4()
            .p_5()
            .rounded(theme.radius_lg)
            .border_1()
            .border_color(theme.border)
            .bg(theme.group_box)
            .child(
                h_flex()
                    .w_full()
                    .gap_3()
                    .items_center()
                    .justify_between()
                    .child(
                        h_flex()
                            .gap_3()
                            .items_center()
                            .min_w_0()
                            .children(icon_tile)
                            .child(titles),
                    )
                    .children(self.aside),
            )
            .children(self.children)
    }
}
