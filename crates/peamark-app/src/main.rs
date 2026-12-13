//! PeaTools (bản Rust): bộ công cụ cho nhiếp ảnh gia và dựng phim.
//!
//! `peamark-core` giữ toàn bộ nghiệp vụ và luồng kết nối máy chủ PHP (đã kiểm thử); crate này là giao diện egui và các
//! phần phụ thuộc Windows (chạy một bản duy nhất, khay hệ thống, khởi động cùng Windows).

// Bản phát hành trên Windows không mở cửa sổ console; bản debug giữ console để xem log.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod platform;
mod theme;
mod tools;
mod ui;
mod window;
mod worker;

use eframe::egui;
use peamark_core::{
    config::{self, LocalConfig},
    consts::{APP_NAME, APP_VERSION},
    diag,
    i18n::tr,
    session::Session,
};

/// Tên file nhật ký chẩn đoán, nằm cạnh file cấu hình (`%APPDATA%\PeaMark\`).
const LOG_FILE_NAME: &str = "peatools.log";

fn main() -> eframe::Result {
    // Phải đứng đầu: các phép đo màn hình và hộp thoại sớm bên dưới cần chế độ DPI đã được đặt.
    platform::init_dpi_awareness();

    let config_path = config::default_config_path();
    let legacy_path = config::legacy_config_path();

    diag::init(config_path.with_file_name(LOG_FILE_NAME));
    install_panic_hook();
    diag::log(format!("{APP_NAME} {APP_VERSION} khởi động"));

    // Chỉ cho một bản chạy cùng lúc (mutex), báo bằng ngôn ngữ đã lưu như bản Python báo bằng tiếng Việt.
    let _instance = match platform::acquire_single_instance() {
        Ok(guard) => guard,
        Err(platform::AlreadyRunning) => {
            let lang = LocalConfig::load_with_legacy(&config_path, legacy_path.as_deref()).lang;
            platform::show_message_box(tr(lang, "dlg_info"), tr(lang, "msg_already_running"));
            return Ok(());
        }
    };

    let session = Session::load(config_path, legacy_path);

    let geometry = window::initial_geometry(platform::primary_work_area());
    let icon = egui::IconData { rgba: platform::icon::rgba(32), width: 32, height: 32 };
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(format!("{APP_NAME} {APP_VERSION}"))
        .with_inner_size(geometry.inner_size)
        .with_min_inner_size(window::MIN_SIZE)
        .with_icon(icon);
    if let Some(position) = geometry.position {
        viewport = viewport.with_position(position);
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };

    eframe::run_native(APP_NAME, options, Box::new(move |cc| Ok(Box::new(app::PeaMarkApp::new(cc, session)))))
}

/// Ghi mọi panic vào nhật ký (bản phát hành không có console nên nếu không thì mất dấu). Panic ở luồng chính (luồng giao
/// diện) làm app đóng, nên còn hiện hộp thoại chỉ chỗ tìm nhật ký; panic ở luồng nền hoặc đã được `worker` bắt (công cụ
/// được mở khoá lại), hoặc chỉ làm luồng đó dừng, không đáng làm phiền người dùng.
fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        let thread = std::thread::current();
        let name = thread.name().unwrap_or("?");
        let place = info.location().map(|l| (l.file(), l.line()));
        diag::log(describe_panic(name, place, info.payload_as_str().unwrap_or("(không rõ nội dung)")));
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

/// Hộp thoại "app phải đóng" (hai thứ tiếng vì không chắc đọc được cấu hình lúc đang lỗi). Chạy ở luồng riêng: vòng lặp
/// thông điệp của hộp thoại không được đụng tới cửa sổ chính đang dở dang giữa lúc panic.
fn report_fatal_error() {
    let text = format!(
        "PeaTools gặp lỗi không mong muốn và phải đóng.\nPeaTools hit an unexpected error and has to close.\n\n{}",
        diag::path().map(|p| p.display().to_string()).unwrap_or_default()
    );
    let shown = std::thread::Builder::new().name("peatools-fatal".into()).spawn(move || {
        platform::show_message_box(APP_NAME, &text);
    });
    if let Ok(handle) = shown {
        let _ = handle.join();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panic_lines_name_the_thread_and_place() {
        assert_eq!(
            describe_panic("main", Some(("src/app.rs", 42)), "lỗi"),
            "PANIC ở luồng 'main' tại src/app.rs:42: lỗi"
        );
        assert_eq!(describe_panic("peamark-tool", None, "x"), "PANIC ở luồng 'peamark-tool': x");
    }
}
