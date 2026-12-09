//! Các màn hình chức năng (mỗi màn hình là một view GPUI riêng, tự giữ state của mình).

mod c1_xmp_mix;
mod nle_convert;
mod preset;
mod settings;

pub use c1_xmp_mix::C1XmpMixView;
pub use nle_convert::NleConvertView;
pub use preset::PresetView;
pub use settings::SettingsView;
