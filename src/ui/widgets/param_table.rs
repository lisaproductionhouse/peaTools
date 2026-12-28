//! Bảng 6 thông số: mỗi thông số một ô gồm checkbox bật/tắt và bộ tăng giảm − / +, xếp lưới
//! `columns` cột (không có hàng tiêu đề). Dùng chung cho Preset (C1→C1, LR→LR) và C1 → XMP Mix.
//! Là một view riêng: màn hình cha giữ `Entity<ParamTable>` và đọc `active()` khi chạy.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::{ActiveTheme, Disableable, Icon, Sizable, h_flex};
use gpui_kit::*;

use crate::domain::{Adjustments, Param};
use crate::i18n::{self, Strings};
use crate::state::AppState;
use crate::ui::layout;

use super::stepper::{Step, Stepper};

pub struct ParamTable {
    state: Entity<AppState>,
    adjustments: Adjustments,
    locked: &'static [Param],
    disabled: bool,
    columns: u16,
    /// `Some` = có thêm ô "Rotation" (chỉ màn C1 → XMP Mix): giá trị đang tick.
    rotation: Option<bool>,
    _subscription: Subscription,
}

/// Trạng thái hiển thị của một thông số.
#[derive(Clone, Copy)]
struct ParamState {
    /// Không áp dụng được ở chế độ hiện tại.
    locked: bool,
    /// Đang bật: đã tích và không bị khoá.
    enabled: bool,
    /// Người dùng thao tác được: bảng không bị khoá và thông số không bị khoá.
    interactive: bool,
}

impl ParamTable {
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let subscription = cx.observe(&state, |_, _, cx| cx.notify());
        Self {
            state,
            adjustments: Adjustments::default(),
            locked: &[],
            disabled: false,
            columns: 1,
            rotation: None,
            _subscription: subscription,
        }
    }

    /// Xếp các thông số thành lưới `columns` cột (mặc định 1 cột).
    pub fn columns(mut self, columns: u16) -> Self {
        self.columns = columns.max(1);
        self
    }

    /// Các thông số đang bật (trừ thông số bị khoá) kèm giá trị bù trừ.
    /// Tick sẵn mọi thông số (màn Mix, như bản cũ).
    pub fn preselected(mut self) -> Self {
        for param in Param::ALL {
            self.adjustments.set_enabled(param, true);
        }
        self
    }

    /// Thêm ô "Rotation" (lấy góc xoay từ Capture One), mặc định không tick.
    pub fn with_rotation(mut self) -> Self {
        self.rotation = Some(false);
        self
    }

    pub fn active(&self) -> Vec<(Param, f64)> {
        self.adjustments.active(self.locked)
    }

    pub fn rotation(&self) -> bool {
        self.rotation == Some(true)
    }

    /// Khoá một thông số không áp dụng được (tự động disable).
    pub fn set_locked(&mut self, locked: &'static [Param], cx: &mut Context<Self>) {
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

    fn state_of(&self, param: Param) -> ParamState {
        let locked = self.locked.contains(&param);
        ParamState {
            locked,
            enabled: self.adjustments.is_enabled(param) && !locked,
            interactive: !self.disabled && !locked,
        }
    }

    /// Checkbox bật/tắt một thông số (nhãn là tên thông số).
    fn checkbox(&self, param: Param, state: ParamState, cx: &Context<Self>) -> Checkbox {
        Checkbox::new(("param-check", param.slot()))
            .label(param.label())
            .checked(state.enabled)
            .disabled(!state.interactive)
            .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                this.adjustments.set_enabled(param, *checked);
                cx.notify();
            }))
    }

    /// Bộ tăng giảm − / + của một thông số.
    fn stepper(
        &self,
        param: Param,
        state: ParamState,
        t: &'static Strings,
        cx: &Context<Self>,
    ) -> Stepper {
        Stepper::new(
            ("param-step", param.slot()),
            self.adjustments.display(param),
        )
        .tooltips(t.stepper_dec, t.stepper_inc)
        .disabled(!state.interactive || !state.enabled)
        .on_step(cx.listener(move |this, step: &Step, _, cx| {
            this.adjustments.nudge(param, step.direction, step.big);
            cx.notify();
        }))
    }

    /// Thẻ nhỏ "Không áp dụng" cho thông số bị khoá.
    fn lock_tag(&self, t: &'static Strings, cx: &Context<Self>) -> Div {
        let theme = cx.theme();

        h_flex()
            .gap_1()
            .items_center()
            .px_2()
            .py_0p5()
            .rounded_full()
            .bg(theme.muted)
            .text_xs()
            .text_color(theme.muted_foreground)
            .child(Icon::new(Lucide::Lock).xsmall())
            .child(t.param_locked)
    }

    /// Một ô của lưới: checkbox bên trái; bên phải là bộ tăng giảm, hoặc thẻ khoá khi thông số
    /// không áp dụng được (bộ tăng giảm khi đó vô nghĩa nên không hiện).
    fn render_cell(&self, param: Param, t: &'static Strings, cx: &Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let state = self.state_of(param);
        let trailing = if state.locked {
            self.lock_tag(t, cx).into_any_element()
        } else {
            self.stepper(param, state, t, cx).into_any_element()
        };

        h_flex()
            .w_full()
            .gap_3()
            .px_3()
            .py_1p5()
            .items_center()
            .justify_between()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .child(self.checkbox(param, state, cx))
            .child(trailing)
            .into_any_element()
    }
}

impl ParamTable {
    /// Ô "Rotation": chỉ có tick, không có giá trị bù trừ.
    fn rotation_cell(&self, checked: bool, cx: &Context<Self>) -> AnyElement {
        let theme = cx.theme();
        h_flex()
            .w_full()
            .px_3()
            .py_1p5()
            .items_center()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .child(
                Checkbox::new("param-rotation")
                    .label("Rotation")
                    .checked(checked)
                    .disabled(self.disabled)
                    .on_click(cx.listener(|this, checked: &bool, _, cx| {
                        this.rotation = Some(*checked);
                        cx.notify();
                    })),
            )
            .into_any_element()
    }
}

impl Render for ParamTable {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = i18n::strings(self.state.read(cx).lang());
        let mut cells: Vec<AnyElement> = Param::ALL
            .into_iter()
            .map(|param| self.render_cell(param, t, cx))
            .collect();
        if let Some(checked) = self.rotation {
            cells.push(self.rotation_cell(checked, cx));
        }

        div()
            .w_full()
            .grid()
            .grid_cols(self.columns)
            .gap(layout::CARD_GAP)
            .children(cells)
    }
}
