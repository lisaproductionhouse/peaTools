//! PeaTools v0.0.1 — điểm vào của ứng dụng.
//!
//! Kiến trúc (tách biệt giao diện / dữ liệu):
//! - `domain`        : kiểu dữ liệu thuần, không phụ thuộc GPUI
//! - `i18n`          : chuỗi giao diện VI / EN / 中文
//! - `services`      : trait `Backend` / `Processor`; `services::live` nối vào logic thật
//! - `state`         : `AppState` — nguồn dữ liệu duy nhất mà giao diện đọc
//! - `jobs`          : `JobController` — chạy tác vụ xử lý file ở luồng nền, báo tiến độ
//! - `ui`            : toàn bộ giao diện GPUI
//! - `peatools-core` : (crate `crates/peatools-core`) server, phiên đăng nhập, logic các công cụ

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
use peatools_core::{config, consts, diag, system};

use crate::services::Services;
use crate::state::AppState;
use crate::ui::{AppShell, layout};

/// Tên file nhật ký chẩn đoán, nằm cạnh file cấu hình (`%APPDATA%\PeaMark\`).
const LOG_FILE_NAME: &str = "peatools.log";

fn main() {
    let config_path = config::default_config_path();
    diag::init(config_path.with_file_name(LOG_FILE_NAME));
    install_panic_hook();
    diag::log(format!(
        "{} {} khởi động",
        consts::APP_NAME,
        consts::APP_VERSION
    ));

    // Cùng file cấu hình với bản cũ nên giữ được đăng nhập đã nhớ; file của bản Python đọc một lần nếu có.
    let services = Services::live(config_path, config::legacy_config_path());
    let preferences = services.backend.preferences();

    // Thao tác trên biểu tượng khay đi về giao diện qua kênh này.
    let (tray_sender, tray_actions) = futures::channel::mpsc::unbounded();
    system::on_tray_action(move |action| {
        // Giao diện đã đóng thì thôi.
        let _ = tray_sender.unbounded_send(action);
    });

    // Chỉ cho một bản chạy cùng lúc, báo bằng ngôn ngữ đã lưu.
    let _instance = match system::acquire_single_instance() {
        Ok(guard) => guard,
        Err(system::AlreadyRunning) => {
            let t = i18n::strings(preferences.lang);
            system::show_message_box(consts::APP_NAME, t.err_already_running);
            return;
        }
    };

    gpui_kit::application()
        // `AllAssets` = toàn bộ bộ icon Lucide, dùng được mọi `gpui_kit::assets::IconName`.
        .with_assets(gpui_kit::assets::AllAssets)
        .run(move |cx| {
            gpui_kit::init(cx);

            // Đóng cửa sổ cuối cùng thì thoát hẳn tiến trình.
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();

            // Giao diện & ngôn ngữ đã lưu.
            ui::theme::apply_appearance(preferences.appearance, None, cx);
            ui::theme::apply_language(preferences.lang);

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
                let shell = cx
                    .new(|cx| AppShell::new(state.clone(), services.processor.clone(), window, cx));
                // Sau khi giao diện đã đăng ký nghe sự kiện: tự đăng nhập và đồng bộ định kỳ.
                state.update(cx, |state, cx| state.start(cx));
                ui::tray::install(state, tray_actions, window, cx);
                shell
            })
            .expect("Không mở được cửa sổ chính");

            cx.activate(true);
        });
}

/// Ghi mọi panic vào nhật ký (bản phát hành không có console). Panic ở luồng giao diện làm app đóng nên hiện
/// thêm hộp thoại chỉ chỗ tìm nhật ký.
fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        let thread = std::thread::current();
        let name = thread.name().unwrap_or("?");
        let place = info.location().map(|l| (l.file(), l.line()));
        diag::log(describe_panic(
            name,
            place,
            info.payload_as_str().unwrap_or("(không rõ nội dung)"),
        ));
        if name == "main" {
            report_fatal_error();
        }
    }));
}

/// Dòng nhật ký cho một panic.
fn describe_panic(thread: &str, place: Option<(&str, u32)>, message: &str) -> String {
    match place {
        Some((file, line)) => format!("PANIC ở luồng '{thread}' tại {file}:{line}: {message}"),
        None => format!("PANIC ở luồng '{thread}': {message}"),
    }
}

/// Hộp thoại "app phải đóng" (hai thứ tiếng vì không chắc đọc được cấu hình lúc đang lỗi). Chạy ở luồng riêng
/// để vòng lặp thông điệp của hộp thoại không đụng tới cửa sổ đang dở dang giữa lúc panic.
fn report_fatal_error() {
    let text = format!(
        "PeaTools gặp lỗi không mong muốn và phải đóng.\nPeaTools hit an unexpected error and has to close.\n\n{}",
        diag::path()
            .map(|p| p.display().to_string())
            .unwrap_or_default()
    );
    let shown = std::thread::Builder::new()
        .name("peatools-fatal".into())
        .spawn(move || system::show_message_box(consts::APP_NAME, &text));
    if let Ok(handle) = shown {
        let _ = handle.join();
    }
}

#[cfg(test)]
mod tests {
    // Không `use super::*`: `gpui_kit::*` có macro `test` riêng sẽ che `#[test]`.
    use super::describe_panic;

    #[test]
    fn panic_lines_name_the_thread_and_place() {
        assert_eq!(
            describe_panic("main", Some(("src/state.rs", 42)), "lỗi"),
            "PANIC ở luồng 'main' tại src/state.rs:42: lỗi"
        );
        assert_eq!(
            describe_panic("peatools-tool", None, "x"),
            "PANIC ở luồng 'peatools-tool': x"
        );
    }
}
