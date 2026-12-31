//! Bảng thông số: mỗi thông số một ô gồm checkbox bật/tắt và bộ tăng giảm − / +, xếp lưới
//! `columns` cột (không có hàng tiêu đề). Dùng chung cho Preset (C1→C1, LR→LR) và C1 → XMP Mix.
//! Là một view riêng: màn hình cha giữ `Entity<ParamTable>` và đọc `active()` / `rotation()` khi chạy.
//!
//! C1 → XMP Mix dùng bảng 3 cột (ô gọn) có thêm ô "Góc xoay" và ghi chú cho các thông số chưa áp
//! dụng (`Param::is_pending`, viền nét đứt).

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::{ActiveTheme, Disableable, Icon, Sizable, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::domain::{Adjustments, Param};
use crate::i18n::{self, Strings};
use crate::state::AppState;
use crate::ui::layout;

use super::stepper::{Step, Stepper};

/// Chiều cao một ô (bằng ô có bộ tăng giảm) để ô "Góc xoay" không thấp hơn các ô khác.
const CELL_HEIGHT: Pixels = px(36.);

pub struct ParamTable {
    state: Entity<AppState>,
    adjustments: Adjustments,
    /// Các thông số hiện trong bảng.
    params: &'static [Param],
    /// Ô "Góc xoay" (`None`: bảng không có ô này).
    rotation: Option<bool>,
    locked: Option<Param>,
    disabled: bool,
    columns: u16,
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
            params: &Param::APPLIED,
            rotation: None,
            locked: None,
            disabled: false,
            columns: 1,
            _subscription: subscription,
        }
    }

    /// Xếp các thông số thành lưới `columns` cột (mặc định 1 cột).
    pub fn columns(mut self, columns: u16) -> Self {
        self.columns = columns.max(1);
        self
    }

    /// Đổi danh sách thông số (mặc định là các thông số đã áp dụng).
    pub fn params(mut self, params: &'static [Param]) -> Self {
        self.params = params;
        self
    }

    /// Thêm ô "Góc xoay" sau các thông số (mặc định tắt).
    pub fn with_rotation(mut self) -> Self {
        self.rotation = Some(false);
        self
    }

    pub fn rotation(&self) -> bool {
        self.rotation == Some(true)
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

    fn state_of(&self, param: Param) -> ParamState {
        let locked = self.locked == Some(param);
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
        .compact(self.is_compact())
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

    /// Từ 3 cột trở lên thì ô và bộ tăng giảm thu gọn.
    fn is_compact(&self) -> bool {
        self.columns >= 3
    }

    /// Khung chung của một ô.
    fn cell(&self, cx: &Context<Self>) -> Div {
        let theme = cx.theme();
        let compact = self.is_compact();

        h_flex()
            .w_full()
            .map(|this| {
                if compact {
                    this.gap_2().px_2()
                } else {
                    this.gap_3().px_3()
                }
            })
            .py_1p5()
            .items_center()
            .justify_between()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
    }

    /// Một ô của lưới: checkbox bên trái; bên phải là bộ tăng giảm, hoặc thẻ khoá khi thông số
    /// không áp dụng được (bộ tăng giảm khi đó vô nghĩa nên không hiện).
    fn render_cell(&self, param: Param, t: &'static Strings, cx: &Context<Self>) -> AnyElement {
        let state = self.state_of(param);
        let trailing = if state.locked {
            self.lock_tag(t, cx).into_any_element()
        } else {
            self.stepper(param, state, t, cx).into_any_element()
        };

        self.cell(cx)
            .when(param.is_pending(), |this| this.border_dashed())
            .child(self.checkbox(param, state, cx))
            .child(trailing)
            .into_any_element()
    }

    /// Ô "Góc xoay": chỉ có checkbox.
    fn rotation_cell(&self, checked: bool, t: &'static Strings, cx: &Context<Self>) -> AnyElement {
        self.cell(cx)
            .min_h(CELL_HEIGHT)
            .child(
                Checkbox::new("param-rotation")
                    .label(t.mix_rotation)
                    .checked(checked)
                    .disabled(self.disabled)
                    .on_click(cx.listener(|this, checked: &bool, _, cx| {
                        this.rotation = Some(*checked);
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    /// Ghi chú cho các thông số chưa áp dụng, lấp phần còn lại của hàng cuối.
    fn pending_note(&self, t: &'static Strings, cx: &Context<Self>) -> AnyElement {
        h_flex()
            .col_span(self.columns.saturating_sub(1).max(1))
            .gap_1p5()
            .px_1()
            .items_center()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(Icon::new(Lucide::Info).xsmall())
            .child(t.param_pending_note)
            .into_any_element()
    }
}

impl Render for ParamTable {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = i18n::strings(self.state.read(cx).lang());
        let mut cells: Vec<AnyElement> = self
            .params
            .iter()
            .map(|&param| self.render_cell(param, t, cx))
            .collect();
        if let Some(checked) = self.rotation {
            cells.push(self.rotation_cell(checked, t, cx));
        }
        if self.params.iter().any(|param| param.is_pending()) {
            cells.push(self.pending_note(t, cx));
        }

        div()
            .w_full()
            .grid()
            .grid_cols(self.columns)
            .gap(layout::CARD_GAP)
            .children(cells)
    }
}
