//! Giao diện egui: các `impl PeaMarkApp` được chia theo vùng màn hình.

pub mod banner;
mod c1xmp;
mod clean;
mod dialogs;
mod filter;
mod login;
mod lrc1;
mod nle;
mod pages;
mod settings;
mod sidebar;
mod space;
mod tool_common;
pub mod widgets;

pub(crate) use sidebar::load_logo;
