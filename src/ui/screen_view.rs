//! Vùng nội dung: tiêu đề màn hình (kèm badge chi phí) + thân màn hình.
//! Mỗi màn hình chức năng là một view riêng (xem `views/`); ở đây chỉ chọn view theo `current`.
//! Khoảng cách của vùng nội dung lấy từ `layout` để chỉnh mật độ ở một chỗ.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::{ActiveTheme, Icon, Sizable, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::domain::{Cost, Lang, Screen};
use crate::i18n;

use super::cost_badge::CostBadge;
use super::layout;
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
        // C1 → C1 và LR → LR tính giá "c1_xmp" (cùng giá với màn C1 → XMP), không phải giá LR → C1.
        let priced = if screen == Screen::Preset && self.preset_view.read(cx).mode().has_offsets() {
            Screen::C1XmpMix
        } else {
            screen
        };
        let (lang, cost) = {
            let state = self.state.read(cx);
            (state.lang(), state.cost_of(priced))
        };

        let body = match screen {
            Screen::NleConvert => self.nle_view.clone().into_any_element(),
            Screen::Preset => self.preset_view.clone().into_any_element(),
            Screen::C1XmpMix => self.mix_view.clone().into_any_element(),
            Screen::List => self.list_view.clone().into_any_element(),
            Screen::Files => self.files_view.clone().into_any_element(),
            Screen::Cleanup => self.cleanup_view.clone().into_any_element(),
            Screen::Storage => self.capacity_view.clone().into_any_element(),
            Screen::Settings => self.settings_view.clone().into_any_element(),
        };

        // Toàn bộ chiều cao dành cho vùng làm việc: thông báo hệ thống nằm trong popover của chuông.
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(
                v_flex()
                    .id("content-scroll")
                    .size_full()
                    .p(layout::CONTENT_PADDING)
                    .overflow_y_scrollbar()
                    .child(
                        v_flex()
                            .w_full()
                            .max_w(layout::CONTENT_MAX_WIDTH)
                            .mx_auto()
                            .gap(layout::HEADER_GAP)
                            .child(screen_header(screen, cost, lang, cx))
                            .child(body),
                    ),
            )
            .into_any_element()
    }
}

/// Tiêu đề màn hình: icon, tên, mô tả và badge chi phí (lấy từ state; Cài đặt thì không có badge).
/// Đây là nơi duy nhất hiện chi phí của màn hình — khối thực thi bên dưới không lặp lại badge.
fn screen_header(screen: Screen, cost: Cost, lang: Lang, cx: &App) -> AnyElement {
    let t = i18n::strings(lang);
    let theme = cx.theme();

    h_flex()
        .w_full()
        .gap_3()
        .items_center()
        .justify_between()
        .child(
            h_flex()
                .gap_3()
                .items_center()
                .min_w_0()
                .child(icon_tile(screen_icon(screen), cx))
                .child(
                    v_flex()
                        .min_w_0()
                        .child(
                            div()
                                .text_lg()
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
        .when(screen.shows_cost(), |this| {
            // Preset trừ phí theo từng file được chuyển.
            let unit = (screen == Screen::Preset).then_some(t.cost_per_preset);
            this.child(CostBadge::new(cost, lang).unit(unit))
        })
        .into_any_element()
}

/// Ô icon bo góc, nền nhạt theo màu chủ đạo.
fn icon_tile(icon: Lucide, cx: &App) -> AnyElement {
    let primary = cx.theme().primary;

    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(36.))
        .rounded(px(10.))
        .bg(primary.opacity(0.12))
        .child(Icon::new(icon).with_size(px(20.)).text_color(primary))
        .into_any_element()
}
