//! Tìm lại file media bị mất khi chuyển project CapCut (`find_media_with_relink`).
//!
//! Đường dẫn trong `draft_content.json` là đường dẫn của máy đã tạo project. Nếu file không còn ở đó, người dùng được
//! hỏi một lần, và câu trả lời được NHỚ suốt phiên chạy của ứng dụng (`relink_folders_map` + `relink_paths` của bản
//! Python): các file khác trong cùng thư mục gốc tự được tìm lại trong thư mục mới, khỏi hỏi lại.

use std::{collections::HashMap, path::Path};

use crate::tools::pathutil;

/// Bộ nhớ relink của một phiên chạy.
#[derive(Debug, Default)]
pub struct Relink {
    /// Thư mục gốc trong project -> thư mục người dùng đã chỉ (chỉ ghi khi hai thư mục khác nhau).
    folders: HashMap<String, String>,
    /// (thư mục gốc, tên file) -> đường dẫn người dùng đã chọn hoặc đã dò ra.
    paths: HashMap<(String, String), String>,
}

fn is_file(path: &str) -> bool {
    Path::new(path).is_file()
}

/// Hộp "Mở file" của Tk (bản Python) trả đường dẫn dùng `/` trên Windows, và chuỗi đó đi tiếp lên server trong
/// `resolved_path`; hộp thoại hệ thống của bản Rust trả `\`. Đổi lại cho khớp với những gì server đã quen nhận.
fn tk_style(path: &str) -> String {
    if cfg!(windows) { forward_slashes(path) } else { path.to_string() }
}

fn forward_slashes(path: &str) -> String {
    path.replace('\\', "/")
}

impl Relink {
    pub fn new() -> Relink {
        Relink::default()
    }

    #[cfg(test)]
    /// Số file đã nhớ (cho kiểm thử và nhật ký).
    pub fn remembered(&self) -> usize {
        self.paths.len()
    }

    /// `find_media_with_relink(path)`: đường dẫn thật của file media.
    ///
    /// Thứ tự: (1) `path` còn đúng; (2) file đã nhớ cho (thư mục, tên) này; (3) tên file đó trong thư mục thay thế đã
    /// nhớ cho thư mục gốc; (4) hỏi người dùng bằng `ask(tên file, đường dẫn gốc)` (trả đường dẫn đã chọn, `None` nếu
    /// họ bỏ qua). Không tìm được thì trả lại `path` nguyên vẹn.
    pub fn find(&mut self, path: &str, ask: impl FnOnce(&str, &str) -> Option<String>) -> String {
        if path.is_empty() {
            return String::new();
        }
        let folder = pathutil::dirname_nt(path);
        let base = pathutil::basename_nt(path);
        if is_file(path) {
            return path.to_string();
        }
        let key = (folder.to_string(), base.to_string());
        if let Some(found) = self.paths.get(&key)
            && is_file(found)
        {
            return found.clone();
        }
        if let Some(relink_folder) = self.folders.get(folder).filter(|dir| !dir.is_empty()) {
            let candidate = pathutil::join_py(relink_folder, base);
            if is_file(&candidate) {
                self.paths.insert(key, candidate.clone());
                return candidate;
            }
        }
        match ask(base, path).map(|picked| tk_style(&picked)).filter(|picked| !picked.is_empty() && is_file(picked)) {
            Some(picked) => {
                let picked_folder = pathutil::dirname_nt(&picked);
                if picked_folder != folder {
                    self.folders.insert(folder.to_string(), picked_folder.to_string());
                }
                self.paths.insert(key, picked.clone());
                picked
            }
            None => path.to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::Cell, fs};

    use super::*;

    fn text(path: &Path) -> String {
        path.to_string_lossy().into_owned()
    }

    #[test]
    fn an_existing_file_is_returned_without_asking() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.mp4");
        fs::write(&file, "x").unwrap();
        let mut relink = Relink::new();
        let found = relink.find(&text(&file), |_, _| panic!("không được hỏi"));
        assert_eq!(found, text(&file));
        assert_eq!(relink.remembered(), 0);
        assert_eq!(relink.find("", |_, _| panic!("không được hỏi")), "");
    }

    #[test]
    fn a_missing_file_asks_once_and_remembers_the_answer() {
        let dir = tempfile::tempdir().unwrap();
        let moved = dir.path().join("moved");
        fs::create_dir(&moved).unwrap();
        let picked = moved.join("a.mp4");
        fs::write(&picked, "x").unwrap();

        let original = "C:/Footage/Day1/a.mp4";
        let asked = Cell::new(0);
        let mut relink = Relink::new();
        let answer = text(&picked);
        let found = relink.find(original, |base, orig| {
            asked.set(asked.get() + 1);
            assert_eq!((base, orig), ("a.mp4", original));
            Some(answer.clone())
        });
        assert_eq!(found, picked.to_string_lossy());
        assert_eq!(asked.get(), 1);
        assert_eq!(relink.remembered(), 1);

        // Lần sau: cùng file thì dùng bộ nhớ, không hỏi.
        let again = relink.find(original, |_, _| panic!("không được hỏi lại"));
        assert_eq!(again, picked.to_string_lossy());
    }

    #[test]
    fn other_files_of_the_same_folder_are_found_in_the_chosen_folder() {
        let dir = tempfile::tempdir().unwrap();
        let moved = dir.path().join("moved");
        fs::create_dir(&moved).unwrap();
        fs::write(moved.join("a.mp4"), "x").unwrap();
        fs::write(moved.join("b.mp4"), "x").unwrap();

        let mut relink = Relink::new();
        let first = text(&moved.join("a.mp4"));
        relink.find("C:/Footage/Day1/a.mp4", |_, _| Some(first.clone()));

        // b.mp4 cùng thư mục gốc: dò thấy trong thư mục đã nhớ, ghép bằng `os.path.join` kiểu Windows.
        let found = relink.find("C:/Footage/Day1/b.mp4", |_, _| panic!("không được hỏi"));
        assert_eq!(found, pathutil::join_py(&text(&moved), "b.mp4"));
        assert_eq!(relink.remembered(), 2);

        // Thư mục gốc khác thì phải hỏi lại.
        let asked = Cell::new(false);
        let missing = relink.find("C:/Footage/Day2/c.mp4", |_, _| {
            asked.set(true);
            None
        });
        assert!(asked.get());
        assert_eq!(missing, "C:/Footage/Day2/c.mp4");
    }

    #[test]
    fn cancelling_or_picking_a_non_file_returns_the_original_path() {
        let dir = tempfile::tempdir().unwrap();
        let mut relink = Relink::new();
        assert_eq!(relink.find("C:/x/a.mp4", |_, _| None), "C:/x/a.mp4");
        assert_eq!(relink.find("C:/x/a.mp4", |_, _| Some(String::new())), "C:/x/a.mp4");
        // Chọn một thư mục hay file không có thật cũng như bỏ qua.
        assert_eq!(relink.find("C:/x/a.mp4", |_, _| Some(text(dir.path()))), "C:/x/a.mp4");
        assert_eq!(relink.find("C:/x/a.mp4", |_, _| Some(text(&dir.path().join("khong_co")))), "C:/x/a.mp4");
        assert_eq!(relink.remembered(), 0, "không nhớ gì khi chưa chọn được file");
    }

    #[test]
    fn picking_a_file_in_the_original_folder_does_not_remember_a_folder_mapping() {
        // Thư mục gốc kiểu POSIX của chính máy này: file `a.mp4` không có, nhưng `other.mp4` ở cùng thư mục thì có.
        let dir = tempfile::tempdir().unwrap();
        let other = dir.path().join("other.mp4");
        fs::write(&other, "x").unwrap();
        let original = text(&dir.path().join("a.mp4"));

        let mut relink = Relink::new();
        let picked = text(&other);
        let found = relink.find(&original, |_, _| Some(picked.clone()));
        assert_eq!(found, picked);
        // Không có ánh xạ thư mục, nên file khác cùng thư mục không tự được tìm thấy mà phải hỏi.
        let asked = Cell::new(false);
        relink.find(&text(&dir.path().join("b.mp4")), |_, _| {
            asked.set(true);
            None
        });
        assert!(asked.get());
    }

    #[test]
    fn a_remembered_path_that_disappeared_is_asked_again() {
        let dir = tempfile::tempdir().unwrap();
        let picked = dir.path().join("a.mp4");
        fs::write(&picked, "x").unwrap();
        let mut relink = Relink::new();
        let answer = text(&picked);
        relink.find("C:/x/a.mp4", |_, _| Some(answer.clone()));
        fs::remove_file(&picked).unwrap();

        let asked = Cell::new(false);
        let found = relink.find("C:/x/a.mp4", |_, _| {
            asked.set(true);
            None
        });
        assert!(asked.get());
        assert_eq!(found, "C:/x/a.mp4");
    }

    #[test]
    fn tk_style_paths_use_forward_slashes() {
        assert_eq!(forward_slashes(r"D:\Media\a.mp4"), "D:/Media/a.mp4");
        assert_eq!(forward_slashes("D:/Media/a.mp4"), "D:/Media/a.mp4");
        if cfg!(windows) {
            assert_eq!(tk_style(r"D:\Media"), "D:/Media");
        } else {
            assert_eq!(tk_style(r"D:\Media"), r"D:\Media");
        }
    }
}
