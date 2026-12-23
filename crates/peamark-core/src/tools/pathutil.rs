//! Hàm đường dẫn và duyệt thư mục cho đúng hành vi của `os`, `os.path` và `shutil` trong Python.

use std::{
    cmp::Ordering,
    collections::HashSet,
    fs, io,
    path::{Component, Path, PathBuf},
    time::UNIX_EPOCH,
};

/// `os.path.splitext` của Windows (`ntpath`): cả `/` và `\` là dấu phân cách; dấu chấm đứng đầu tên không tính là đuôi
/// (`".bashrc"` -> `(".bashrc", "")`, `"a.b.c"` -> `("a.b", ".c")`, `"a."` -> `("a", ".")`).
pub fn splitext(p: &str) -> (&str, &str) {
    let sep = p.rfind(['/', '\\']);
    if let Some(dot) = p.rfind('.') {
        let after_sep = sep.map_or(0, |s| s + 1);
        let dot_is_in_name = sep.is_none_or(|s| dot > s);
        if dot_is_in_name && p[after_sep..dot].chars().any(|c| c != '.') {
            return (&p[..dot], &p[dot..]);
        }
    }
    (p, "")
}

/// Đuôi file viết thường kèm dấu chấm (`os.path.splitext(name)[1].lower()`).
pub fn ext_lower(name: &str) -> String {
    splitext(name).1.to_lowercase()
}

/// Tên file không đuôi, viết thường (`os.path.splitext(name)[0].lower()`).
pub fn stem_lower(name: &str) -> String {
    splitext(name).0.to_lowercase()
}

/// `os.path.normpath` theo từng thành phần: bỏ `.` và dấu phân cách thừa, gộp `..` với thư mục đứng trước nó.
pub fn normpath(p: &Path) -> PathBuf {
    let mut out: Vec<Component> = Vec::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => match out.last() {
                Some(Component::Normal(_)) => {
                    out.pop();
                }
                // ".." ở gốc thì bỏ (`normpath("C:\\..")` == "C:\\").
                Some(Component::RootDir) | Some(Component::Prefix(_)) => {}
                _ => out.push(c),
            },
            other => out.push(other),
        }
    }
    if out.is_empty() { PathBuf::from(".") } else { out.iter().collect() }
}

/// Tên file của một đường dẫn dưới dạng chuỗi (`os.path.basename`).
pub fn basename(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Dấu phân cách đường dẫn của `ntpath` (Windows): cả `/` lẫn `\`.
const NT_SEPS: [char; 2] = ['/', '\\'];

/// `ntpath.splitroot(p)` (Python 3.12): (ổ đĩa hoặc UNC, gốc, phần còn lại). Ba phần nối lại đúng bằng `p`.
///
/// Làm trên chuỗi, không phụ thuộc hệ điều hành đang chạy, vì đường dẫn trong project CapCut là chuỗi của máy đã tạo nó
/// (`C:/Users/...`, `D:\Footage\...`, `/Users/...`).
pub fn splitroot_nt(p: &str) -> (&str, &str, &str) {
    let is_sep = |c: char| NT_SEPS.contains(&c);
    let mut chars = p.chars();
    let (Some(c0), c1) = (chars.next(), chars.next()) else {
        return ("", "", p);
    };
    if is_sep(c0) {
        if c1.is_some_and(is_sep) {
            // UNC (`\\server\share`, `\\?\UNC\server\share`) hoặc thiết bị (`\\.\dev`, `\\?\C:`).
            let head: String = p.chars().take(8).map(|c| if c == '/' { '\\' } else { c }).collect();
            let start = if head.to_uppercase() == "\\\\?\\UNC\\" { 8 } else { 2 };
            let find_sep = |from: usize| p.get(from..).and_then(|rest| rest.find(NT_SEPS)).map(|i| i + from);
            let Some(index) = find_sep(start) else {
                return (p, "", "");
            };
            let Some(index2) = find_sep(index + 1) else {
                return (p, "", "");
            };
            (&p[..index2], &p[index2..index2 + 1], &p[index2 + 1..])
        } else {
            ("", &p[..1], &p[1..])
        }
    } else if c1 == Some(':') {
        let drive_len = c0.len_utf8() + 1;
        if p[drive_len..].chars().next().is_some_and(is_sep) {
            (&p[..drive_len], &p[drive_len..drive_len + 1], &p[drive_len + 1..])
        } else {
            (&p[..drive_len], "", &p[drive_len..])
        }
    } else {
        ("", "", p)
    }
}

/// `ntpath.split(p)`: (phần thư mục, tên cuối). Phần thư mục bỏ dấu phân cách ở cuối, trừ khi chỉ còn gốc.
pub fn split_nt(p: &str) -> (&str, &str) {
    let (drive, root, rest) = splitroot_nt(p);
    let cut = rest.rfind(NT_SEPS).map_or(0, |i| i + 1);
    let (head, tail) = rest.split_at(cut);
    let trimmed = head.trim_end_matches(NT_SEPS);
    let head = if trimmed.is_empty() { head } else { trimmed };
    (&p[..drive.len() + root.len() + head.len()], tail)
}

/// `ntpath.dirname(p)` (rỗng nếu `p` không có thư mục).
pub fn dirname_nt(p: &str) -> &str {
    split_nt(p).0
}

/// `ntpath.basename(p)`.
pub fn basename_nt(p: &str) -> &str {
    split_nt(p).1
}

/// `ntpath.join(a, b)`: nối `b` vào `a` bằng `\` (thêm dấu phân cách nếu `a` chưa có), như `os.path.join` trên Windows.
pub fn join_nt(a: &str, b: &str) -> String {
    let (mut drive, mut root, mut path) = {
        let (d, r, p) = splitroot_nt(a);
        (d.to_string(), r.to_string(), p.to_string())
    };
    let (b_drive, b_root, b_path) = splitroot_nt(b);
    let mut relative = true;
    if !b_root.is_empty() {
        // `b` tuyệt đối: thay hẳn phần đường dẫn (và ổ đĩa nếu `b` có ổ đĩa).
        if !b_drive.is_empty() || drive.is_empty() {
            drive = b_drive.to_string();
        }
        root = b_root.to_string();
        path = b_path.to_string();
        relative = false;
    } else if !b_drive.is_empty() && b_drive != drive {
        if b_drive.to_lowercase() != drive.to_lowercase() {
            // Khác ổ đĩa: bỏ hẳn `a`.
            drive = b_drive.to_string();
            root = String::new();
            path = b_path.to_string();
            relative = false;
        } else {
            drive = b_drive.to_string();
        }
    }
    if relative {
        if !path.is_empty() && !path.ends_with(NT_SEPS) {
            path.push('\\');
        }
        path.push_str(b_path);
    }
    // Thêm dấu phân cách giữa UNC và đường dẫn tương đối.
    if !path.is_empty() && root.is_empty() && !drive.is_empty() && !drive.ends_with([':', '/', '\\']) {
        return format!("{drive}\\{path}");
    }
    format!("{drive}{root}{path}")
}

/// `os.path.join(a, b)` của hệ điều hành đang chạy: kiểu Windows (`ntpath`) trên Windows, kiểu POSIX ở nơi khác (để
/// test chạy được trên Linux). Dùng khi chuỗi nối được dùng để mở file hoặc gửi đi y như Python.
pub fn join_py(a: &str, b: &str) -> String {
    #[cfg(windows)]
    {
        join_nt(a, b)
    }
    #[cfg(not(windows))]
    {
        if b.starts_with('/') {
            b.to_string()
        } else if a.is_empty() || a.ends_with('/') {
            format!("{a}{b}")
        } else {
            format!("{a}/{b}")
        }
    }
}

/// `os.path.abspath(p)`: đường dẫn tuyệt đối đã chuẩn hoá (không đi theo symlink).
pub fn abspath(p: &Path) -> PathBuf {
    normpath(&std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf()))
}

/// Số điểm mã Unicode của chuỗi, như `len()` của Python.
pub fn py_len(s: &str) -> usize {
    s.chars().count()
}

/// Kiểu của một mục thư mục như `DirEntry.is_dir()` / `is_file()` của Python (đi theo symlink).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EntryKind {
    pub is_dir: bool,
    pub is_file: bool,
    /// Bản thân mục là symlink hoặc junction (không đi vào khi duyệt).
    pub is_link: bool,
}

pub fn entry_kind(entry: &fs::DirEntry) -> EntryKind {
    let Ok(ft) = entry.file_type() else {
        return EntryKind { is_dir: false, is_file: false, is_link: false };
    };
    if ft.is_symlink() {
        // Python: `is_dir()` theo symlink; symlink hỏng thì cả hai đều sai.
        return match fs::metadata(entry.path()) {
            Ok(m) => EntryKind { is_dir: m.is_dir(), is_file: m.is_file(), is_link: true },
            Err(_) => EntryKind { is_dir: false, is_file: false, is_link: true },
        };
    }
    EntryKind { is_dir: ft.is_dir(), is_file: ft.is_file(), is_link: false }
}

/// `os.walk(top)` (từ trên xuống, không đi theo symlink).
///
/// `visit(root, dirs, files)` được gọi cho từng thư mục; sửa `dirs` để bỏ qua thư mục con (như `dirs[:] = ...`);
/// trả `false` để dừng cả cuộc duyệt. Thư mục không đọc được thì bỏ qua im lặng (như `onerror=None`).
///
/// Khác Python: junction của Windows cũng không được đi vào (Rust coi như symlink); Python đi vào.
pub fn walk(top: &Path, mut visit: impl FnMut(&Path, &mut Vec<String>, &[String]) -> bool) {
    let mut stack = vec![top.to_path_buf()];
    while let Some(root) = stack.pop() {
        let Ok(read_dir) = fs::read_dir(&root) else { continue };
        let mut dirs: Vec<String> = Vec::new();
        let mut files: Vec<String> = Vec::new();
        let mut linked: HashSet<String> = HashSet::new();
        let mut failed = false;
        for entry in read_dir {
            let Ok(entry) = entry else {
                failed = true;
                break;
            };
            let name = entry.file_name().to_string_lossy().into_owned();
            let kind = entry_kind(&entry);
            if kind.is_dir {
                if kind.is_link {
                    linked.insert(name.clone());
                }
                dirs.push(name);
            } else {
                files.push(name);
            }
        }
        if failed {
            continue; // Python bỏ qua cả thư mục khi việc đọc dở chừng bị lỗi.
        }
        if !visit(&root, &mut dirs, &files) {
            return;
        }
        // Đẩy ngược để lấy ra theo đúng thứ tự duyệt sâu của `os.walk`.
        for name in dirs.iter().rev() {
            if !linked.contains(name) {
                stack.push(root.join(name));
            }
        }
    }
}

/// `os.listdir(path)`: tên các mục theo thứ tự của hệ thống file. Lỗi thì trả `Err` (Python ném ngoại lệ).
pub fn listdir(path: &Path) -> io::Result<Vec<String>> {
    fs::read_dir(path)?.map(|e| e.map(|e| e.file_name().to_string_lossy().into_owned())).collect()
}

/// `os.path.getsize` (đi theo symlink).
pub fn getsize(path: &Path) -> io::Result<u64> {
    fs::metadata(path).map(|m| m.len())
}

/// `os.path.getmtime`: giây (số thực) như Python tính `sec + nsec * 1e-9` để so sánh y hệt.
pub fn getmtime(path: &Path) -> io::Result<f64> {
    let modified = fs::metadata(path)?.modified()?;
    Ok(match modified.duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_secs() as f64 + d.subsec_nanos() as f64 * 1e-9,
        Err(e) => {
            let d = e.duration();
            -(d.as_secs() as f64) - d.subsec_nanos() as f64 * 1e-9
        }
    })
}

/// `os.path.exists`.
pub fn exists(path: &Path) -> bool {
    fs::metadata(path).is_ok()
}

/// `shutil.move(src, dst)` cho file: đổi tên, nếu không được (khác ổ đĩa...) thì chép rồi xoá bản gốc. Nếu `dst` đã có
/// thì bị ghi đè (kết quả giống Python trên Windows: `os.rename` báo lỗi rồi `copy2` ghi đè).
pub fn move_file(src: &Path, dst: &Path) -> io::Result<()> {
    if fs::rename(src, dst).is_ok() {
        return Ok(());
    }
    fs::copy(src, dst)?;
    fs::remove_file(src)
}

/// `shutil.copy2(src, dst)`: nội dung, cờ chỉ-đọc và thời gian truy cập/sửa đổi. `dst` đã có thì bị ghi đè.
pub fn copy2(src: &Path, dst: &Path) -> io::Result<()> {
    let meta = fs::metadata(src)?;
    {
        let mut from = fs::File::open(src)?;
        let mut to = fs::File::create(dst)?;
        io::copy(&mut from, &mut to)?;
        let mut times = fs::FileTimes::new();
        if let Ok(accessed) = meta.accessed() {
            times = times.set_accessed(accessed);
        }
        if let Ok(modified) = meta.modified() {
            times = times.set_modified(modified);
        }
        to.set_times(times)?;
    }
    // Đặt quyền sau cùng: file chỉ-đọc không mở để ghi/đổi thời gian được nữa.
    fs::set_permissions(dst, meta.permissions())
}

// ---------------------------------------------------------------------------------------------------------------
// So sánh tên theo thứ tự của Explorer
// ---------------------------------------------------------------------------------------------------------------

/// `StrCmpLogicalW`: số trong tên được so như số ("file2" < "file10"), không phân biệt hoa thường.
///
/// Trên Windows gọi đúng hàm của hệ điều hành (để khớp thứ tự Explorer); nơi khác dùng bản gần đúng bên dưới.
pub fn compare_logical(a: &str, b: &str) -> Ordering {
    #[cfg(windows)]
    {
        windows_compare(a, b)
    }
    #[cfg(not(windows))]
    {
        portable_compare(a, b)
    }
}

#[cfg(any(windows, feature = "check-windows"))]
#[cfg_attr(not(windows), allow(dead_code))]
fn windows_compare(a: &str, b: &str) -> Ordering {
    use windows_sys::Win32::UI::Shell::StrCmpLogicalW;
    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
    let (wa, wb) = (wide(a), wide(b));
    // SAFETY: cả hai mảng kết thúc bằng NUL và sống hết lời gọi.
    let r = unsafe { StrCmpLogicalW(wa.as_ptr(), wb.as_ptr()) };
    r.cmp(&0)
}

#[cfg_attr(windows, allow(dead_code))]
fn portable_compare(a: &str, b: &str) -> Ordering {
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(cx), Some(cy)) if cx.is_ascii_digit() && cy.is_ascii_digit() => {
                let (mut nx, mut ny) = (String::new(), String::new());
                while let Some(&c) = x.peek().filter(|c| c.is_ascii_digit()) {
                    nx.push(c);
                    x.next();
                }
                while let Some(&c) = y.peek().filter(|c| c.is_ascii_digit()) {
                    ny.push(c);
                    y.next();
                }
                let (tx, ty) = (nx.trim_start_matches('0'), ny.trim_start_matches('0'));
                let by_value = tx.len().cmp(&ty.len()).then_with(|| tx.cmp(ty));
                if by_value != Ordering::Equal {
                    return by_value;
                }
            }
            (Some(cx), Some(cy)) => {
                let (lx, ly) = (cx.to_lowercase().next().unwrap_or(cx), cy.to_lowercase().next().unwrap_or(cy));
                if lx != ly {
                    return lx.cmp(&ly);
                }
                x.next();
                y.next();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn nt_split_matches_python_ntpath() {
        // Kỳ vọng sinh bằng `ntpath.split` của Python 3.13.
        let cases: [(&str, (&str, &str)); 18] = [
            ("C:\\foo\\bar.mp4", ("C:\\foo", "bar.mp4")),
            ("C:/foo/bar.mp4", ("C:/foo", "bar.mp4")),
            ("C:\\bar.mp4", ("C:\\", "bar.mp4")),
            ("bar.mp4", ("", "bar.mp4")),
            ("C:bar.mp4", ("C:", "bar.mp4")),
            ("/Users/x/clip.mp4", ("/Users/x", "clip.mp4")),
            ("\\\\server\\share\\clip.mp4", ("\\\\server\\share\\", "clip.mp4")),
            ("\\\\server\\share\\dir\\clip.mp4", ("\\\\server\\share\\dir", "clip.mp4")),
            ("C:\\foo\\", ("C:\\foo", "")),
            ("C:\\foo\\\\bar", ("C:\\foo", "bar")),
            ("", ("", "")),
            ("/", ("/", "")),
            ("//", ("//", "")),
            ("\\\\?\\UNC\\srv\\share\\a\\b.mp4", ("\\\\?\\UNC\\srv\\share\\a", "b.mp4")),
            ("\\\\srv\\share", ("\\\\srv\\share", "")),
            ("Đ:\\x\\y.mp4", ("Đ:\\x", "y.mp4")),
            ("a/b\\c", ("a/b", "c")),
            ("\\Windows\\x", ("\\Windows", "x")),
        ];
        for (input, expected) in cases {
            assert_eq!(split_nt(input), expected, "{input:?}");
            assert_eq!(dirname_nt(input), expected.0);
            assert_eq!(basename_nt(input), expected.1);
        }
        let (d, r, t) = splitroot_nt("C:\\foo\\bar.mp4");
        assert_eq!((d, r, t), ("C:", "\\", "foo\\bar.mp4"));
    }

    #[test]
    fn nt_join_matches_python_ntpath() {
        let cases = [
            ("D:/Footage", "a.mp4", "D:/Footage\\a.mp4"),
            ("D:/Footage/", "a.mp4", "D:/Footage/a.mp4"),
            ("C:", "x", "C:x"),
            ("C:\\", "x", "C:\\x"),
            ("", "x", "x"),
            (".", "x.xml", ".\\x.xml"),
            ("a", "", "a\\"),
            ("\\\\srv\\share", "x", "\\\\srv\\share\\x"),
            ("C:\\a", "D:x", "D:x"),
            ("C:\\a", "c:x", "c:\\a\\x"),
            ("C:\\a", "\\x", "C:\\x"),
            ("/Users/x", "clip.mp4", "/Users/x\\clip.mp4"),
            ("C:\\a\\", "b", "C:\\a\\b"),
        ];
        for (a, b, expected) in cases {
            assert_eq!(join_nt(a, b), expected, "join({a:?}, {b:?})");
        }
    }

    #[test]
    fn abspath_is_absolute_and_normalised() {
        let abs = abspath(Path::new("a/./b/../c.xml"));
        assert!(abs.is_absolute());
        assert!(abs.ends_with("a/c.xml") || abs.ends_with("a\\c.xml"), "{abs:?}");
        assert_eq!(abspath(&abs), abs);
    }

    #[test]
    fn splitext_matches_python() {
        let cases = [
            ("a.b.c", ("a.b", ".c")),
            ("photo.JPG", ("photo", ".JPG")),
            (".bashrc", (".bashrc", "")),
            ("..hidden", ("..hidden", "")),
            (".a.b", (".a", ".b")),
            ("a.", ("a", ".")),
            ("a", ("a", "")),
            ("", ("", "")),
            ("...", ("...", "")),
            ("dir.d\\file", ("dir.d\\file", "")),
            ("dir.d\\file.txt", ("dir.d\\file", ".txt")),
            ("dir/x.y/z", ("dir/x.y/z", "")),
            ("C1642.MOV.xml", ("C1642.MOV", ".xml")),
        ];
        for (input, expected) in cases {
            assert_eq!(splitext(input), expected, "{input:?}");
        }
        assert_eq!(ext_lower("IMG_1.ARW"), ".arw");
        assert_eq!(stem_lower("IMG_1.ARW"), "img_1");
    }

    #[test]
    fn normpath_collapses_dots() {
        assert_eq!(normpath(Path::new("a/./b//c")), PathBuf::from("a/b/c"));
        assert_eq!(normpath(Path::new("a/b/../c")), PathBuf::from("a/c"));
        assert_eq!(normpath(Path::new("a/../..")), PathBuf::from(".."));
        assert_eq!(normpath(Path::new("/..")), PathBuf::from("/"));
        assert_eq!(normpath(Path::new("")), PathBuf::from("."));
        assert_eq!(normpath(Path::new("./")), PathBuf::from("."));
    }

    #[test]
    fn natural_order_puts_numbers_by_value() {
        let mut names = vec!["img10.jpg", "IMG2.jpg", "img1.jpg", "img02.jpg", "A.jpg"];
        names.sort_by(|a, b| portable_compare(a, b));
        assert_eq!(names, ["A.jpg", "img1.jpg", "IMG2.jpg", "img02.jpg", "img10.jpg"]);
        assert_eq!(portable_compare("C1642", "C1643"), Ordering::Less);
        assert_eq!(portable_compare("c1643", "C1643"), Ordering::Equal);
        assert_eq!(portable_compare("C16420", "C1643"), Ordering::Greater);
    }

    fn build_tree() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let r = dir.path();
        fs::create_dir_all(r.join("a/deep")).unwrap();
        fs::create_dir_all(r.join("b")).unwrap();
        fs::write(r.join("top.txt"), b"x").unwrap();
        fs::write(r.join("a/one.txt"), b"x").unwrap();
        fs::write(r.join("a/deep/two.txt"), b"x").unwrap();
        fs::write(r.join("b/three.txt"), b"x").unwrap();
        dir
    }

    #[test]
    fn walk_visits_every_directory_top_down() {
        let tree = build_tree();
        let mut seen = Vec::new();
        walk(tree.path(), |root, dirs, files| {
            let rel = root.strip_prefix(tree.path()).unwrap().to_string_lossy().replace('\\', "/");
            let mut d = dirs.clone();
            d.sort();
            let mut f = files.to_vec();
            f.sort();
            seen.push((rel, d, f));
            true
        });
        seen.sort();
        assert_eq!(seen.len(), 4);
        assert_eq!(seen[0], (String::new(), vec!["a".to_string(), "b".to_string()], vec!["top.txt".to_string()]));
        assert!(seen.iter().any(|(r, _, f)| r == "a/deep" && f == &["two.txt".to_string()]));
    }

    #[test]
    fn walk_honours_pruning_and_early_stop() {
        let tree = build_tree();
        let mut roots = Vec::new();
        walk(tree.path(), |root, dirs, _| {
            dirs.retain(|d| d != "a");
            roots.push(root.to_path_buf());
            true
        });
        assert_eq!(roots.len(), 2, "bỏ `a` thì chỉ còn gốc và `b`");

        let mut count = 0;
        walk(tree.path(), |_, _, _| {
            count += 1;
            false
        });
        assert_eq!(count, 1);
    }

    #[test]
    fn walk_of_missing_directory_is_silent() {
        let mut called = false;
        walk(Path::new("/definitely/not/here"), |_, _, _| {
            called = true;
            true
        });
        assert!(!called);
    }

    #[cfg(unix)]
    #[test]
    fn walk_lists_symlinked_dirs_but_does_not_enter_them() {
        let tree = build_tree();
        std::os::unix::fs::symlink(tree.path().join("a"), tree.path().join("link_to_a")).unwrap();
        let mut roots = Vec::new();
        let mut top_dirs = Vec::new();
        walk(tree.path(), |root, dirs, _| {
            if root == tree.path() {
                top_dirs = dirs.clone();
            }
            roots.push(root.to_path_buf());
            true
        });
        assert!(top_dirs.contains(&"link_to_a".to_string()), "symlink tới thư mục nằm trong `dirs`");
        assert_eq!(roots.len(), 4, "nhưng không được đi vào");
    }

    #[test]
    fn move_file_moves_and_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        let (src, dst) = (dir.path().join("src.bin"), dir.path().join("dst.bin"));
        fs::write(&src, b"new").unwrap();
        fs::write(&dst, b"old").unwrap();
        move_file(&src, &dst).unwrap();
        assert!(!src.exists());
        assert_eq!(fs::read(&dst).unwrap(), b"new");
        assert!(move_file(&dir.path().join("missing"), &dst).is_err());
    }

    #[test]
    fn copy2_keeps_content_times_and_read_only_flag() {
        use std::time::{Duration, SystemTime};

        let dir = tempfile::tempdir().unwrap();
        let (src, dst) = (dir.path().join("a.cos"), dir.path().join("b.cos"));
        fs::write(&src, b"du lieu").unwrap();
        let old = SystemTime::UNIX_EPOCH + Duration::from_secs(1_500_000_000);
        fs::File::options().write(true).open(&src).unwrap().set_times(fs::FileTimes::new().set_modified(old)).unwrap();
        let mut perms = fs::metadata(&src).unwrap().permissions();
        perms.set_readonly(true);
        fs::set_permissions(&src, perms).unwrap();

        copy2(&src, &dst).unwrap();
        assert_eq!(fs::read(&dst).unwrap(), b"du lieu");
        let meta = fs::metadata(&dst).unwrap();
        assert_eq!(meta.modified().unwrap(), old, "thời gian sửa đổi được giữ nguyên");
        assert!(meta.permissions().readonly(), "cờ chỉ-đọc được giữ nguyên");

        // Ghi đè lên đích đã có (không chỉ-đọc) vẫn được; nguồn không tồn tại là lỗi và không đụng tới đích.
        let other = dir.path().join("c.cos");
        fs::write(&other, b"cu").unwrap();
        copy2(&src, &other).unwrap();
        assert_eq!(fs::read(&other).unwrap(), b"du lieu");
        assert!(copy2(&dir.path().join("missing"), &other).is_err());
        assert_eq!(fs::read(&other).unwrap(), b"du lieu");

        // Dọn cờ chỉ-đọc để thư mục tạm xoá được trên mọi hệ điều hành.
        for path in [&src, &dst] {
            let mut perms = fs::metadata(path).unwrap().permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            perms.set_readonly(false);
            fs::set_permissions(path, perms).unwrap();
        }
    }

    #[test]
    fn size_and_mtime_helpers() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("f.bin");
        fs::write(&p, [0u8; 123]).unwrap();
        assert_eq!(getsize(&p).unwrap(), 123);
        assert!(getmtime(&p).unwrap() > 1.0e9);
        assert!(getsize(&dir.path().join("nope")).is_err());
        assert!(exists(&p) && !exists(&dir.path().join("nope")));
        assert_eq!(listdir(dir.path()).unwrap(), vec!["f.bin".to_string()]);
    }
}
