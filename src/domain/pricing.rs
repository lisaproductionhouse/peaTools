//! Chi phí động của từng màn hình — server quyết định, giao diện chỉ hiển thị.

use std::collections::HashMap;

use super::Screen;

/// Giá một lượt chạy. Máy chủ có thể đặt giá lẻ (1.5) và "chỉ trừ Gold".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Price {
    /// Giá × 100.
    pub hundredths: u32,
    /// `false`: trừ Gold hoặc Xu.
    pub gold_only: bool,
}

impl Price {
    /// Giá nguyên, trừ Gold hoặc Xu.
    #[cfg(test)]
    pub const fn mixed(amount: u32) -> Self {
        Self {
            hundredths: amount * 100,
            gold_only: false,
        }
    }

    pub fn amount_text(self) -> String {
        let (whole, fraction) = (self.hundredths / 100, self.hundredths % 100);
        if fraction == 0 {
            whole.to_string()
        } else {
            format!("{whole}.{fraction:02}")
                .trim_end_matches('0')
                .to_owned()
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cost {
    Free,
    /// Giá cho mỗi lượt chạy.
    PerUse(Price),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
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
        let pricing = Pricing::new().with(Screen::NleConvert, Cost::PerUse(Price::mixed(5)));
        assert_eq!(
            pricing.cost_of(Screen::NleConvert),
            Cost::PerUse(Price::mixed(5))
        );
        assert_eq!(Price::mixed(5).amount_text(), "5");
        let half = Price {
            hundredths: 150,
            gold_only: true,
        };
        assert_eq!(half.amount_text(), "1.5");
        assert_eq!(pricing.cost_of(Screen::Preset), Cost::Free);
    }
}
