//! Màn Tạo list: liệt kê file của một thư mục theo các đuôi đã chọn, thành danh sách tên hoặc cây thư mục (giao
//! diện tự định dạng và xuất). Chỉ liệt kê file; không gồm file rác của hệ điều hành khi chọn "Tất cả", và không
//! gồm file danh sách bản egui từng xuất vào chính thư mục đó (`<tên thư mục>.txt`, `<tên thư mục>_tree.txt`).

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use super::{
    pathutil::{basename, entry_kind},
    transfer::ExtFilter,
};

/// `any(f.upper().endswith(x) for x in exts)`.
pub fn matches_ext(name: &str, exts: &[String]) -> bool {
    let upper = name.to_uppercase();
    exts.iter().any(|x| upper.ends_with(x.as_str()))
}

// ---------------------------------------------------------------------------------------------------------------
// TẠO LIST
// ---------------------------------------------------------------------------------------------------------------

/// Có phải file danh sách bản egui đã xuất vào thư mục gốc `dir` (`<tên thư mục>.txt`, `<tên thư mục>_tree.txt`)
/// không; không phân biệt hoa thường như hệ thống file của Windows.
fn is_own_output(dir: &Path, name: &str) -> bool {
    let folder = basename(dir);
    let name = name.to_lowercase();
    [format!("{folder}.txt"), format!("{folder}_tree.txt")].iter().any(|own| own.to_lowercase() == name)
}

/// Tên các file nằm thẳng trong thư mục `dir` mà `filter` nhận (đuôi khớp, hoặc mọi file khi chọn "Tất cả"), theo thứ tự của
/// `os.listdir`. Thư mục con không được liệt kê (kể cả thư mục có tên trông như file khớp, như `Album.JPG`); file rác của hệ
/// điều hành và các file danh sách do công cụ này xuất (xem [`is_own_output`]) cũng không.
pub fn list_names(dir: &Path, filter: &ExtFilter) -> io::Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if entry_kind(&entry).is_file && filter.accepts(&name) && !is_own_output(dir, &name) {
            names.push(name);
        }
    }
    Ok(names)
}

// ---------------------------------------------------------------------------------------------------------------
// Cây thư mục
// ---------------------------------------------------------------------------------------------------------------

/// Một thư mục của cây: các thư mục con (mỗi thư mục có file khớp ở đâu đó bên trong) và các file khớp, đã sắp xếp.
pub struct TreeDir {
    pub name: String,
    pub dirs: Vec<TreeDir>,
    pub files: Vec<String>,
}

/// Thứ tự hiển thị của tên: không phân biệt hoa thường; bằng nhau thì theo chữ gốc để kết quả luôn xác định.
fn name_order(a: &str, b: &str) -> std::cmp::Ordering {
    a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(b))
}

/// Tên dòng gốc của cây: tên thư mục, hoặc cả đường dẫn khi thư mục không có tên (gốc ổ đĩa như `D:\`).
fn tree_root_name(dir: &Path) -> String {
    let name = basename(dir);
    if name.is_empty() { dir.to_string_lossy().into_owned() } else { name }
}

/// Đọc một thư mục: (tên các file `filter` nhận, tên các thư mục con thật). Symlink hay junction trỏ tới thư mục không được
/// đi vào (tránh vòng lặp, như `pathutil::walk`); mục không phải file thường hay thư mục (symlink hỏng, ổ cắm...) bị bỏ.
/// `root` là thư mục gốc của cây khi `path` chính là nó (chỉ ở đó mới có file danh sách do công cụ này xuất, bị bỏ qua),
/// `None` với thư mục con.
fn read_tree_dir(path: &Path, filter: &ExtFilter, root: Option<&Path>) -> io::Result<(Vec<String>, Vec<String>)> {
    let mut files = Vec::new();
    let mut dirs = Vec::new();
    for entry in fs::read_dir(path)? {
        let Ok(entry) = entry else { continue };
        let name = entry.file_name().to_string_lossy().into_owned();
        let kind = entry_kind(&entry);
        if kind.is_dir {
            if !kind.is_link {
                dirs.push(name);
            }
        } else if kind.is_file && filter.accepts(&name) && !root.is_some_and(|dir| is_own_output(dir, &name)) {
            files.push(name);
        }
    }
    Ok((files, dirs))
}

/// Dựng cây của `root` cùng số file khớp; `None` nếu không có file nào khớp. Thư mục gốc không đọc được thì báo lỗi; thư
/// mục con không đọc được thì bỏ qua im lặng (như `os.walk`). Duyệt bằng ngăn xếp tự quản nên thư mục lồng sâu cỡ nào
/// cũng không tràn ngăn xếp của luồng.
pub fn build_tree(root: &Path, filter: &ExtFilter) -> io::Result<Option<(TreeDir, usize)>> {
    struct Frame {
        path: PathBuf,
        node: TreeDir,
        /// Các thư mục con chưa vào.
        pending: Vec<String>,
    }

    let (files, dirs) = read_tree_dir(root, filter, Some(root))?;
    let top = TreeDir { name: tree_root_name(root), dirs: Vec::new(), files };
    let mut stack = vec![Frame { path: root.to_path_buf(), node: top, pending: dirs }];
    let mut total = 0;
    loop {
        let frame = stack.last_mut().expect("ngăn xếp chỉ rỗng khi đã trả kết quả");
        if let Some(name) = frame.pending.pop() {
            let path = frame.path.join(&name);
            let (files, dirs) = read_tree_dir(&path, filter, None).unwrap_or_default();
            stack.push(Frame { path, node: TreeDir { name, dirs: Vec::new(), files }, pending: dirs });
            continue;
        }
        let Frame { mut node, .. } = stack.pop().expect("vừa lấy ra từ ngăn xếp");
        node.dirs.sort_by(|a, b| name_order(&a.name, &b.name));
        node.files.sort_by(|a, b| name_order(a, b));
        total += node.files.len();
        match stack.last_mut() {
            // Thư mục không có file khớp nào bên trong (kể cả thư mục con) không có mặt trong cây.
            Some(parent) => {
                if !node.files.is_empty() || !node.dirs.is_empty() {
                    parent.node.dirs.push(node);
                }
            }
            None => return Ok((total > 0).then_some((node, total))),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    /// Ghi file `name` (có thể kèm thư mục con như `sub/c.JPG`) trong `dir`, tạo các thư mục còn thiếu.
    fn write(dir: &Path, name: &str) {
        let p = dir.join(name);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, name).unwrap();
    }

    fn only(list: &[&str]) -> ExtFilter {
        ExtFilter::Only(list.iter().map(|s| s.to_string()).collect())
    }

    fn sorted(mut names: Vec<String>) -> Vec<String> {
        names.sort();
        names
    }

    #[test]
    fn matches_extension_case_insensitively() {
        let e = [".JPG".to_string()];
        assert!(matches_ext("a.jpg", &e) && matches_ext("A.JPG", &e) && matches_ext("x.y.Jpg", &e));
        assert!(!matches_ext("a.jpeg", &e) && !matches_ext("jpg", &e));
        // `endswith` thuần tuý: ".JPG" khớp cả "photo.tmp.JPG" nhưng "x.JPG.bak" thì không
        assert!(!matches_ext("x.JPG.bak", &e));
    }

    #[test]
    fn the_tree_root_is_the_folder_name_or_the_whole_path_without_one() {
        assert_eq!(tree_root_name(Path::new("/data/Khach/Dam_cuoi")), "Dam_cuoi");
        assert_eq!(tree_root_name(Path::new("/data/Khach/Dam_cuoi/")), "Dam_cuoi");
        assert_eq!(tree_root_name(Path::new("/")), "/", "gốc ổ đĩa không có tên thì dùng cả đường dẫn");
    }

    #[test]
    fn the_name_list_never_contains_folders_junk_or_the_old_exports() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Shoot");
        for name in ["a.JPG", "b.txt", "Album.JPG/x.JPG", "Thumbs.db", "._a.JPG", "Shoot.txt", "shoot_TREE.txt"] {
            write(&root, name);
        }
        fs::create_dir_all(root.join("Empty.JPG")).unwrap();
        assert_eq!(list_names(&root, &only(&[".JPG"])).unwrap(), ["a.JPG"]);
        assert_eq!(sorted(list_names(&root, &ExtFilter::Any).unwrap()), ["a.JPG", "b.txt"]);
    }

    #[test]
    fn the_tree_keeps_only_branches_with_matching_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Album");
        for name in ["c.JPG", "zz.png", "2024/b.JPG", "2024/notes.txt", "2024/Day_1/a.jpg", "Raw/Deep/y.ARW"] {
            write(&root, name);
        }
        fs::create_dir_all(root.join("Empty/Inner")).unwrap();
        let (tree, total) = build_tree(&root, &only(&[".JPG"])).unwrap().unwrap();
        assert_eq!((tree.name.as_str(), total), ("Album", 3));
        assert_eq!(tree.files, ["c.JPG"]);
        let names: Vec<&str> = tree.dirs.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["2024"]);
        assert_eq!(tree.dirs[0].files, ["b.JPG"]);
        assert_eq!(tree.dirs[0].dirs[0].files, ["a.jpg"]);

        assert!(build_tree(&root, &only(&[".mp4"])).unwrap().is_none());
        assert!(build_tree(&root.join("khong_co"), &ExtFilter::Any).is_err());
        assert!(list_names(&root.join("khong_co"), &ExtFilter::Any).is_err());
    }
}
