// main.rs — điểm khởi động app desktop.
//
// Giai đoạn 5 trong lộ trình (khay hệ thống, tự khởi động cùng Windows,
// chặn chạy nhiều bản, title bar theo theme) CHƯA có ở đây — cố tình để
// sau, đúng thứ tự đã bàn (cốt lõi trước, tích hợp sâu sau). Chỗ để thêm
// khi tới lượt: gọi thêm .plugin(tauri_plugin_autostart::init(...)) và
// .plugin(tauri_plugin_single_instance::init(...)) ngay trong builder bên
// dưới, cộng thêm code khay hệ thống (tray) trong hàm setup().
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// ^ Ẩn cửa sổ console đen chạy nền cùng app ở bản release trên Windows —
// quy ước chuẩn của Tauri, không có dòng này app vẫn chạy đúng, chỉ xấu.

mod commands;

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_http::init())
        .invoke_handler(tauri::generate_handler![
            commands::fs_ops::scan_directory,
            commands::fs_ops::copy_files,
            commands::fs_ops::move_files_to_folder,
            commands::fs_ops::rename_file,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
