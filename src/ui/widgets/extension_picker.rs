//! Chọn đuôi file cho List và Files: một hàng gồm nút "Tất cả file", vài đuôi RAW phổ biến và ô
//! nhập đuôi khác. Hàng tiêu đề thẻ có dòng "Đang áp dụng" và "Chọn tất cả / Bỏ chọn". Là một
//! view riêng; màn hình cha đọc bộ lọc bằng `filter()`.
//!
//! Nút đuôi sáng khi đuôi của nó đang được áp dụng, do bật nút hoặc do gõ vào ô (xem
//! `ExtensionChips`).
//!
//! Tự dựng thẻ của mình (màn hình cha chỉ chọn tiêu đề). Bật "Tất cả file" thì bỏ qua các nút đuôi
//! và ô nhập, lấy mọi file.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme, Disableable, Selectable, Sizable, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::domain::{ExtensionChips, ExtensionFilter, RAW_EXTENSIONS};
use crate::i18n::{self, Strings};
use crate::state::AppState;

use super::card::Card;

pub struct ExtensionPicker {
    state: Entity<AppState>,
    /// Tiêu đề thẻ theo ngôn ngữ hiện tại (mỗi màn hình cha đặt tiêu đề riêng).
    title: fn(&Strings) -> &'static str,
    /// Các nút đuôi trong `RAW_EXTENSIONS`; đuôi khác nằm trong ô `custom`.
    chips: ExtensionChips,
    /// Đang bật "Tất cả file": bỏ qua các nút đuôi và ô nhập, lấy mọi file.
    all_files: bool,
    custom: Entity<InputState>,
    disabled: bool,
    _subscriptions: Vec<Subscription>,
}

impl ExtensionPicker {
    /// Mặc định bật sẵn toàn bộ nút đuôi RAW, chưa bật "Tất cả file". `title` chọn tiêu đề thẻ từ
    /// bảng chuỗi của ngôn ngữ hiện tại, vd. `|t| t.ext_title`.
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
            chips: ExtensionChips::default(),
            all_files: false,
            custom,
            disabled: false,
            _subscriptions: subscriptions,
        }
    }

    /// Bộ lọc hiện tại: mọi file khi bật "Tất cả file", ngược lại là các đuôi đang áp dụng (nút
    /// sáng gộp với đuôi tự nhập): chữ thường, không có dấu chấm.
    pub fn filter(&self, cx: &App) -> ExtensionFilter {
        if self.all_files {
            return ExtensionFilter::All;
        }
        ExtensionFilter::Only(self.chips.applied(&self.custom.read(cx).value()))
    }

    pub fn set_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        if self.disabled != disabled {
            self.disabled = disabled;
            cx.notify();
        }
    }

    fn toggle_chip(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.chips.toggle(index, &self.custom.read(cx).value());
        self.apply_custom(text, window, cx);
    }

    fn set_all(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.chips.set_all(on, &self.custom.read(cx).value());
        self.apply_custom(text, window, cx);
    }

    /// Ghi lại ô nhập khi nút vừa gỡ đuôi khỏi đó (vẫn Ctrl+Z được), rồi vẽ lại.
    fn apply_custom(&mut self, text: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = text {
            self.custom
                .update(cx, |input, cx| input.replace_all(text, window, cx));
        }
        cx.notify();
    }

    /// Các nút bật/tắt từng đuôi.
    fn chip_buttons(&self, cx: &Context<Self>) -> Vec<Button> {
        let lit = self.chips.lit(&self.custom.read(cx).value());
        RAW_EXTENSIONS
            .iter()
            .zip(lit)
            .enumerate()
            .map(|(index, (ext, on))| {
                let chip = Button::new(("ext-chip", index))
                    .outline()
                    .label(format!(".{ext}"))
                    .disabled(self.disabled || self.all_files)
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.toggle_chip(index, window, cx)),
                    );
                // "Tất cả file" đang bật thì nút đuôi không có tác dụng: để kiểu khoá mặc định.
                if self.all_files {
                    chip.selected(on)
                } else {
                    toggle_style(chip, on, self.disabled, cx)
                }
            })
            .collect()
    }

    /// Dòng "Đang áp dụng: …" trên hàng tiêu đề thẻ; quá dài thì cắt "…", rê chuột để xem đủ.
    fn summary(&self, t: &Strings, cx: &Context<Self>) -> impl IntoElement {
        let list: SharedString = match self.filter(cx) {
            ExtensionFilter::All => t.ext_applied_all.into(),
            ExtensionFilter::Only(exts) if exts.is_empty() => t.ext_applied_none.into(),
            ExtensionFilter::Only(exts) => {
                let dotted: Vec<String> = exts.iter().map(|ext| format!(".{ext}")).collect();
                dotted.join(" ").into()
            }
        };
        let full = list.clone();
        h_flex()
            .id("ext-applied")
            .w_full()
            .gap_1p5()
            .text_sm()
            .child(
                div()
                    .flex_none()
                    .text_color(cx.theme().muted_foreground)
                    .child(t.ext_applied),
            )
            .child(div().flex_1().min_w_0().truncate().child(list))
            .tooltip(move |window, cx| full_list_tooltip(full.clone(), window, cx))
    }
}

/// Tooltip xem đủ danh sách đuôi: giới hạn bề rộng để không tràn cửa sổ, mỗi đuôi là một mục
/// nên chỉ xuống dòng giữa hai đuôi, không cắt đôi một đuôi.
fn full_list_tooltip(list: SharedString, window: &mut Window, cx: &mut App) -> AnyView {
    Tooltip::element(move |_, _| {
        h_flex().max_w(px(360.)).flex_wrap().gap_x_1().children(
            list.split(' ')
                .map(|word| SharedString::from(word.to_owned())),
        )
    })
    .build(window, cx)
}

/// Kiểu nút bật/tắt: bật thì viền và nền theo màu chính của giao diện, tắt thì chữ mờ, để nhìn là
/// biết đuôi nào đang áp dụng. Màu ghi đè có hiệu lực cả khi khoá nên lúc khoá phải tự làm mờ.
fn toggle_style(button: Button, on: bool, disabled: bool, cx: &App) -> Button {
    let theme = cx.theme();
    let button = button.selected(on);
    if on {
        button
            .bg(theme.primary.opacity(0.16))
            .border_color(theme.primary.opacity(0.8))
            .text_color(theme.foreground)
            .when(disabled, |this| this.opacity(0.5))
    } else {
        button.when(!disabled, |this| this.text_color(theme.muted_foreground))
    }
}

impl Render for ExtensionPicker {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = i18n::strings(self.state.read(cx).lang());
        let disabled = self.disabled;
        // "Tất cả file" đang bật thì các nút đuôi, nút chọn hàng loạt và ô nhập không dùng được.
        let locked = disabled || self.all_files;

        // Chọn tất cả / Bỏ chọn: nằm trên hàng tiêu đề thẻ.
        let bulk = h_flex()
            .gap_1()
            .child(
                Button::new("ext-all")
                    .ghost()
                    .xsmall()
                    .label(t.ext_select_all)
                    .disabled(locked)
                    .on_click(cx.listener(|this, _, window, cx| this.set_all(true, window, cx))),
            )
            .child(
                Button::new("ext-none")
                    .ghost()
                    .xsmall()
                    .label(t.ext_clear_all)
                    .disabled(locked)
                    .on_click(cx.listener(|this, _, window, cx| this.set_all(false, window, cx))),
            );

        let all_files = Button::new("ext-all-files")
            .outline()
            .label(t.ext_all_files)
            .disabled(disabled)
            .on_click(cx.listener(|this, _, _, cx| {
                this.all_files = !this.all_files;
                cx.notify();
            }));

        // Dòng tóm tắt lấp chỗ trống trên hàng tiêu đề nên thẻ không cao thêm. Bên dưới: nút
        // "Tất cả file", các nút đuôi và ô nhập chung một hàng; hẹp thì xuống dòng.
        Card::new((self.title)(t))
            .icon(Lucide::ListFilter)
            .inline(self.summary(t, cx))
            .aside(bulk)
            .child(
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(toggle_style(all_files, self.all_files, disabled, cx))
                    .children(self.chip_buttons(cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(160.))
                            .child(Input::new(&self.custom).disabled(locked)),
                    ),
            )
    }
}
