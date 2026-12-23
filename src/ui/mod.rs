//! Toàn bộ giao diện GPUI. Chỉ đọc `AppState`, không biết gì về server hay file.

mod actions;
mod brand;
mod cost_badge;
pub(crate) mod layout;
mod notices;
mod screen_view;
mod shell;
mod sidebar;
mod signed_out;
mod title_bar;
mod views;
mod widgets;

pub mod theme;

pub use shell::AppShell;
