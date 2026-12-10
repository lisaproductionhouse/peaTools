//! Chọn nhiều đuôi file: các đuôi RAW (bật/tắt từng đuôi) + ô nhập "Đuôi khác".
//! Dùng chung cho List và Files. Là một view riêng; màn hình cha gọi `extensions()`.

use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{ActiveTheme, Disableable, Selectable, Sizable, h_flex, v_flex};
use gpui_kit::*;

use crate::domain::{RAW_EXTENSIONS, merge_extensions, parse_extensions};
use crate::i18n::{self, fill};
use crate::state::AppState;

use super::field::{field, hint};

const RAW_COUNT: usize = RAW_EXTENSIONS.len();

pub struct ExtensionPicker {
    state: Entity<AppState>,
    selected: [bool; RAW_COUNT],
    custom: Entity<InputState>,
    disabled: bool,
    _subscriptions: Vec<Subscription>,
}

impl ExtensionPicker {
    /// Mặc định bật sẵn toàn bộ đuôi RAW.
    pub fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let custom = cx.new(|cx| InputState::new(window, cx).placeholder("jpg, png, mp4"));
        let subscriptions = vec![
            cx.observe(&state, |_, _, cx| cx.notify()),
            cx.subscribe(&custom, |_, _, _: &InputEvent, cx| cx.notify()),
        ];
        Self {
            state,
            selected: [true; RAW_COUNT],
            custom,
            disabled: false,
            _subscriptions: subscriptions,
        }
    }

    /// Các đuôi đang chọn (đã gộp đuôi RAW + đuôi tự nhập): chữ thường, không có dấu chấm.
    pub fn extensions(&self, cx: &App) -> Vec<String> {
        let raw: Vec<&str> = RAW_EXTENSIONS
            .iter()
            .copied()
            .zip(self.selected)
            .filter_map(|(ext, on)| on.then_some(ext))
            .collect();
        merge_extensions(&raw, &self.custom.read(cx).value())
    }

    pub fn set_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        if self.disabled != disabled {
            self.disabled = disabled;
            cx.notify();
        }
    }

    fn set_all(&mut self, on: bool, cx: &mut Context<Self>) {
        self.selected = [on; RAW_COUNT];
        cx.notify();
    }
}

impl Render for ExtensionPicker {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = i18n::strings(self.state.read(cx).lang());
        let theme = cx.theme();
        let disabled = self.disabled;
        let total = self.extensions(cx).len();
        let custom_exts = parse_extensions(&self.custom.read(cx).value());

        let chips = RAW_EXTENSIONS.iter().enumerate().map(|(index, ext)| {
            let on = self.selected[index];
            Button::new(("ext-chip", index))
                .outline()
                .small()
                .selected(on)
                .label(format!(".{ext}"))
                .disabled(disabled)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.selected[index] = !this.selected[index];
                    cx.notify();
                }))
        });

        let custom_preview = if custom_exts.is_empty() {
            hint(t.ext_other_hint, cx).into_any_element()
        } else {
            h_flex()
                .flex_wrap()
                .gap_1p5()
                .children(custom_exts.iter().map(|ext| {
                    div()
                        .px_2()
                        .py_0p5()
                        .rounded_full()
                        .bg(theme.primary.opacity(0.12))
                        .text_xs()
                        .text_color(theme.primary)
                        .child(format!(".{ext}"))
                }))
                .into_any_element()
        };

        v_flex()
            .w_full()
            .gap_4()
            .child(
                h_flex()
                    .w_full()
                    .gap_3()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .child(fill(t.ext_count, &[("n", total.to_string())])),
                    )
                    .child(
                        h_flex()
                            .gap_1()
                            .child(
                                Button::new("ext-all")
                                    .ghost()
                                    .xsmall()
                                    .label(t.ext_select_all)
                                    .disabled(disabled)
                                    .on_click(cx.listener(|this, _, _, cx| this.set_all(true, cx))),
                            )
                            .child(
                                Button::new("ext-none")
                                    .ghost()
                                    .xsmall()
                                    .label(t.ext_clear_all)
                                    .disabled(disabled)
                                    .on_click(
                                        cx.listener(|this, _, _, cx| this.set_all(false, cx)),
                                    ),
                            ),
                    ),
            )
            .child(h_flex().flex_wrap().gap_2().children(chips))
            .child(field(
                t.ext_other,
                v_flex()
                    .gap_2()
                    .child(
                        div()
                            .max_w(px(420.))
                            .child(Input::new(&self.custom).disabled(disabled)),
                    )
                    .child(custom_preview),
            ))
    }
}
