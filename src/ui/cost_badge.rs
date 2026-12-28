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
    unit: Option<&'static str>,
}

impl CostBadge {
    pub fn new(cost: Cost, lang: Lang) -> Self {
        Self {
            cost,
            lang,
            unit: None,
        }
    }

    /// Đơn vị tính phí đứng sau giá (vd. "mỗi preset"); không hiện khi miễn phí.
    pub fn unit(mut self, unit: Option<&'static str>) -> Self {
        self.unit = unit;
        self
    }
}

impl RenderOnce for CostBadge {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = i18n::strings(self.lang);
        let (accent, icon, label) = match self.cost {
            Cost::Free => (cx.theme().success, Lucide::Gift, t.cost_free.to_string()),
            Cost::PerUse(price) => {
                let currency = if price.gold_only { "Gold" } else { t.cost_unit };
                let mut label = format!("{} {currency}", price.amount_text());
                if let Some(unit) = self.unit {
                    label = format!("{label} {unit}");
                }
                (cx.theme().warning, Lucide::Zap, label)
            }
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
