//! Chi phí động của từng màn hình — server quyết định, giao diện chỉ hiển thị.

use std::collections::HashMap;

use super::Screen;

/// Server cho phép giá lẻ (vd. 1.5) nên dùng số thực.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cost {
    Free,
    /// Số Gold/Xu cho mỗi lượt chạy.
    PerUse(f64),
    /// Công cụ chỉ trừ Gold (`costs_mode` = "gold").
    PerUseGold(f64),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pricing {
    costs: HashMap<Screen, Cost>,
}

impl Pricing {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with(mut self, screen: Screen, cost: Cost) -> Self {
        self.costs.insert(screen, cost);
        self
    }

    /// Màn hình chưa có trong bảng giá được coi là miễn phí.
    pub fn cost_of(&self, screen: Screen) -> Cost {
        self.costs.get(&screen).copied().unwrap_or(Cost::Free)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_screen_is_free() {
        assert_eq!(Pricing::new().cost_of(Screen::Files), Cost::Free);
    }

    #[test]
    fn with_sets_cost_per_screen() {
        let pricing = Pricing::new().with(Screen::NleConvert, Cost::PerUse(5.0));
        assert_eq!(pricing.cost_of(Screen::NleConvert), Cost::PerUse(5.0));
        assert_eq!(pricing.cost_of(Screen::Preset), Cost::Free);
    }
}
