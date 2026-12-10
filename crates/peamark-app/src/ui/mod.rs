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
// Chỉ bài kiểm thử "thanh bên không tràn" (`app::flow_tests`) cần hai hằng này.
#[cfg(test)]
pub(crate) use sidebar::{SIDEBAR_PAD_X, SIDEBAR_WIDTH};
