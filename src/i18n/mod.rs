//! Chuỗi giao diện cho 3 ngôn ngữ (VI / EN / 中文).
//!
//! Mỗi ngôn ngữ là một hằng `Strings` — thiếu chuỗi nào là compiler báo lỗi ngay.
//! Muốn sửa/dịch lại câu chữ: chỉ cần sửa `vi.rs`, `en.rs`, `zh.rs`.

mod en;
mod format;
mod vi;
mod zh;

use crate::domain::{Lang, Screen};

pub use format::{format_amount, time_ago};

pub const APP_NAME: &str = "PeaTools";

pub struct Strings {
    // — Điều hướng —
    pub nav_group: &'static str,
    pub nav_nle_convert: &'static str,
    pub nav_preset: &'static str,
    pub nav_c1_xmp_mix: &'static str,
    pub nav_list: &'static str,
    pub nav_files: &'static str,
    pub nav_cleanup: &'static str,
    pub nav_storage: &'static str,
    pub nav_settings: &'static str,
    // — Mô tả ngắn từng màn hình (nội dung mock, chỉnh thoải mái) —
    pub desc_nle_convert: &'static str,
    pub desc_preset: &'static str,
    pub desc_c1_xmp_mix: &'static str,
    pub desc_list: &'static str,
    pub desc_files: &'static str,
    pub desc_cleanup: &'static str,
    pub desc_storage: &'static str,
    pub desc_settings: &'static str,
    // — Tuỳ chỉnh nhanh —
    pub appearance_dark: &'static str,
    pub appearance_light: &'static str,
    // — Thông báo hệ thống —
    pub notices_title: &'static str,
    pub notices_empty: &'static str,
    pub notices_refresh: &'static str,
    pub notices_dismiss: &'static str,
    pub toast_synced: &'static str,
    pub toast_sync_failed: &'static str,
    // — Thời gian tương đối ({n} = số) —
    pub ago_now: &'static str,
    pub ago_minutes: &'static str,
    pub ago_hours: &'static str,
    pub ago_days: &'static str,
    // — Tài khoản —
    pub account_balance: &'static str,
    pub currency_gold: &'static str,
    pub currency_xu: &'static str,
    pub logout: &'static str,
    pub logout_title: &'static str,
    pub logout_body: &'static str,
    pub cancel: &'static str,
    pub signed_out_title: &'static str,
    pub signed_out_body: &'static str,
    pub signed_out_cta: &'static str,
    // — Chi phí —
    pub cost_free: &'static str,
    pub cost_unit: &'static str,
    // — Vùng làm việc (placeholder) —
    pub workspace_title: &'static str,
    pub workspace_body: &'static str,
}

impl Strings {
    pub fn nav_label(&self, screen: Screen) -> &'static str {
        match screen {
            Screen::NleConvert => self.nav_nle_convert,
            Screen::Preset => self.nav_preset,
            Screen::C1XmpMix => self.nav_c1_xmp_mix,
            Screen::List => self.nav_list,
            Screen::Files => self.nav_files,
            Screen::Cleanup => self.nav_cleanup,
            Screen::Storage => self.nav_storage,
            Screen::Settings => self.nav_settings,
        }
    }

    pub fn screen_desc(&self, screen: Screen) -> &'static str {
        match screen {
            Screen::NleConvert => self.desc_nle_convert,
            Screen::Preset => self.desc_preset,
            Screen::C1XmpMix => self.desc_c1_xmp_mix,
            Screen::List => self.desc_list,
            Screen::Files => self.desc_files,
            Screen::Cleanup => self.desc_cleanup,
            Screen::Storage => self.desc_storage,
            Screen::Settings => self.desc_settings,
        }
    }
}

pub fn strings(lang: Lang) -> &'static Strings {
    match lang {
        Lang::En => &en::STRINGS,
        Lang::Vi => &vi::STRINGS,
        Lang::Zh => &zh::STRINGS,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_has_labels_for_every_screen() {
        for lang in Lang::ALL {
            let t = strings(lang);
            for screen in Screen::ALL {
                assert!(!t.nav_label(screen).is_empty(), "{lang:?} {screen:?} label");
                assert!(
                    !t.screen_desc(screen).is_empty(),
                    "{lang:?} {screen:?} desc"
                );
            }
        }
    }
}
