//! Màn hình Cài đặt — thông tin tài khoản và cài đặt hệ thống.
//!
//! Bố cục gọn để vừa khung 960×640 mà không phải cuộn: thẻ tài khoản là một hàng bốn ô thông tin
//! (nút đăng xuất ở góc phải tiêu đề); thẻ hệ thống gồm hàng "Ngôn ngữ / Giao diện" và hàng hai công
//! tắc, không có dòng mô tả cho từng mục.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{ActiveTheme, Icon, Sizable, h_flex, v_flex};
use gpui_kit::*;

use crate::domain::{Account, Appearance, Lang, XuExpiry};
use crate::i18n::{self, Strings, format_amount};
use crate::state::AppState;
use crate::ui::actions;
use crate::ui::layout;
use crate::ui::widgets::{Card, hint, inline_field};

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

    /// Tài khoản: một hàng bốn ô (email · Gold · Xu · ngày Xu hết hạn); nút đăng xuất nằm ở góc phải
    /// hàng tiêu đề.
    fn account_card(
        &self,
        account: &Account,
        t: &'static Strings,
        cx: &Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let muted = theme.muted_foreground;

        let expiry = match account.xu_expiry {
            XuExpiry::Never => t.xu_never.to_owned(),
            XuExpiry::On { year, month, day } => format!("{day:02}/{month:02}/{year}"),
        };
        // Số dư: icon + số (đơn vị đã nằm ở nhãn của ô).
        let balance = |icon: Lucide, color: Hsla, amount: u64| {
            h_flex()
                .gap_1p5()
                .items_center()
                .child(Icon::new(icon).small().text_color(color))
                .child(format_amount(amount))
        };
        // Một ô thông tin: nhãn mờ ở trên, giá trị ở dưới.
        let stat = |label: &'static str, value: AnyElement| {
            v_flex()
                .min_w_0()
                .gap_0p5()
                .child(div().text_xs().text_color(muted).child(label))
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .truncate()
                        .child(value),
                )
        };

        Card::new(t.settings_card_account)
            .icon(Lucide::UserRound)
            .aside(
                Button::new("settings-logout")
                    .danger()
                    .icon(Lucide::LogOut)
                    .label(t.settings_logout)
                    .on_click(cx.listener(|this, _, window, cx| {
                        actions::confirm_sign_out(&this.state, window, cx);
                    })),
            )
            .child(
                h_flex()
                    .w_full()
                    .gap_x_8()
                    .child(
                        stat(
                            t.settings_email,
                            div().child(account.email.clone()).into_any_element(),
                        )
                        .flex_1(),
                    )
                    .child(
                        stat(
                            t.currency_gold,
                            balance(Lucide::Coins, theme.yellow, account.wallet.gold)
                                .into_any_element(),
                        )
                        .flex_none(),
                    )
                    .child(
                        stat(
                            t.currency_xu,
                            balance(Lucide::Gem, theme.cyan, account.wallet.xu).into_any_element(),
                        )
                        .flex_none(),
                    )
                    .child(
                        stat(t.settings_xu_expiry, div().child(expiry).into_any_element())
                            .flex_none(),
                    ),
            )
            .into_any_element()
    }

    /// Hệ thống: hàng 1 là "Ngôn ngữ" và "Giao diện", hàng 2 là hai công tắc; cuối thẻ là ghi chú
    /// hai công tắc mới chỉ lưu trong ứng dụng.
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

        let autostart_switch = Switch::new("settings-autostart")
            .checked(autostart)
            .on_click(cx.listener(|this, checked: &bool, _, cx| {
                this.state
                    .update(cx, |state, cx| state.set_autostart(*checked, cx));
            }));
        let tray_switch = Switch::new("settings-tray")
            .checked(minimize_to_tray)
            .on_click(cx.listener(|this, checked: &bool, _, cx| {
                this.state
                    .update(cx, |state, cx| state.set_minimize_to_tray(*checked, cx));
            }));

        Card::new(t.settings_card_system)
            .icon(Lucide::Settings)
            .child(
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .items_center()
                    .gap_x_8()
                    .gap_y_2()
                    .child(inline_field(t.settings_language, language_tabs))
                    .child(inline_field(t.settings_appearance, appearance_tabs)),
            )
            .child(
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .items_center()
                    .gap_x_8()
                    .gap_y_2()
                    .child(inline_field(t.settings_autostart, autostart_switch))
                    .child(inline_field(t.settings_tray, tray_switch)),
            )
            .child(hint(t.settings_mock_note, cx))
            .into_any_element()
    }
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
