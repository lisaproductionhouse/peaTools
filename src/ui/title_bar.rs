//! Thanh tiêu đề: logo, phiên bản, chuyển nhanh ngôn ngữ / giao diện, chuông thông báo.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::badge::Badge;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::popover::Popover;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{Sizable, TitleBar, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::domain::{Appearance, Lang};
use crate::i18n;

use super::brand::logo_tile;
use super::shell::AppShell;

impl AppShell {
    pub(super) fn render_title_bar(&self, cx: &Context<Self>) -> AnyElement {
        let (lang, appearance, unread, signed_in) = {
            let state = self.state.read(cx);
            (
                state.lang(),
                state.appearance(),
                state.unread_count(),
                state.session().is_signed_in(),
            )
        };
        let t = i18n::strings(lang);

        // Trái: logo + tên + phiên bản.
        let brand = h_flex()
            .gap_2()
            .items_center()
            .pl_3()
            .child(logo_tile(px(22.), cx))
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(i18n::APP_NAME),
            )
            .child(
                Tag::secondary()
                    .small()
                    .child(concat!("v", env!("CARGO_PKG_VERSION"))),
            );

        // Phải: EN | VI | 中文
        let language_switch = TabBar::new("language-switch")
            .segmented()
            .small()
            .selected_index(lang.index())
            .on_click(cx.listener(|this, index: &usize, _window, cx| {
                if let Some(&lang) = Lang::ALL.get(*index) {
                    this.set_lang(lang, cx);
                }
            }))
            .children(Lang::ALL.iter().map(|lang| Tab::new().label(lang.tag())));

        // Phải: Tối | Sáng
        let appearance_switch = TabBar::new("appearance-switch")
            .segmented()
            .small()
            .selected_index(appearance.index())
            .on_click(cx.listener(|this, index: &usize, window, cx| {
                if let Some(&appearance) = Appearance::ALL.get(*index) {
                    this.set_appearance(appearance, window, cx);
                }
            }))
            .child(Tab::new().icon(Lucide::Moon).label(t.appearance_dark))
            .child(Tab::new().icon(Lucide::Sun).label(t.appearance_light));

        let quick_settings = h_flex()
            .gap_3()
            .items_center()
            .pr_3()
            .child(div().flex_none().child(language_switch))
            .child(div().flex_none().child(appearance_switch))
            .when(signed_in, |this| {
                // Chuông + số thông báo chưa đọc; bấm vào mở bảng thông báo dạng popover.
                this.child(
                    Badge::new().count(unread).child(
                        Popover::new("notices-popover")
                            .anchor(Anchor::TopRight)
                            .open(self.notices_open)
                            .on_open_change(cx.listener(|this, open: &bool, _, cx| {
                                this.set_notices_open(*open, cx);
                            }))
                            .trigger(
                                Button::new("notices-bell")
                                    .ghost()
                                    .small()
                                    .icon(Lucide::Bell)
                                    .tooltip(t.notices_title),
                            )
                            .w(px(440.))
                            .child(self.notice_panel.clone()),
                    ),
                )
            });

        TitleBar::new()
            .child(brand)
            .child(quick_settings)
            .into_any_element()
    }
}
