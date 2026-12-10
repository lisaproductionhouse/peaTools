//! Màn hình Cài đặt — thông tin tài khoản và cài đặt hệ thống.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{ActiveTheme, Icon, Sizable, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::domain::{Account, Appearance, Lang, XuExpiry};
use crate::i18n::{self, Strings, format_amount};
use crate::state::AppState;
use crate::ui::actions;
use crate::ui::layout;
use crate::ui::widgets::{Card, field, hint};

pub struct SettingsView {
    state: Entity<AppState>,
    _subscription: Subscription,
}

impl SettingsView {
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let subscription = cx.observe(&state, |_, _, cx| cx.notify());
        Self {
            state,
            _subscription: subscription,
        }
    }

    fn account_card(
        &self,
        account: &Account,
        t: &'static Strings,
        cx: &Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();

        let expiry = match account.xu_expiry {
            XuExpiry::Never => t.xu_never.to_owned(),
            XuExpiry::On { year, month, day } => format!("{day:02}/{month:02}/{year}"),
        };
        let balance = |icon: Lucide, color: Hsla, amount: u64, unit: &'static str| {
            h_flex()
                .gap_1p5()
                .items_center()
                .child(Icon::new(icon).small().text_color(color))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(format_amount(amount)),
                )
                .child(div().text_color(theme.muted_foreground).child(unit))
        };

        Card::new(t.settings_card_account)
            .icon(Lucide::UserRound)
            .child(
                v_flex()
                    .w_full()
                    .child(info_row(
                        t.settings_email,
                        div().child(account.email.clone()),
                        true,
                        cx,
                    ))
                    .child(info_row(
                        t.currency_gold,
                        balance(
                            Lucide::Coins,
                            theme.yellow,
                            account.wallet.gold,
                            t.currency_gold,
                        ),
                        true,
                        cx,
                    ))
                    .child(info_row(
                        t.currency_xu,
                        balance(Lucide::Gem, theme.cyan, account.wallet.xu, t.currency_xu),
                        true,
                        cx,
                    ))
                    .child(info_row(
                        t.settings_xu_expiry,
                        div().child(expiry),
                        false,
                        cx,
                    )),
            )
            .child(
                h_flex().w_full().justify_end().child(
                    Button::new("settings-logout")
                        .danger()
                        .icon(Lucide::LogOut)
                        .label(t.settings_logout)
                        .on_click(cx.listener(|this, _, window, cx| {
                            actions::confirm_sign_out(&this.state, window, cx);
                        })),
                ),
            )
            .into_any_element()
    }

    fn system_card(
        &self,
        lang: Lang,
        appearance: Appearance,
        autostart: bool,
        minimize_to_tray: bool,
        t: &'static Strings,
        cx: &Context<Self>,
    ) -> AnyElement {
        // Ngôn ngữ: English | Tiếng Việt | 中文
        let language_tabs = h_flex().child(
            TabBar::new("settings-language")
                .segmented()
                .small()
                .selected_index(lang.index())
                .on_click(cx.listener(|this, index: &usize, _, cx| {
                    if let Some(&lang) = Lang::ALL.get(*index) {
                        actions::change_lang(&this.state, lang, cx);
                    }
                }))
                .children(
                    Lang::ALL
                        .iter()
                        .map(|lang| Tab::new().label(lang.native_name())),
                ),
        );

        // Giao diện: Tối | Sáng
        let appearance_tabs = h_flex().child(
            TabBar::new("settings-appearance")
                .segmented()
                .small()
                .selected_index(appearance.index())
                .on_click(cx.listener(|this, index: &usize, window, cx| {
                    if let Some(&appearance) = Appearance::ALL.get(*index) {
                        actions::change_appearance(&this.state, appearance, window, cx);
                    }
                }))
                .child(Tab::new().icon(Lucide::Moon).label(t.appearance_dark))
                .child(Tab::new().icon(Lucide::Sun).label(t.appearance_light)),
        );

        let autostart_row = toggle_row(
            t.settings_autostart,
            t.settings_autostart_hint,
            Switch::new("settings-autostart")
                .checked(autostart)
                .on_click(cx.listener(|this, checked: &bool, _, cx| {
                    this.state
                        .update(cx, |state, cx| state.set_autostart(*checked, cx));
                })),
            cx,
        );
        let tray_row = toggle_row(
            t.settings_tray,
            t.settings_tray_hint,
            Switch::new("settings-tray")
                .checked(minimize_to_tray)
                .on_click(cx.listener(|this, checked: &bool, _, cx| {
                    this.state
                        .update(cx, |state, cx| state.set_minimize_to_tray(*checked, cx));
                })),
            cx,
        );

        Card::new(t.settings_card_system)
            .icon(Lucide::Settings)
            .child(field(t.settings_language, language_tabs))
            .child(field(t.settings_appearance, appearance_tabs))
            .child(autostart_row)
            .child(tray_row)
            .child(hint(t.settings_mock_note, cx))
            .into_any_element()
    }
}

/// Một dòng `Nhãn ........ Giá trị`.
fn info_row(label: &'static str, value: impl IntoElement, divider: bool, cx: &App) -> AnyElement {
    let theme = cx.theme();

    h_flex()
        .w_full()
        .gap_4()
        .py_2p5()
        .items_center()
        .justify_between()
        .text_sm()
        .when(divider, |this| this.border_b_1().border_color(theme.border))
        .child(
            div()
                .flex_none()
                .text_color(theme.muted_foreground)
                .child(label),
        )
        .child(div().min_w_0().truncate().child(value))
        .into_any_element()
}

/// Một dòng bật/tắt: tiêu đề + mô tả bên trái, công tắc bên phải.
fn toggle_row(
    title: &'static str,
    description: &'static str,
    switch: Switch,
    cx: &App,
) -> AnyElement {
    h_flex()
        .w_full()
        .gap_4()
        .items_center()
        .justify_between()
        .child(
            v_flex()
                .min_w_0()
                .gap_0p5()
                .child(div().text_sm().font_weight(FontWeight::MEDIUM).child(title))
                .child(hint(description, cx)),
        )
        .child(switch)
        .into_any_element()
}

impl Render for SettingsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (lang, appearance, account, autostart, minimize_to_tray) = {
            let state = self.state.read(cx);
            (
                state.lang(),
                state.appearance(),
                state.session().account().cloned(),
                state.autostart(),
                state.minimize_to_tray(),
            )
        };
        let t = i18n::strings(lang);

        v_flex()
            .w_full()
            .gap(layout::SECTION_GAP)
            .children(account.map(|account| self.account_card(&account, t, cx)))
            .child(self.system_card(lang, appearance, autostart, minimize_to_tray, t, cx))
    }
}
