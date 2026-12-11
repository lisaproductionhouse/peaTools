//! PeaTools v0.0.1 — điểm vào của ứng dụng.
//!
//! Kiến trúc (tách biệt giao diện / dữ liệu):
//! - `domain`   : kiểu dữ liệu thuần, không phụ thuộc GPUI
//! - `i18n`     : chuỗi giao diện VI / EN / 中文
//! - `services` : trait `Backend` + `MockBackend` (chỗ nối logic xử lý thật)
//! - `state`    : `AppState` — nguồn dữ liệu duy nhất mà giao diện đọc
//! - `jobs`     : `JobController` — chạy tác vụ xử lý file ở luồng nền, báo tiến độ
//! - `ui`       : toàn bộ giao diện GPUI

// Ẩn cửa sổ console ở bản release trên Windows.
#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

mod domain;
mod i18n;
mod jobs;
mod services;
mod state;
mod ui;

use gpui_kit::component::TitleBar;
use gpui_kit::*;

use crate::domain::{Appearance, Lang};
use crate::services::Services;
use crate::state::AppState;
use crate::ui::AppShell;

fn main() {
    gpui_kit::application()
        // `AllAssets` = toàn bộ bộ icon Lucide, dùng được mọi `gpui_kit::assets::IconName`.
        .with_assets(gpui_kit::assets::AllAssets)
        .run(|cx| {
            gpui_kit::init(cx);

            // Đóng cửa sổ cuối cùng thì thoát hẳn tiến trình.
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();

            // Giao diện & ngôn ngữ mặc định.
            ui::theme::apply_appearance(Appearance::default(), None, cx);
            ui::theme::apply_language(Lang::default());

            // Dịch vụ dữ liệu / xử lý file: hiện là mock, sau này thay bằng bản thật.
            let services = Services::mock();

            let mut options = TitleBar::window_options();
            if let Some(titlebar) = options.titlebar.as_mut() {
                titlebar.title = Some(i18n::APP_NAME.into());
            }
            // Vừa laptop màn hình thấp (1366×768, 1920×1080 ở scale 150%). Màn hình nhỏ hơn
            // nữa thì `Bounds::centered` tự thu cửa sổ cho vừa vùng hiển thị (trừ taskbar).
            options.window_bounds = Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(1120.), px(720.)),
                cx,
            )));
            options.window_min_size = Some(size(px(880.), px(560.)));

            gpui_kit::open_window(options, cx, move |window, cx| {
                let state = cx.new(|_| AppState::new(services.backend.clone()));
                cx.new(|cx| AppShell::new(state, services.processor.clone(), window, cx))
            })
            .expect("Không mở được cửa sổ chính");

            cx.activate(true);
        });
}
