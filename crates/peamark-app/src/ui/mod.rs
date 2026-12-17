//! Giao diện egui: các `impl PeaMarkApp` được chia theo vùng màn hình.

pub mod banner;
mod build_list;
mod c1xmp;
mod clean;
mod dialogs;
mod filter;
mod login;
mod nle;
mod pages;
mod preset;
mod settings;
mod sidebar;
mod space;
mod tool_common;
pub mod widgets;

pub(crate) use sidebar::load_logo;
// Chỉ các bài kiểm thử bố cục (`app::flow_tests`) cần các hằng này.
#[cfg(test)]
pub(crate) use settings::{COLUMN_WIDTH as SETTINGS_COLUMN_WIDTH, GUEST_COLUMN_WIDTH as SETTINGS_GUEST_COLUMN_WIDTH};
#[cfg(test)]
pub(crate) use sidebar::{SIDEBAR_PAD_X, SIDEBAR_WIDTH};
