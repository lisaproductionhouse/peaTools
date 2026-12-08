//! Thanh điều hướng 8 màn hình + thẻ tài khoản (email, số dư, đăng xuất).

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::avatar::Avatar;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::sidebar::{
    Sidebar, SidebarCollapsible, SidebarFooter, SidebarGroup, SidebarHeader, SidebarMenu,
    SidebarMenuItem, SidebarToggleButton,
};
use gpui_kit::component::{ActiveTheme, Icon, Sizable, h_flex, v_flex};
use gpui_kit::*;

use crate::domain::{Account, Cost, Screen};
use crate::i18n::{self, Strings};

use super::screen_view::screen_icon;
use super::shell::AppShell;

impl AppShell {
    pub(super) fn render_sidebar(&self, cx: &Context<Self>) -> AnyElement {
        let (lang, account, costs) = {
            let state = self.state.read(cx);
            (
                state.lang(),
                state.session().account().cloned(),
                Screen::ALL.map(|screen| state.cost_of(screen)),
            )
        };
        let t = i18n::strings(lang);
        let collapsed = self.sidebar_collapsed;
        let current = self.current;

        let menu =
            SidebarMenu::new().children(Screen::ALL.iter().zip(costs).map(|(&screen, cost)| {
                SidebarMenuItem::new(t.nav_label(screen))
                    .icon(screen_icon(screen))
                    .active(current == screen)
                    .suffix(move |_window, cx| nav_cost_hint(cost, cx))
                    .on_click(cx.listener(move |this, _, _, cx| this.select_screen(screen, cx)))
            }));

        let toggle = SidebarToggleButton::new()
            .collapsed(collapsed)
            .on_click(cx.listener(|this, _, _, cx| this.toggle_sidebar(cx)));

        Sidebar::new("main-sidebar")
            .collapsible(SidebarCollapsible::Icon)
            .collapsed(collapsed)
            .w(px(264.))
            .header(SidebarHeader::new().child(toggle))
            .child(SidebarGroup::new(t.nav_group).child(menu))
            .footer(SidebarFooter::new().child(match &account {
                Some(account) => account_card(account, t, collapsed, cx),
                None => div().into_any_element(),
            }))
            .into_any_element()
    }
}

/// Gợi ý chi phí nhỏ ngay trên mục điều hướng: `⚡ 5` (miễn phí thì để trống).
fn nav_cost_hint(cost: Cost, cx: &App) -> AnyElement {
    match cost {
        Cost::Free => div().into_any_element(),
        Cost::PerUse(amount) => h_flex()
            .gap_0p5()
            .items_center()
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(cx.theme().warning)
            .child(Icon::new(Lucide::Zap).xsmall())
            .child(amount.to_string())
            .into_any_element(),
    }
}

fn account_card(
    account: &Account,
    t: &'static Strings,
    collapsed: bool,
    cx: &Context<AppShell>,
) -> AnyElement {
    let theme = cx.theme();

    if collapsed {
        return v_flex()
            .w_full()
            .items_center()
            .gap_2()
            .child(Avatar::new().name(account.email.clone()).small())
            .child(
                Button::new("logout-compact")
                    .ghost()
                    .small()
                    .icon(Lucide::LogOut)
                    .tooltip(t.logout)
                    .on_click(cx.listener(|this, _, window, cx| this.confirm_sign_out(window, cx))),
            )
            .into_any_element();
    }

    v_flex()
        .w_full()
        .gap_3()
        .p_3()
        .rounded(theme.radius_lg)
        .border_1()
        .border_color(theme.sidebar_border)
        .bg(theme.sidebar_accent.opacity(0.5))
        .child(
            h_flex()
                .gap_2()
                .items_center()
                .child(Avatar::new().name(account.email.clone()).small())
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(account.email.clone()),
                ),
        )
        .child(
            v_flex()
                .gap_1p5()
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(t.account_balance),
                )
                .child(
                    h_flex()
                        .gap_2()
                        .child(wallet_chip(
                            Lucide::Coins,
                            account.wallet.gold,
                            t.currency_gold,
                            theme.yellow,
                        ))
                        .child(wallet_chip(
                            Lucide::Gem,
                            account.wallet.xu,
                            t.currency_xu,
                            theme.cyan,
                        )),
                ),
        )
        .child(
            Button::new("logout")
                .outline()
                .small()
                .w_full()
                .icon(Lucide::LogOut)
                .label(t.logout)
                .on_click(cx.listener(|this, _, window, cx| this.confirm_sign_out(window, cx))),
        )
        .into_any_element()
}

/// Ô số dư: `🪙 1,250 Gold`.
fn wallet_chip(icon: Lucide, amount: u64, unit: &'static str, color: Hsla) -> AnyElement {
    h_flex()
        .flex_1()
        .min_w_0()
        .gap_1p5()
        .items_center()
        .px_2()
        .py_1p5()
        .rounded_md()
        .bg(color.opacity(0.14))
        .child(Icon::new(icon).small().text_color(color))
        .child(
            div()
                .truncate()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .child(format!("{} {unit}", i18n::format_amount(amount))),
        )
        .into_any_element()
}
