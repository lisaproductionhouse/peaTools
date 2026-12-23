//! PeaTools v0.0.1 — điểm vào của ứng dụng.
//!
//! Kiến trúc (tách biệt giao diện / dữ liệu):
//! - `domain`   : kiểu dữ liệu thuần, không phụ thuộc GPUI
//! - `i18n`     : chuỗi giao diện VI / EN / 中文
//! - `services` : trait `Server` (app-api) và `Billed` (trừ phí + xử lý file)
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

use crate::domain::Appearance;
use crate::services::Services;
use crate::state::AppState;
use crate::ui::{AppShell, layout};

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
            // Dịch vụ: máy chủ và bộ xử lý file. Ngôn ngữ theo lần dùng trước.
            let services = Services::new();
            ui::theme::apply_language(services.backend.lang());

            let mut options = TitleBar::window_options();
            if let Some(titlebar) = options.titlebar.as_mut() {
                titlebar.title = Some(i18n::APP_NAME.into());
            }
            // Khung chuẩn 960×640 (xem `ui::layout`). Màn hình nhỏ hơn nữa thì `Bounds::centered`
            // tự thu cửa sổ cho vừa vùng hiển thị (trừ taskbar).
            options.window_bounds = Some(WindowBounds::Windowed(Bounds::centered(
                None,
                layout::WINDOW_DEFAULT,
                cx,
            )));
            options.window_min_size = Some(layout::WINDOW_MIN);

            gpui_kit::open_window(options, cx, move |window, cx| {
                let state = cx.new(|_| AppState::new(services.backend.clone()));
                state.update(cx, |state, cx| state.start(cx));
                cx.new(|cx| AppShell::new(state, services.processor.clone(), window, cx))
            })
            .expect("Không mở được cửa sổ chính");

            cx.activate(true);
        });
}
