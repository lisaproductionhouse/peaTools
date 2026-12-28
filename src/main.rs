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
mod platform;
mod services;
mod state;
mod ui;

use gpui_kit::component::TitleBar;
use gpui_kit::*;

use crate::services::Services;
use crate::state::AppState;
use crate::ui::{AppShell, layout};

use std::time::Duration;

fn main() {
    let config = peamark_core::config::default_config_path();
    peamark_core::diag::init(config.with_file_name("peatools.log"));
    install_panic_hook();
    let Some(_instance) = platform::single_instance() else {
        platform::message_box(
            i18n::APP_NAME,
            "PeaTools đang chạy (xem khay hệ thống). / PeaTools is already running.",
        );
        return;
    };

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

            // Dịch vụ: máy chủ và bộ xử lý file. Giao diện, ngôn ngữ theo lần dùng trước.
            let services = Services::new();
            ui::theme::apply_appearance(services.backend.appearance(), None, cx);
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
                // Bật "thu xuống khay" thì nút đóng chỉ ẩn cửa sổ (tác vụ đang chạy vẫn tiếp tục).
                let close_state = state.clone();
                window.on_window_should_close(cx, move |window, cx| {
                    !(close_state.read(cx).minimize_to_tray()
                        && hide_to_tray(&close_state, window, cx))
                });
                cx.new(|cx| AppShell::new(state, services.processor.clone(), window, cx))
            })
            .expect("Không mở được cửa sổ chính");

            cx.activate(true);
        });
}

/// Ẩn cửa sổ và hiện biểu tượng khay tới khi mở lại hoặc thoát. `false`: không tạo được khay.
fn hide_to_tray(state: &Entity<AppState>, window: &mut Window, cx: &mut App) -> bool {
    let t = i18n::strings(state.read(cx).lang());
    let Some(tray) = platform::Tray::show(t.tray_open, t.tray_quit, i18n::APP_NAME) else {
        return false;
    };
    platform::hide_window(window);
    window
        .spawn(cx, async move |cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(200))
                    .await;
                match tray.poll() {
                    Some(platform::TrayAction::Open) => {
                        let _ = cx.update(|window, cx| {
                            platform::show_window(window);
                            window.activate_window();
                            cx.activate(true);
                        });
                        break;
                    }
                    Some(platform::TrayAction::Quit) => {
                        let _ = cx.update(|_, cx| cx.quit());
                        break;
                    }
                    None => {}
                }
            }
        })
        .detach();
    true
}

/// Ghi lỗi nghiêm trọng vào `peatools.log` như bản cũ (bản phát hành không có cửa sổ console).
fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        let thread = std::thread::current();
        let name = thread.name().unwrap_or("?").to_owned();
        peamark_core::diag::log(format!("PANIC ở luồng '{name}': {info}"));
        if name == "main" {
            let path = peamark_core::diag::path().map(|p| p.display().to_string());
            platform::message_box(
                i18n::APP_NAME,
                &format!(
                    "PeaTools gặp lỗi và phải đóng. / PeaTools hit an error and has to close.\n\n{}",
                    path.unwrap_or_default()
                ),
            );
        }
    }));
}
