//! Windows: hộp chọn thư mục/file kiểu hệ thống (IFileDialog qua `rfd`), thay cho `filedialog` của Tkinter.
//!
//! Hộp thoại chặn luồng giao diện cho tới khi người dùng chọn hoặc huỷ, như `askdirectory()` của bản Python.

use std::path::{Path, PathBuf};

use super::FileType;

/// `filedialog.askdirectory(title=...)`. Huỷ thì `None`. `start` là thư mục mở sẵn (bỏ qua nếu không tồn tại).
pub fn pick_folder(title: &str, start: &str) -> Option<PathBuf> {
    let mut dialog = rfd::FileDialog::new().set_title(title);
    if Path::new(start).is_dir() {
        dialog = dialog.set_directory(start);
    }
    dialog.pick_folder()
}

/// Thêm các dòng "loại file" vào hộp thoại. Hộp thoại Windows lấy đuôi đầu tiên của dòng đầu làm đuôi mặc định khi lưu
/// (`defaultextension` của Tkinter).
fn with_types(mut dialog: rfd::FileDialog, types: &[FileType<'_>]) -> rfd::FileDialog {
    for (name, exts) in types {
        dialog = dialog.add_filter(*name, *exts);
    }
    dialog
}

/// `filedialog.askopenfilename(title=..., initialfile=..., filetypes=[...])`. Không có `title` thì hệ thống tự đặt
/// ("Open"); `file_name` điền sẵn vào ô tên file.
pub fn pick_file(title: Option<&str>, file_name: Option<&str>, types: &[FileType<'_>]) -> Option<PathBuf> {
    let mut dialog = with_types(rfd::FileDialog::new(), types);
    if let Some(title) = title {
        dialog = dialog.set_title(title);
    }
    if let Some(file_name) = file_name {
        dialog = dialog.set_file_name(file_name);
    }
    dialog.pick_file()
}

/// `filedialog.asksaveasfilename(initialdir=dir, initialfile=file_name, defaultextension=..., filetypes=[...])`. `dir` là
/// thư mục mở sẵn (rỗng hoặc không tồn tại thì để hệ thống chọn). Hỏi trước khi ghi đè file có sẵn (mặc định của hộp
/// thoại Windows).
pub fn pick_save(dir: &str, file_name: &str, types: &[FileType<'_>]) -> Option<PathBuf> {
    let mut dialog = with_types(rfd::FileDialog::new(), types).set_file_name(file_name);
    if Path::new(dir).is_dir() {
        dialog = dialog.set_directory(dir);
    }
    dialog.save_file()
}
