//! Badge chi phí động: `⚡ 5 Gold/Xu` hoặc `MIỄN PHÍ`.
//! Chỉ hiện ở tiêu đề màn hình — khối thực thi phía dưới không lặp lại badge này.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{ActiveTheme, Icon, Sizable, h_flex};
use gpui_kit::*;

use crate::domain::{Cost, Lang};
use crate::i18n;

#[derive(IntoElement)]
pub struct CostBadge {
    cost: Cost,
    lang: Lang,
}

impl CostBadge {
    pub fn new(cost: Cost, lang: Lang) -> Self {
        Self { cost, lang }
    }
}

impl RenderOnce for CostBadge {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = i18n::strings(self.lang);
        let (accent, icon, label) = match self.cost {
            Cost::Free => (cx.theme().success, Lucide::Gift, t.cost_free.to_string()),
            Cost::PerUse(amount) => (
                cx.theme().warning,
                Lucide::Zap,
                format!("{} {}", i18n::format_cost(amount), t.cost_unit),
            ),
            Cost::PerUseGold(amount) => (
                cx.theme().warning,
                Lucide::Zap,
                format!("{} Gold", i18n::format_cost(amount)),
            ),
        };

        h_flex()
            .flex_none()
            .gap_1p5()
            .items_center()
            .px_3()
            .py_0p5()
            .rounded_full()
            .border_1()
            .border_color(accent.opacity(0.4))
            .bg(accent.opacity(0.14))
            .text_color(accent)
            .text_sm()
            .font_weight(FontWeight::SEMIBOLD)
            .child(Icon::new(icon).small())
            .child(label)
    }
}
