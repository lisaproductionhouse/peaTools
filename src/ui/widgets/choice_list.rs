//! Danh sách lựa chọn kiểu radio: mỗi dòng có tiêu đề + mô tả/ví dụ; chọn một dòng.

use std::rc::Rc;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{ActiveTheme, Icon, Sizable, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

pub struct Choice {
    pub title: SharedString,
    /// Mô tả hoặc ví dụ hiển thị mờ ở dòng dưới tiêu đề (tuỳ chọn).
    pub detail: Option<SharedString>,
}

impl Choice {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            detail: None,
        }
    }

    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }
}

type SelectHandler = Rc<dyn Fn(&usize, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct ChoiceList {
    id: SharedString,
    items: Vec<Choice>,
    selected: usize,
    disabled: bool,
    on_select: Option<SelectHandler>,
}

impl ChoiceList {
    pub fn new(id: impl Into<SharedString>, items: Vec<Choice>, selected: usize) -> Self {
        Self {
            id: id.into(),
            items,
            selected,
            disabled: false,
            on_select: None,
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_select(mut self, handler: impl Fn(&usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for ChoiceList {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let disabled = self.disabled;

        let rows = self.items.into_iter().enumerate().map(|(index, choice)| {
            let on = index == self.selected;
            let accent = if on {
                theme.primary
            } else {
                theme.muted_foreground
            };
            let on_select = self.on_select.clone();

            h_flex()
                .id(SharedString::from(format!("{}-{index}", self.id)))
                .w_full()
                .gap_3()
                .px_3()
                .py_2p5()
                .items_center()
                .rounded(theme.radius)
                .border_1()
                .border_color(if on { theme.primary } else { theme.border })
                .bg(if on {
                    theme.primary.opacity(0.08)
                } else {
                    theme.transparent
                })
                .when(!disabled, |this| this.cursor_pointer())
                .on_click(move |_, window, cx| {
                    if !disabled && let Some(handler) = &on_select {
                        handler(&index, window, cx);
                    }
                })
                .child(
                    Icon::new(if on {
                        Lucide::CircleDot
                    } else {
                        Lucide::Circle
                    })
                    .small()
                    .text_color(accent),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_0p5()
                        .child(div().text_sm().child(choice.title))
                        .children(choice.detail.map(|detail| {
                            div()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(detail)
                        })),
                )
        });

        v_flex().w_full().gap_2().children(rows)
    }
}
