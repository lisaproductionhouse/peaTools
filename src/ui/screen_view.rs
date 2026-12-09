//! Vùng nội dung: tiêu đề màn hình (kèm badge chi phí), khu thông báo và thân màn hình.
//! Thân màn hình hiện là placeholder — các phần sau thay bằng giao diện thật.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::{ActiveTheme, Icon, Sizable, h_flex, v_flex};
use gpui_kit::*;

use crate::domain::{Cost, Lang, Screen};
use crate::i18n;

use super::cost_badge::CostBadge;
use super::shell::AppShell;

/// Biểu tượng của từng màn hình (dùng cho sidebar và tiêu đề).
pub(super) fn screen_icon(screen: Screen) -> Lucide {
    match screen {
        Screen::NleConvert => Lucide::Clapperboard,
        Screen::Preset => Lucide::SlidersHorizontal,
        Screen::C1XmpMix => Lucide::ArrowLeftRight,
        Screen::List => Lucide::ListChecks,
        Screen::Files => Lucide::Files,
        Screen::Cleanup => Lucide::BrushCleaning,
        Screen::Storage => Lucide::HardDrive,
        Screen::Settings => Lucide::Settings,
    }
}

impl AppShell {
    /// Sidebar + nội dung.
    pub(super) fn render_workspace(&self, cx: &Context<Self>) -> AnyElement {
        h_flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(self.render_sidebar(cx))
            .child(self.render_content(cx))
            .into_any_element()
    }

    fn render_content(&self, cx: &Context<Self>) -> AnyElement {
        let screen = self.current;
        let (lang, cost) = {
            let state = self.state.read(cx);
            (state.lang(), state.cost_of(screen))
        };

        let mut page = v_flex()
            .w_full()
            .max_w(px(1120.))
            .mx_auto()
            .gap_5()
            .child(screen_header(screen, cost, lang, cx));
        if self.notices_open {
            page = page.child(self.render_notice_center(cx));
        }
        // Màn hình đã làm thì hiện view thật; còn lại là placeholder (Phần 3).
        let body = match screen {
            Screen::NleConvert => self.nle_view.clone().into_any_element(),
            Screen::Preset => self.preset_view.clone().into_any_element(),
            Screen::C1XmpMix => self.mix_view.clone().into_any_element(),
            Screen::Settings => self.settings_view.clone().into_any_element(),
            Screen::List | Screen::Files | Screen::Cleanup | Screen::Storage => {
                workspace_placeholder(screen, lang, cx)
            }
        };
        page = page.child(body);

        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(
                v_flex()
                    .id("content-scroll")
                    .size_full()
                    .p_6()
                    .overflow_y_scrollbar()
                    .child(page),
            )
            .into_any_element()
    }
}

/// Tiêu đề màn hình: icon, tên, mô tả và badge chi phí (lấy từ state).
fn screen_header(screen: Screen, cost: Cost, lang: Lang, cx: &App) -> AnyElement {
    let t = i18n::strings(lang);
    let theme = cx.theme();

    h_flex()
        .w_full()
        .gap_4()
        .items_center()
        .justify_between()
        .child(
            h_flex()
                .gap_4()
                .items_center()
                .min_w_0()
                .child(icon_tile(screen_icon(screen), false, cx))
                .child(
                    v_flex()
                        .gap_1()
                        .min_w_0()
                        .child(
                            div()
                                .text_2xl()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(t.nav_label(screen)),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(theme.muted_foreground)
                                .child(t.screen_desc(screen)),
                        ),
                ),
        )
        .child(CostBadge::new(cost, lang))
        .into_any_element()
}

/// Thân màn hình tạm thời (placeholder).
fn workspace_placeholder(screen: Screen, lang: Lang, cx: &App) -> AnyElement {
    let t = i18n::strings(lang);
    let theme = cx.theme();

    v_flex()
        .w_full()
        .min_h(px(320.))
        .items_center()
        .justify_center()
        .gap_3()
        .p_8()
        .rounded(theme.radius_lg)
        .border_1()
        .border_dashed()
        .border_color(theme.border)
        .child(icon_tile(screen_icon(screen), true, cx))
        .child(
            div()
                .text_lg()
                .font_weight(FontWeight::SEMIBOLD)
                .child(t.workspace_title),
        )
        .child(
            div()
                .max_w(px(420.))
                .text_center()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child(t.workspace_body),
        )
        .into_any_element()
}

/// Ô icon bo góc, nền nhạt theo màu chủ đạo.
fn icon_tile(icon: Lucide, large: bool, cx: &App) -> AnyElement {
    let primary = cx.theme().primary;
    let (tile, radius) = if large {
        (px(56.), px(16.))
    } else {
        (px(44.), px(12.))
    };

    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(tile)
        .rounded(radius)
        .bg(primary.opacity(0.12))
        .child(Icon::new(icon).large().text_color(primary))
        .into_any_element()
}
