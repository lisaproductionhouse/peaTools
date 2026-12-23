//! Bộ tăng giảm `−  giá trị  +`. Giữ Shift khi bấm để nhảy nhiều nấc.

use std::rc::Rc;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::Button;
use gpui_kit::component::{ActiveTheme, Disableable, Sizable, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

/// Một lần bấm − / +.
pub struct Step {
    /// `-1` hoặc `+1`.
    pub direction: i32,
    /// Có giữ Shift không (nhảy nhiều nấc).
    pub big: bool,
}

type StepHandler = Rc<dyn Fn(&Step, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Stepper {
    id: ElementId,
    value: SharedString,
    disabled: bool,
    dec_tooltip: SharedString,
    inc_tooltip: SharedString,
    on_step: Option<StepHandler>,
}

impl Stepper {
    pub fn new(id: impl Into<ElementId>, value: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            value: value.into(),
            disabled: false,
            dec_tooltip: SharedString::default(),
            inc_tooltip: SharedString::default(),
            on_step: None,
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn tooltips(
        mut self,
        decrease: impl Into<SharedString>,
        increase: impl Into<SharedString>,
    ) -> Self {
        self.dec_tooltip = decrease.into();
        self.inc_tooltip = increase.into();
        self
    }

    pub fn on_step(mut self, handler: impl Fn(&Step, &mut Window, &mut App) + 'static) -> Self {
        self.on_step = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Stepper {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let disabled = self.disabled;

        let button = |suffix: &'static str, icon: Lucide, tooltip: SharedString, direction: i32| {
            let on_step = self.on_step.clone();
            Button::new((self.id.clone(), suffix))
                .outline()
                .small()
                .icon(icon)
                .tooltip(tooltip)
                .disabled(disabled)
                .on_click(move |event, window, cx| {
                    if let Some(on_step) = &on_step {
                        let step = Step {
                            direction,
                            big: event.modifiers().shift,
                        };
                        on_step(&step, window, cx);
                    }
                })
        };

        h_flex()
            .gap_1()
            .items_center()
            .child(button("dec", Lucide::Minus, self.dec_tooltip.clone(), -1))
            .child(
                div()
                    .w(px(58.))
                    .text_center()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .when(disabled, |this| this.text_color(muted))
                    .child(self.value.clone()),
            )
            .child(button("inc", Lucide::Plus, self.inc_tooltip.clone(), 1))
    }
}
