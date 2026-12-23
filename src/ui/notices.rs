//! Bảng thông báo hệ thống — hiện trong popover khi bấm chuông trên thanh tiêu đề.

use std::time::SystemTime;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{ActiveTheme, Disableable, Icon, Sizable, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::domain::{Lang, Notice, NoticeLevel};
use crate::i18n::{self, Strings};
use crate::state::AppState;

pub struct NoticePanel {
    state: Entity<AppState>,
    _subscription: Subscription,
}

impl NoticePanel {
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let subscription = cx.observe(&state, |_, _, cx| cx.notify());
        Self {
            state,
            _subscription: subscription,
        }
    }
}

impl Render for NoticePanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (lang, notices, unread, syncing) = {
            let state = self.state.read(cx);
            let notices = state.visible_notices();
            let unread: Vec<bool> = notices
                .iter()
                .map(|notice| !state.is_read(notice.id))
                .collect();
            (state.lang(), notices, unread, state.is_syncing())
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
                        Icon::new(Lucide::Bell)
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
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.update(cx, |state, cx| state.refresh(cx));
                    })),
            );

        let rows: Vec<AnyElement> = notices
            .iter()
            .zip(unread)
            .map(|(notice, is_new)| notice_row(notice, is_new, lang, t, cx))
            .collect();

        v_flex()
            .w_full()
            .gap_3()
            .child(header)
            .child(if rows.is_empty() {
                div()
                    .py_4()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(t.notices_empty)
                    .into_any_element()
            } else {
                div()
                    .id("notices-scroll")
                    .max_h(px(380.))
                    .overflow_y_scroll()
                    .child(v_flex().w_full().gap_2().children(rows))
                    .into_any_element()
            })
    }
}

fn notice_row(
    notice: &Notice,
    is_new: bool,
    lang: Lang,
    t: &'static Strings,
    cx: &Context<NoticePanel>,
) -> AnyElement {
    let theme = cx.theme();
    let (color, icon) = match notice.level {
        NoticeLevel::Info => (theme.info, Lucide::Info),
        NoticeLevel::Success => (theme.success, Lucide::CircleCheck),
        NoticeLevel::Warning => (theme.warning, Lucide::TriangleAlert),
        NoticeLevel::Critical => (theme.danger, Lucide::CircleX),
    };
    let id = notice.id;
    let age = notice
        .published_at
        .map(|at| SystemTime::now().duration_since(at).unwrap_or_default());
    let body = notice.body.get(lang);
    let link = notice.link.clone();

    h_flex()
        .w_full()
        .gap_3()
        .items_start()
        .p_3()
        .rounded(theme.radius)
        .border_1()
        .border_color(color.opacity(if is_new { 0.5 } else { 0.25 }))
        .bg(color.opacity(if is_new { 0.12 } else { 0.06 }))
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
                        .when(is_new, |this| {
                            this.child(Tag::primary().small().child(t.notices_new))
                        }),
                )
                .when(!body.is_empty(), |this| {
                    this.child(
                        div()
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .child(body.to_string()),
                    )
                })
                .when_some(age, |this, age| {
                    this.child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(i18n::time_ago(lang, age)),
                    )
                })
                .when_some(link, |this, url| {
                    this.child(
                        h_flex().child(
                            Button::new(("notice-link", id as usize))
                                .link()
                                .xsmall()
                                .icon(Lucide::ExternalLink)
                                .label(t.notices_open_link)
                                .on_click(move |_, _, cx| cx.open_url(&url)),
                        ),
                    )
                }),
        )
        .child(
            Button::new(("notice-dismiss", id as usize))
                .ghost()
                .xsmall()
                .icon(Lucide::X)
                .tooltip(t.notices_dismiss)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state
                        .update(cx, |state, cx| state.dismiss_notice(id, cx));
                })),
        )
        .into_any_element()
}
