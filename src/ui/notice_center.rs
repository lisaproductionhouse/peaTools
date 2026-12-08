//! Khu "Thông báo hệ thống" — danh sách thông báo từ server, có ẩn từng mục và làm mới.

use std::time::SystemTime;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{ActiveTheme, Disableable, Icon, Sizable, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::domain::{Lang, Notice, NoticeLevel};
use crate::i18n::{self, Strings};

use super::shell::AppShell;

impl AppShell {
    pub(super) fn render_notice_center(&self, cx: &Context<Self>) -> AnyElement {
        let (lang, notices, syncing) = {
            let state = self.state.read(cx);
            (state.lang(), state.visible_notices(), state.is_syncing())
        };
        let t = i18n::strings(lang);
        let theme = cx.theme();

        let header = h_flex()
            .w_full()
            .gap_3()
            .items_center()
            .justify_between()
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        Icon::new(Lucide::Megaphone)
                            .small()
                            .text_color(theme.muted_foreground),
                    )
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(t.notices_title),
                    )
                    .child(Tag::secondary().small().child(notices.len().to_string())),
            )
            .child(
                Button::new("notices-refresh")
                    .ghost()
                    .small()
                    .icon(Lucide::RefreshCw)
                    .label(t.notices_refresh)
                    .loading(syncing)
                    .disabled(syncing)
                    .on_click(cx.listener(|this, _, _, cx| this.refresh(cx))),
            );

        let rows: Vec<AnyElement> = notices
            .iter()
            .map(|notice| notice_row(notice, lang, t, cx))
            .collect();

        v_flex()
            .w_full()
            .gap_3()
            .p_4()
            .rounded(theme.radius_lg)
            .border_1()
            .border_color(theme.border)
            .bg(theme.muted.opacity(0.3))
            .child(header)
            .children(rows)
            .when(notices.is_empty(), |this| {
                this.child(
                    div()
                        .py_2()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child(t.notices_empty),
                )
            })
            .into_any_element()
    }
}

fn notice_row(
    notice: &Notice,
    lang: Lang,
    t: &'static Strings,
    cx: &Context<AppShell>,
) -> AnyElement {
    let theme = cx.theme();
    let (color, icon) = match notice.level {
        NoticeLevel::Info => (theme.info, Lucide::Info),
        NoticeLevel::Success => (theme.success, Lucide::CircleCheck),
        NoticeLevel::Warning => (theme.warning, Lucide::TriangleAlert),
        NoticeLevel::Critical => (theme.danger, Lucide::CircleX),
    };
    let id = notice.id;
    let age = SystemTime::now()
        .duration_since(notice.published_at)
        .unwrap_or_default();

    h_flex()
        .w_full()
        .gap_3()
        .items_start()
        .p_3()
        .rounded(theme.radius)
        .border_1()
        .border_color(color.opacity(0.3))
        .bg(color.opacity(0.08))
        .child(
            div()
                .pt_0p5()
                .child(Icon::new(icon).small().text_color(color)),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap_0p5()
                .child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(notice.title.get(lang).to_string()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(i18n::time_ago(lang, age)),
                        ),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child(notice.body.get(lang).to_string()),
                ),
        )
        .child(
            Button::new(("notice-dismiss", id as usize))
                .ghost()
                .xsmall()
                .icon(Lucide::X)
                .tooltip(t.notices_dismiss)
                .on_click(cx.listener(move |this, _, _, cx| this.dismiss_notice(id, cx))),
        )
        .into_any_element()
}
