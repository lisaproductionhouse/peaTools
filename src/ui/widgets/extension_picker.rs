//! Chọn đuôi file cho List và Files: một hàng gồm nút "Tất cả file", vài đuôi RAW phổ biến và ô
//! nhập đuôi khác; "Chọn tất cả / Bỏ chọn" nằm trên hàng tiêu đề thẻ. Là một view riêng; màn hình
//! cha đọc bộ lọc bằng `filter()`.
//!
//! Tự dựng thẻ của mình (màn hình cha chỉ chọn tiêu đề). Bật "Tất cả file" thì bỏ qua các nút đuôi
//! và ô nhập, lấy mọi file.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{Disableable, Selectable, Sizable, h_flex};
use gpui_kit::*;

use crate::domain::{ExtensionFilter, RAW_EXTENSIONS, merge_extensions};
use crate::i18n::{self, Strings};
use crate::state::AppState;

use super::card::Card;

pub struct ExtensionPicker {
    state: Entity<AppState>,
    /// Tiêu đề thẻ theo ngôn ngữ hiện tại (mỗi màn hình cha đặt tiêu đề riêng).
    title: fn(&Strings) -> &'static str,
    /// Trạng thái bật của từng nút đuôi trong `RAW_EXTENSIONS`.
    selected: Vec<bool>,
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
            selected: vec![true; RAW_EXTENSIONS.len()],
            all_files: false,
            custom,
            disabled: false,
            _subscriptions: subscriptions,
        }
    }

    /// Bộ lọc hiện tại: mọi file khi bật "Tất cả file", ngược lại là các đuôi đang chọn (nút đã bật
    /// gộp với đuôi tự nhập): chữ thường, không có dấu chấm.
    pub fn filter(&self, cx: &App) -> ExtensionFilter {
        if self.all_files {
            return ExtensionFilter::All;
        }
        let raw: Vec<&str> = RAW_EXTENSIONS
            .iter()
            .copied()
            .zip(self.selected.iter().copied())
            .filter_map(|(ext, on)| on.then_some(ext))
            .collect();
        ExtensionFilter::Only(merge_extensions(&raw, &self.custom.read(cx).value()))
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

    /// Các nút bật/tắt từng đuôi.
    fn chips(&self, cx: &Context<Self>) -> Vec<Button> {
        RAW_EXTENSIONS
            .iter()
            .enumerate()
            .map(|(index, ext)| {
                Button::new(("ext-chip", index))
                    .outline()
                    .selected(self.selected[index])
                    .label(format!(".{ext}"))
                    .disabled(self.disabled || self.all_files)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.selected[index] = !this.selected[index];
                        cx.notify();
                    }))
            })
            .collect()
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
                    .on_click(cx.listener(|this, _, _, cx| this.set_all(true, cx))),
            )
            .child(
                Button::new("ext-none")
                    .ghost()
                    .xsmall()
                    .label(t.ext_clear_all)
                    .disabled(locked)
                    .on_click(cx.listener(|this, _, _, cx| this.set_all(false, cx))),
            );

        // Nút "Tất cả file", các nút đuôi và ô nhập đuôi khác chung một hàng; hẹp thì xuống dòng.
        Card::new((self.title)(t))
            .icon(Lucide::ListFilter)
            .aside(bulk)
            .child(
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(
                        Button::new("ext-all-files")
                            .outline()
                            .selected(self.all_files)
                            .label(t.ext_all_files)
                            .disabled(disabled)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.all_files = !this.all_files;
                                cx.notify();
                            })),
                    )
                    .children(self.chips(cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(160.))
                            .child(Input::new(&self.custom).disabled(locked)),
                    ),
            )
    }
}
