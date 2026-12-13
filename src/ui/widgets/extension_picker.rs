//! Chọn nhiều đuôi file: các đuôi RAW (bật/tắt từng đuôi) + ô nhập đuôi khác.
//! Dùng chung cho List và Files. Là một view riêng; màn hình cha gọi `extensions()`.
//!
//! Tự dựng thẻ của mình (màn hình cha chỉ chọn tiêu đề). Hai kiểu bố cục:
//! - Mặc định (Files): đủ đuôi RAW; số đuôi đang chọn và "Chọn tất cả / Bỏ chọn" nằm trên hàng
//!   tiêu đề thẻ; nhãn, ô nhập và gợi ý "Đuôi khác" chung một hàng, hẹp thì tự xuống dòng.
//! - Gọn (`compact`, List): chỉ vài đuôi phổ biến; các nút chọn và ô nhập đuôi khác nằm chung
//!   một hàng, không có số đếm, nhãn hay gợi ý.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{ActiveTheme, Disableable, Selectable, Sizable, h_flex};
use gpui_kit::*;

use crate::domain::{RAW_EXTENSIONS, merge_extensions, parse_extensions};
use crate::i18n::{self, Strings, fill};
use crate::state::AppState;

use super::card::Card;
use super::field::hint;

pub struct ExtensionPicker {
    state: Entity<AppState>,
    /// Tiêu đề thẻ theo ngôn ngữ hiện tại (mỗi màn hình cha đặt tiêu đề riêng).
    title: fn(&Strings) -> &'static str,
    /// Các đuôi hiện thành nút bật/tắt (chữ thường, không có dấu chấm) và trạng thái từng nút.
    choices: &'static [&'static str],
    selected: Vec<bool>,
    compact: bool,
    custom: Entity<InputState>,
    disabled: bool,
    _subscriptions: Vec<Subscription>,
}

impl ExtensionPicker {
    /// Mặc định bật sẵn toàn bộ đuôi RAW. `title` chọn tiêu đề thẻ từ bảng chuỗi của ngôn ngữ
    /// hiện tại, vd. `|t| t.ext_title`.
    pub fn new(
        state: Entity<AppState>,
        title: fn(&Strings) -> &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let custom = cx.new(|cx| InputState::new(window, cx).placeholder("jpg, png, mp4"));
        let subscriptions = vec![
            cx.observe(&state, |_, _, cx| cx.notify()),
            cx.subscribe(&custom, |_, _, _: &InputEvent, cx| cx.notify()),
        ];
        Self {
            state,
            title,
            choices: &RAW_EXTENSIONS,
            selected: vec![true; RAW_EXTENSIONS.len()],
            compact: false,
            custom,
            disabled: false,
            _subscriptions: subscriptions,
        }
    }

    /// Kiểu gọn: chỉ hiện `choices` làm nút chọn nhanh (bật sẵn) và đặt ô nhập đuôi khác cùng hàng
    /// với các nút; bỏ số đếm, nhãn và gợi ý.
    pub fn compact(mut self, choices: &'static [&'static str]) -> Self {
        self.selected = vec![true; choices.len()];
        self.choices = choices;
        self.compact = true;
        self
    }

    /// Các đuôi đang chọn (đã gộp nút chọn + đuôi tự nhập): chữ thường, không có dấu chấm.
    pub fn extensions(&self, cx: &App) -> Vec<String> {
        let raw: Vec<&str> = self
            .choices
            .iter()
            .copied()
            .zip(self.selected.iter().copied())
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
        self.selected.fill(on);
        cx.notify();
    }

    /// Các nút bật/tắt từng đuôi. `small`: nút nhỏ (kiểu mặc định); ngược lại cao bằng ô nhập.
    fn chips(&self, small: bool, cx: &Context<Self>) -> Vec<Button> {
        self.choices
            .iter()
            .enumerate()
            .map(|(index, ext)| {
                let chip = Button::new(("ext-chip", index))
                    .outline()
                    .selected(self.selected[index])
                    .label(format!(".{ext}"))
                    .disabled(self.disabled)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.selected[index] = !this.selected[index];
                        cx.notify();
                    }));
                if small { chip.small() } else { chip }
            })
            .collect()
    }
}

impl Render for ExtensionPicker {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = i18n::strings(self.state.read(cx).lang());
        let disabled = self.disabled;

        // Chọn tất cả / Bỏ chọn: luôn nằm trên hàng tiêu đề thẻ.
        let bulk = h_flex()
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
                    .on_click(cx.listener(|this, _, _, cx| this.set_all(false, cx))),
            );
        let card = Card::new((self.title)(t)).icon(Lucide::ListFilter);

        // Kiểu gọn: các nút đuôi và ô nhập đuôi khác chung một hàng.
        if self.compact {
            return card.aside(bulk).child(
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .children(self.chips(false, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(160.))
                            .child(Input::new(&self.custom).disabled(disabled)),
                    ),
            );
        }

        let theme = cx.theme();
        let total = self.extensions(cx).len();
        let custom_exts = parse_extensions(&self.custom.read(cx).value());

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

        // Số đuôi đang chọn + Chọn tất cả / Bỏ chọn: nằm trên hàng tiêu đề thẻ.
        let summary = h_flex()
            .gap_2()
            .items_center()
            .child(
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(fill(t.ext_count, &[("n", total.to_string())])),
            )
            .child(bulk);

        // "Đuôi khác": nhãn, ô nhập và gợi ý / xem trước chung một hàng; hẹp thì tự xuống dòng.
        let custom_row = h_flex()
            .w_full()
            .flex_wrap()
            .gap_x_3()
            .gap_y_2()
            .items_center()
            .child(
                div()
                    .flex_none()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .child(t.ext_other),
            )
            .child(
                div()
                    .w(px(280.))
                    .max_w_full()
                    .child(Input::new(&self.custom).disabled(disabled)),
            )
            .child(custom_preview);

        card.aside(summary)
            .child(h_flex().flex_wrap().gap_2().children(self.chips(true, cx)))
            .child(custom_row)
    }
}
