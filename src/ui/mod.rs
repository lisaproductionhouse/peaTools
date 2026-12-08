//! Toàn bộ giao diện GPUI. Chỉ đọc `AppState`, không biết gì về server hay file.

mod brand;
mod cost_badge;
mod notice_center;
mod screen_view;
mod shell;
mod sidebar;
mod signed_out;
mod title_bar;

pub mod theme;

pub use shell::AppShell;
