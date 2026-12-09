//! Bảng 6 thông số: mỗi dòng có checkbox bật/tắt và bộ tăng giảm − / +.
//! Dùng chung cho Preset (C1→C1, LR→LR) và C1 → XMP Mix.
//! Là một view riêng: màn hình cha giữ `Entity<ParamTable>` và đọc `active()` khi chạy.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::{ActiveTheme, Disableable, Icon, Sizable, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::domain::{Adjustments, Param};
use crate::i18n::{self, Strings};
use crate::state::AppState;

use super::stepper::Stepper;

pub struct ParamTable {
    state: Entity<AppState>,
    adjustments: Adjustments,
    locked: Option<Param>,
    disabled: bool,
    _subscription: Subscription,
}

impl ParamTable {
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let subscription = cx.observe(&state, |_, _, cx| cx.notify());
        Self {
            state,
            adjustments: Adjustments::default(),
            locked: None,
            disabled: false,
            _subscription: subscription,
        }
    }

    /// Các thông số đang bật (trừ thông số bị khoá) kèm giá trị bù trừ.
    pub fn active(&self) -> Vec<(Param, f64)> {
        self.adjustments.active(self.locked)
    }

    /// Khoá một thông số không áp dụng được (tự động disable).
    pub fn set_locked(&mut self, locked: Option<Param>, cx: &mut Context<Self>) {
        if self.locked != locked {
            self.locked = locked;
            cx.notify();
        }
    }

    /// Khoá cả bảng (vd. khi đang chạy tác vụ).
    pub fn set_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        if self.disabled != disabled {
            self.disabled = disabled;
            cx.notify();
        }
    }

    fn render_row(&self, param: Param, t: &'static Strings, cx: &Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let locked = self.locked == Some(param);
        let enabled = self.adjustments.is_enabled(param) && !locked;
        let interactive = !self.disabled && !locked;
        let slot = param.slot();

        let lock_tag = h_flex()
            .gap_1()
            .items_center()
            .px_2()
            .py_0p5()
            .rounded_full()
            .bg(theme.muted)
            .text_xs()
            .text_color(theme.muted_foreground)
            .child(Icon::new(Lucide::Lock).xsmall())
            .child(t.param_locked);

        h_flex()
            .w_full()
            .gap_3()
            .px_4()
            .py_2p5()
            .items_center()
            .justify_between()
            .border_t_1()
            .border_color(theme.border)
            .child(
                h_flex()
                    .gap_3()
                    .items_center()
                    .child(
                        Checkbox::new(("param-check", slot))
                            .label(param.label())
                            .checked(enabled)
                            .disabled(!interactive)
                            .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                                this.adjustments.set_enabled(param, *checked);
                                cx.notify();
                            })),
                    )
                    .when(locked, |this| this.child(lock_tag)),
            )
            .child(
                Stepper::new(("param-step", slot), self.adjustments.display(param))
                    .tooltips(t.stepper_dec, t.stepper_inc)
                    .disabled(!interactive || !enabled)
                    .on_step(
                        cx.listener(move |this, step: &super::stepper::Step, _, cx| {
                            this.adjustments.nudge(param, step.direction, step.big);
                            cx.notify();
                        }),
                    ),
            )
            .into_any_element()
    }
}

impl Render for ParamTable {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = i18n::strings(self.state.read(cx).lang());
        let theme = cx.theme();
        let rows: Vec<AnyElement> = Param::ALL
            .into_iter()
            .map(|param| self.render_row(param, t, cx))
            .collect();

        v_flex()
            .w_full()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .overflow_hidden()
            .child(
                h_flex()
                    .w_full()
                    .px_4()
                    .py_2()
                    .justify_between()
                    .bg(theme.muted.opacity(0.5))
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.muted_foreground)
                    .child(t.param_col_name)
                    .child(t.param_col_value),
            )
            .children(rows)
    }
}
