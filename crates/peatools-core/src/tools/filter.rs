//! Tab Tạo list: "TẠO LIST" (`run_build_list` của bản Python, nay là hai nút XUẤT .TXT và SAO CHÉP) liệt kê các file của
//! một thư mục theo các đuôi đã chọn, rồi ghi ra file `.txt` hoặc đưa vào clipboard. Có hai cách liệt kê (`ListOutput`):
//! danh sách tên file (các tên nối bằng một dấu phân cách tự điền hoặc xuống dòng, `ListFormat`) và cây thư mục.
//!
//! Đuôi file là bộ chọn dùng chung với tab Lọc file (`transfer::ExtFilter`): các đuôi đã chọn, hoặc "Tất cả" (mọi file, trừ
//! file rác của hệ điều hành). Danh sách và cây chỉ gồm file (không có thư mục con trong danh sách tên) và không bao giờ
//! gồm chính các file danh sách mà công cụ này xuất vào thư mục gốc (`<tên thư mục>.txt`, `<tên thư mục>_tree.txt`), để
//! lần xuất sau không liệt kê lại kết quả của lần trước.
//!
//! Tab này tính phí (`tools`). Các hàm ở đây không hỏi người dùng gì. Danh sách tên file xuất ra nạp lại được ở tab Lọc
//! file làm danh sách lọc (`transfer::FilterList`) khi dấu phân cách là xuống dòng, dấu phẩy, chấm phẩy hay khoảng trắng.

use std::{
    fs, io,
    iter::Peekable,
    path::{Path, PathBuf},
    vec::IntoIter,
};

use super::{
    pathutil::{basename, entry_kind},
    text::parse_custom_exts,
    transfer::ExtFilter,
};

/// Xuống dòng mà `open(path, "w")` của Python ghi ra: `\r\n` trên Windows, `\n` nơi khác.
pub fn newline() -> &'static str {
    if cfg!(windows) { "\r\n" } else { "\n" }
}

/// Danh sách đuôi: các ô đã tick (viết hoa) rồi tới ô nhập tay.
pub fn collect_exts(checked: &[&str], custom: &str) -> Vec<String> {
    let mut exts: Vec<String> = checked.iter().map(|e| e.to_uppercase()).collect();
    exts.extend(parse_custom_exts(custom));
    exts
}

/// `any(f.upper().endswith(x) for x in exts)`.
pub fn matches_ext(name: &str, exts: &[String]) -> bool {
    let upper = name.to_uppercase();
    exts.iter().any(|x| upper.ends_with(x.as_str()))
}

// ---------------------------------------------------------------------------------------------------------------
// TẠO LIST
// ---------------------------------------------------------------------------------------------------------------

/// Dấu phân cách mặc định giữa hai tên file: dấu phẩy, không có khoảng trắng đi kèm.
pub const DEFAULT_SEPARATOR: &str = ",";

/// Cách nối các tên file trong danh sách của tab Tạo list: hai kiểu. Bản Python chỉ có `Newline`.
///
/// Danh sách không có dấu phân cách ở đầu hay cuối. Tên file chứa chính dấu phân cách không được thoát hay đặt trong
/// ngoặc: danh sách chỉ để đọc, dán đi nơi khác, hoặc nạp lại làm danh sách lọc của tab Lọc file (`transfer::FilterList`
/// tách theo xuống dòng, dấu phẩy, chấm phẩy và, với danh sách một hàng, khoảng trắng): với các dấu phân cách đó nạp lại
/// chọn đúng các file đã liệt kê (có test vòng tròn ở cuối file này). Dấu phân cách khác (`|`, `/`...) thì bộ đọc không
/// tách được.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ListFormat {
    /// Các tên nối bằng một chuỗi tự điền (mặc định [`DEFAULT_SEPARATOR`]), cả danh sách nằm trên một hàng: `a.JPG,b.JPG`.
    /// Chuỗi rỗng không dùng được (xem [`ListFormat::is_valid`]).
    Separator(String),
    /// Mỗi file một hàng (xuống dòng), đúng như bản Python.
    Newline,
}

impl Default for ListFormat {
    /// Dấu phân cách là dấu phẩy.
    fn default() -> Self {
        ListFormat::Separator(DEFAULT_SEPARATOR.to_string())
    }
}

impl ListFormat {
    /// Chuỗi đặt giữa hai tên file liền nhau. Xuống dòng theo hệ điều hành như file Python ghi ra (`newline`).
    pub fn separator(&self) -> &str {
        match self {
            ListFormat::Separator(text) => text,
            ListFormat::Newline => newline(),
        }
    }

    /// Dấu phân cách rỗng sẽ dán các tên vào nhau nên không dùng được: giao diện báo lỗi trước khi trừ phí.
    pub fn is_valid(&self) -> bool {
        !self.separator().is_empty()
    }

    /// Nội dung danh sách: các tên nối bằng `separator`, không có dấu phân cách thừa ở đầu hay cuối. Nội dung này là chuỗi
    /// nằm trong file `.txt` (nút XUẤT .TXT) và cũng là chuỗi đưa vào clipboard (nút SAO CHÉP).
    pub fn join(&self, names: &[String]) -> String {
        names.join(self.separator())
    }
}

/// Nội dung một lần xuất của tab Tạo list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ListOutput {
    /// Tên các mục nằm thẳng trong thư mục dự án (không đi vào thư mục con), nối theo `ListFormat`.
    Names(ListFormat),
    /// Cây thư mục của thư mục dự án (cả thư mục con): chỉ có các file khớp đuôi và các thư mục chứa chúng.
    Tree,
}

impl Default for ListOutput {
    fn default() -> Self {
        ListOutput::Names(ListFormat::default())
    }
}

impl ListOutput {
    /// Dấu phân cách của danh sách tên file không được rỗng; cây thư mục thì luôn dùng được.
    pub fn is_valid(&self) -> bool {
        match self {
            ListOutput::Names(format) => format.is_valid(),
            ListOutput::Tree => true,
        }
    }

    /// Tên file mà XUẤT .TXT ghi trong thư mục dự án: `<tên thư mục>.txt` cho danh sách (như bản Python) và
    /// `<tên thư mục>_tree.txt` cho cây thư mục, để hai kiểu không ghi đè lên nhau.
    pub fn file_name(&self, dir: &Path) -> String {
        // `Path::file_name` bỏ dấu `\` cuối ("D:\Anh\" -> "Anh"); Python trả "" và ra file ".txt".
        match self {
            ListOutput::Names(_) => format!("{}.txt", basename(dir)),
            ListOutput::Tree => format!("{}_tree.txt", basename(dir)),
        }
    }
}

/// Nội dung đã dựng của một lần xuất.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listing {
    /// Chữ ghi vào file `.txt` hoặc đưa vào clipboard (không có xuống dòng thừa ở cuối).
    pub text: String,
    /// Số file khớp đuôi trong đó (số tên của danh sách, hoặc số file của cây).
    pub files: usize,
}

/// Có phải một trong hai file danh sách mà công cụ này ghi vào thư mục gốc `dir` (`<tên thư mục>.txt` và
/// `<tên thư mục>_tree.txt`, xem [`ListOutput::file_name`]) không; không phân biệt hoa thường như hệ thống file của Windows.
fn is_own_output(dir: &Path, name: &str) -> bool {
    let name = name.to_lowercase();
    [ListOutput::default(), ListOutput::Tree].iter().any(|output| output.file_name(dir).to_lowercase() == name)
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

/// Dựng nội dung theo `output`. Không có file nào khớp thì `None`.
pub fn list_content(dir: &Path, filter: &ExtFilter, output: &ListOutput) -> io::Result<Option<Listing>> {
    match output {
        ListOutput::Names(format) => {
            let names = list_names(dir, filter)?;
            Ok((!names.is_empty()).then(|| Listing { files: names.len(), text: format.join(&names) }))
        }
        ListOutput::Tree => tree_listing(dir, filter),
    }
}

/// Ghi nội dung của `list_content` ra file trong `dir` (tên file theo [`ListOutput::file_name`]) và trả đường dẫn của nó.
/// Không có file nào khớp thì không ghi gì và trả `None`.
pub fn build_list(dir: &Path, filter: &ExtFilter, output: &ListOutput) -> io::Result<Option<PathBuf>> {
    let Some(listing) = list_content(dir, filter, output)? else {
        return Ok(None);
    };
    let out = dir.join(output.file_name(dir));
    fs::write(&out, listing.text)?;
    Ok(Some(out))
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

/// Mục của một thư mục khi vẽ cây: thư mục con trước, rồi các file.
enum TreeEntry {
    Dir(TreeDir),
    File(String),
}

fn tree_entries(dir: TreeDir) -> Peekable<IntoIter<TreeEntry>> {
    let mut entries: Vec<TreeEntry> = dir.dirs.into_iter().map(TreeEntry::Dir).collect();
    entries.extend(dir.files.into_iter().map(TreeEntry::File));
    entries.into_iter().peekable()
}

/// Các dòng của cây, kiểu lệnh `tree`: dòng gốc là tên thư mục, mỗi mục con thụt vào một tầng với `├── ` (còn mục sau) hay
/// `└── ` (mục cuối), các tầng trên nối bằng `│   `.
fn render_tree(root: TreeDir) -> Vec<String> {
    let mut lines = vec![root.name.clone()];
    // Mỗi tầng: các mục còn lại của thư mục đó và tiền tố của các dòng thuộc tầng đó.
    let mut stack = vec![(tree_entries(root), String::new())];
    while let Some((entries, prefix)) = stack.last_mut() {
        let Some(entry) = entries.next() else {
            stack.pop();
            continue;
        };
        let last = entries.peek().is_none();
        let prefix = prefix.clone();
        let branch = if last { "└── " } else { "├── " };
        match entry {
            TreeEntry::File(name) => lines.push(format!("{prefix}{branch}{name}")),
            TreeEntry::Dir(dir) => {
                lines.push(format!("{prefix}{branch}{}", dir.name));
                let child_prefix = format!("{prefix}{}", if last { "    " } else { "│   " });
                stack.push((tree_entries(dir), child_prefix));
            }
        }
    }
    lines
}

/// Cây thư mục của `dir` chỉ gồm các file `filter` nhận (cả trong thư mục con; mọi file khi chọn "Tất cả") và các thư mục
/// chứa chúng; thư mục trước, file sau, mỗi nhóm theo thứ tự chữ cái không phân biệt hoa thường. Không có file nào khớp
/// thì `None`.
pub fn tree_listing(dir: &Path, filter: &ExtFilter) -> io::Result<Option<Listing>> {
    let Some((root, files)) = build_tree(dir, filter)? else {
        return Ok(None);
    };
    Ok(Some(Listing { text: render_tree(root).join(newline()), files }))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    /// Ghi file `name` (có thể kèm thư mục con như `sub/c.JPG`) trong `dir`, tạo các thư mục còn thiếu.
    fn write(dir: &Path, name: &str) -> PathBuf {
        let p = dir.join(name);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, name.as_bytes()).unwrap();
        p
    }

    fn exts(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    fn only(list: &[&str]) -> ExtFilter {
        ExtFilter::Only(exts(list))
    }

    // ---- TẠO LIST ----

    #[test]
    fn extension_list_combines_checked_and_custom() {
        assert_eq!(collect_exts(&[".jpg"], ""), [".JPG"]);
        assert_eq!(collect_exts(&[".JPG", ".ARW"], "png, .cr3"), [".JPG", ".ARW", ".PNG", ".CR3"]);
        assert!(collect_exts(&[], "  ").is_empty());
    }

    #[test]
    fn matches_extension_case_insensitively() {
        let e = exts(&[".JPG"]);
        assert!(matches_ext("a.jpg", &e) && matches_ext("A.JPG", &e) && matches_ext("x.y.Jpg", &e));
        assert!(!matches_ext("a.jpeg", &e) && !matches_ext("jpg", &e));
        // `endswith` thuần tuý: ".JPG" khớp cả "photo.tmp.JPG" nhưng "x.JPG.bak" thì không
        assert!(!matches_ext("x.JPG.bak", &e));
    }

    fn names_with(format: ListFormat) -> ListOutput {
        ListOutput::Names(format)
    }

    fn separator(text: &str) -> ListFormat {
        ListFormat::Separator(text.to_string())
    }

    /// Mọi cách xuất, để vòng lặp kiểm tra cả hai kiểu danh sách lẫn cây.
    fn every_output() -> Vec<ListOutput> {
        vec![
            names_with(ListFormat::default()),
            names_with(separator("; ")),
            names_with(ListFormat::Newline),
            ListOutput::Tree,
        ]
    }

    #[test]
    fn build_list_writes_names_one_per_line() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path().join("Album");
        write(&d, "b.jpg");
        write(&d, "a.JPG");
        write(&d, "c.png");
        let out = build_list(&d, &only(&[".JPG"]), &names_with(ListFormat::Newline)).unwrap().expect("có file");
        assert_eq!(out, d.join("Album.txt"));
        let text = fs::read_to_string(&out).unwrap();
        let mut lines: Vec<&str> = text.split(newline()).collect();
        lines.sort();
        assert_eq!(lines, ["a.JPG", "b.jpg"]);
        assert!(!text.ends_with('\n'), "không có dòng trống cuối như `\"\\n\".join`");
    }

    #[test]
    fn build_list_does_nothing_without_matches() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "a.png");
        for output in every_output() {
            assert_eq!(build_list(dir.path(), &only(&[".JPG"]), &output).unwrap(), None, "{output:?}");
            assert!(build_list(&dir.path().join("missing"), &only(&[".JPG"]), &output).is_err(), "{output:?}");
            assert_eq!(list_content(dir.path(), &only(&[".JPG"]), &output).unwrap(), None, "{output:?}");
            assert!(list_content(&dir.path().join("missing"), &only(&[".JPG"]), &output).is_err(), "{output:?}");
        }
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1, "không tạo file nào");
        assert!(list_names(&dir.path().join("missing"), &only(&[".JPG"])).is_err());
        assert!(list_names(dir.path(), &only(&[".JPG"])).unwrap().is_empty());
    }

    #[test]
    fn the_default_format_separates_names_with_a_bare_comma() {
        let names: Vec<String> = ["a.JPG", "b.JPG", "c.JPG"].iter().map(|s| s.to_string()).collect();
        assert_eq!(DEFAULT_SEPARATOR, ",");
        assert_eq!(ListFormat::default(), separator(","), "mặc định là dấu phân cách, dấu phẩy");
        assert_eq!(ListOutput::default(), ListOutput::Names(separator(",")));
        assert_eq!(ListFormat::default().join(&names), "a.JPG,b.JPG,c.JPG", "dấu phẩy, không có khoảng trắng");
        assert_eq!(ListFormat::default().separator(), ",");
    }

    #[test]
    fn list_formats_join_names_with_their_separator() {
        let names: Vec<String> = ["a.JPG", "b.JPG", "c.JPG"].iter().map(|s| s.to_string()).collect();
        assert_eq!(ListFormat::Newline.join(&names), ["a.JPG", "b.JPG", "c.JPG"].join(newline()));
        assert_eq!(ListFormat::Newline.separator(), newline());
        // Dấu phân cách tự điền: một ký tự, nhiều ký tự, có khoảng trắng, hay chỉ là khoảng trắng.
        for (sep, joined) in [
            (", ", "a.JPG, b.JPG, c.JPG"),
            (";", "a.JPG;b.JPG;c.JPG"),
            (" ", "a.JPG b.JPG c.JPG"),
            (" | ", "a.JPG | b.JPG | c.JPG"),
            ("--", "a.JPG--b.JPG--c.JPG"),
            ("→", "a.JPG→b.JPG→c.JPG"),
        ] {
            assert_eq!(separator(sep).join(&names), joined, "{sep:?}");
            assert_eq!(separator(sep).separator(), sep);
        }
        // Một tên: không có dấu phân cách thừa; không có tên nào: chuỗi rỗng.
        for format in [ListFormat::default(), separator(" | "), ListFormat::Newline] {
            assert_eq!(format.join(&names[..1]), "a.JPG", "{format:?}");
            assert_eq!(format.join(&[]), "", "{format:?}");
        }
    }

    #[test]
    fn an_empty_separator_is_not_valid_but_whitespace_is() {
        assert!(!separator("").is_valid());
        assert!(!ListOutput::Names(separator("")).is_valid());
        for sep in [",", " ", "  ", "\t", "ab"] {
            assert!(separator(sep).is_valid(), "{sep:?}");
        }
        assert!(ListFormat::Newline.is_valid() && ListFormat::default().is_valid());
        assert!(ListOutput::Tree.is_valid(), "cây thư mục không dùng dấu phân cách nên luôn hợp lệ");
    }

    #[test]
    fn build_list_writes_the_chosen_separator() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path().join("Album");
        for name in ["b.jpg", "a.JPG", "c.png"] {
            write(&d, name);
        }
        for format in [ListFormat::default(), separator(", "), separator(" "), separator("|"), ListFormat::Newline] {
            let out = build_list(&d, &only(&[".JPG"]), &names_with(format.clone())).unwrap().expect("có file");
            assert_eq!(out, d.join("Album.txt"), "{format:?}");
            let text = fs::read_to_string(&out).unwrap();
            // Đúng hai tên và một dấu phân cách ở giữa, không có gì thừa ở đầu hay cuối (thứ tự là của listdir).
            let sep = format.separator();
            assert!(text == format!("a.JPG{sep}b.jpg") || text == format!("b.jpg{sep}a.JPG"), "{format:?}: {text:?}");
        }
    }

    #[test]
    fn list_content_counts_the_files_of_both_kinds() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path().join("Album");
        for name in ["a.JPG", "b.JPG", "sub/c.JPG", "sub/d.png"] {
            write(&d, name);
        }
        let names = list_content(&d, &only(&[".JPG"]), &ListOutput::default()).unwrap().expect("có file");
        assert_eq!(names.files, 2, "danh sách tên chỉ lấy file nằm thẳng trong thư mục");
        let tree = list_content(&d, &only(&[".JPG"]), &ListOutput::Tree).unwrap().expect("có file");
        assert_eq!(tree.files, 3, "cây lấy cả file trong thư mục con");
    }

    /// Danh sách xuất ra nạp lại được ở tab Lọc file làm danh sách lọc với mọi dấu phân cách mà bộ đọc tách được (xuống
    /// dòng, dấu phẩy, chấm phẩy, khoảng trắng, kể cả khi có thêm khoảng trắng sau dấu): mỗi cách chọn đúng các file đã
    /// liệt kê, không thiếu không thừa.
    #[test]
    fn lists_separated_by_newline_comma_semicolon_or_space_load_back_as_a_filter_list() {
        use crate::tools::transfer::{ExtFilter, FilterList, MatchMode, plan};

        let dir = tempfile::tempdir().unwrap();
        let album = dir.path().join("Album");
        // Tên thường gặp của Sony/Canon/Fuji/Panasonic: gạch dưới, gạch ngang, hoa thường lẫn lộn.
        let stems = ["DSC00034", "IMG_0035", "MNM-00036", "_MG_0037", "dsc_00038", "A9", "P1000039"];
        for stem in stems {
            write(&album, &format!("{stem}.JPG"));
        }
        // Thư mục cần lọc: cùng các tên đó ở hai đuôi, thêm một file không có trong danh sách.
        let source = dir.path().join("Source");
        for stem in stems {
            write(&source, &format!("{stem}.JPG"));
            write(&source, &format!("{stem}.ARW"));
        }
        write(&source, "Khac.JPG");
        let dest = dir.path().join("Dest");
        let sorted_names = |files: &[PathBuf]| {
            let mut names: Vec<String> = files.iter().map(|p| basename(p)).collect();
            names.sort();
            names
        };

        for format in [
            ListFormat::default(),
            separator(", "),
            separator(";"),
            separator("; "),
            separator(" "),
            ListFormat::Newline,
        ] {
            let out = build_list(&album, &only(&[".JPG"]), &names_with(format.clone())).unwrap().expect("có file");
            let list = FilterList::load(&out).unwrap();

            let exact = plan(&source, &dest, &ExtFilter::Any, false, Some((&list, MatchMode::Exact)));
            let mut want: Vec<String> = stems.iter().map(|s| format!("{s}.JPG")).collect();
            want.sort();
            assert_eq!(sorted_names(&exact.files), want, "{format:?}: khớp đủ cả đuôi");
            assert!(exact.missing.is_empty(), "{format:?}: {:?}", exact.missing);

            let by_name = plan(&source, &dest, &ExtFilter::Any, false, Some((&list, MatchMode::NameOnly)));
            assert_eq!(by_name.files.len(), stems.len() * 2, "{format:?}: cả .JPG lẫn .ARW của từng tên");
            assert!(by_name.missing.is_empty(), "{format:?}: {:?}", by_name.missing);
        }
    }

    // ---- Cây thư mục ----

    /// `Album` có ảnh ở nhiều tầng, thư mục rỗng, thư mục chỉ có file không khớp và file khác đuôi.
    fn album(dir: &Path) -> PathBuf {
        let album = dir.join("Album");
        for name in [
            "c.JPG",
            "zz.png",
            "2024/b.JPG",
            "2024/B2.jpg",
            "2024/notes.txt",
            "2024/Day_1/a.JPG",
            "Raw/x.ARW",
            "Raw/Deep/y.ARW",
        ] {
            let path = album.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, name).unwrap();
        }
        fs::create_dir_all(album.join("Empty/Inner")).unwrap();
        album
    }

    #[test]
    fn the_tree_shows_only_matching_files_and_the_folders_that_lead_to_them() {
        let dir = tempfile::tempdir().unwrap();
        let album = album(dir.path());
        let listing = tree_listing(&album, &only(&[".JPG"])).unwrap().expect("có file");
        let want =
            ["Album", "├── 2024", "│   ├── Day_1", "│   │   └── a.JPG", "│   ├── b.JPG", "│   └── B2.jpg", "└── c.JPG"];
        assert_eq!(listing.text, want.join(newline()));
        assert_eq!(listing.files, 4);

        // Đổi đuôi thì cây đổi theo: chỉ `.ARW` còn lại nhánh `Raw`.
        let listing = tree_listing(&album, &only(&[".ARW"])).unwrap().expect("có file");
        let want = ["Album", "└── Raw", "    ├── Deep", "    │   └── y.ARW", "    └── x.ARW"];
        assert_eq!(listing.text, want.join(newline()));
        assert_eq!(listing.files, 2);

        // Nhiều đuôi cùng lúc, và đuôi khớp không phân biệt hoa thường.
        let listing = tree_listing(&album, &only(&[".PNG", ".TXT"])).unwrap().expect("có file");
        let want = ["Album", "├── 2024", "│   └── notes.txt", "└── zz.png"];
        assert_eq!(listing.text, want.join(newline()));
    }

    #[test]
    fn the_tree_puts_folders_before_files_and_sorts_ignoring_case() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Shoot");
        for name in ["b.JPG", "A.jpg", "B2.jpg", "zeta/1.JPG", "Alpha/1.JPG", "beta/1.JPG"] {
            let path = root.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, name).unwrap();
        }
        let text = tree_listing(&root, &only(&[".JPG"])).unwrap().expect("có file").text;
        let want = [
            "Shoot",
            "├── Alpha",
            "│   └── 1.JPG",
            "├── beta",
            "│   └── 1.JPG",
            "├── zeta",
            "│   └── 1.JPG",
            "├── A.jpg",
            "├── b.JPG",
            "└── B2.jpg",
        ];
        assert_eq!(text, want.join(newline()));
    }

    #[test]
    fn the_tree_is_none_when_no_file_matches_even_if_folders_exist() {
        let dir = tempfile::tempdir().unwrap();
        let album = album(dir.path());
        assert_eq!(tree_listing(&album, &only(&[".MP4"])).unwrap(), None);
        // Thư mục chỉ có thư mục rỗng.
        let hollow = dir.path().join("Hollow");
        fs::create_dir_all(hollow.join("a/b/c")).unwrap();
        assert_eq!(tree_listing(&hollow, &only(&[".JPG"])).unwrap(), None);
        // Thư mục không có thật: lỗi, không phải "không có file".
        assert!(tree_listing(&dir.path().join("missing"), &only(&[".JPG"])).is_err());
    }

    #[test]
    fn a_folder_whose_name_looks_like_a_match_is_not_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Shoot");
        // Thư mục tên `Album.JPG` rỗng không phải file khớp; trong đó có `x.JPG` thì chỉ `x.JPG` là file.
        fs::create_dir_all(root.join("Empty.JPG")).unwrap();
        fs::create_dir_all(root.join("Album.JPG")).unwrap();
        fs::write(root.join("Album.JPG/x.JPG"), "x").unwrap();
        let listing = tree_listing(&root, &only(&[".JPG"])).unwrap().expect("có file");
        assert_eq!(listing.text, ["Shoot", "└── Album.JPG", "    └── x.JPG"].join(newline()));
        assert_eq!(listing.files, 1);
    }

    #[test]
    fn the_tree_root_is_the_folder_name_or_the_whole_path_without_one() {
        assert_eq!(tree_root_name(Path::new("/data/Khach/Dam_cuoi")), "Dam_cuoi");
        assert_eq!(tree_root_name(Path::new("/data/Khach/Dam_cuoi/")), "Dam_cuoi");
        assert_eq!(tree_root_name(Path::new("/")), "/", "gốc ổ đĩa không có tên thì dùng cả đường dẫn");
    }

    #[test]
    fn the_tree_output_goes_to_a_separate_file_and_is_the_same_as_the_listing() {
        let dir = tempfile::tempdir().unwrap();
        let album = album(dir.path());
        let out = build_list(&album, &only(&[".JPG"]), &ListOutput::Tree).unwrap().expect("có file");
        assert_eq!(out, album.join("Album_tree.txt"));
        let listing = tree_listing(&album, &only(&[".JPG"])).unwrap().expect("có file");
        assert_eq!(fs::read_to_string(&out).unwrap(), listing.text);
        assert!(!album.join("Album.txt").exists(), "cây không ghi đè file danh sách");

        // Hai kiểu cùng thư mục: mỗi kiểu một file.
        let list = build_list(&album, &only(&[".JPG"]), &ListOutput::default()).unwrap().expect("có file");
        assert_eq!(list, album.join("Album.txt"));
        assert_eq!(fs::read_to_string(&list).unwrap(), "c.JPG");
        assert_eq!(fs::read_to_string(&out).unwrap(), listing.text, "file cây vẫn nguyên");
        assert_eq!(ListOutput::Tree.file_name(Path::new("/x/Album")), "Album_tree.txt");
        assert_eq!(ListOutput::default().file_name(Path::new("/x/Album")), "Album.txt");
    }

    #[test]
    fn the_tree_handles_very_deep_folders_without_overflowing_the_stack() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Deep");
        let mut path = root.clone();
        for _ in 0..150 {
            path.push("d");
        }
        fs::create_dir_all(&path).unwrap();
        fs::write(path.join("end.JPG"), "x").unwrap();
        let listing = tree_listing(&root, &only(&[".JPG"])).unwrap().expect("có file");
        let lines: Vec<&str> = listing.text.split(newline()).collect();
        assert_eq!(lines.len(), 152, "gốc + 150 thư mục + 1 file");
        assert_eq!(lines[0], "Deep");
        assert!(lines[151].ends_with("└── end.JPG"), "{}", lines[151]);
        // Mỗi tầng thụt thêm đúng 4 ký tự và (vì là mục cuối) chỉ có khoảng trắng.
        assert_eq!(lines[151].chars().count(), 4 * 150 + "└── end.JPG".chars().count());
    }

    #[cfg(unix)]
    #[test]
    fn the_tree_does_not_follow_symlinked_folders() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Shoot");
        write(&root, "a.JPG");
        write(&dir.path().join("Outside"), "secret.JPG");
        std::os::unix::fs::symlink(dir.path().join("Outside"), root.join("link")).unwrap();
        // Vòng lặp: liên kết trỏ ngược lên chính thư mục gốc.
        std::os::unix::fs::symlink(&root, root.join("loop")).unwrap();
        let listing = tree_listing(&root, &only(&[".JPG"])).unwrap().expect("có file");
        assert_eq!(listing.text, ["Shoot", "└── a.JPG"].join(newline()));
        assert_eq!(listing.files, 1);
    }

    // ---- "Tất cả" (mọi file, không phân biệt đuôi) ----

    /// `Shoot` có ảnh, RAW, video và file lạ ở nhiều tầng, file rác của hệ điều hành và một thư mục tên như file.
    fn shoot(dir: &Path) -> PathBuf {
        let shoot = dir.join("Shoot");
        for name in [
            "b.JPG",
            "a.ARW",
            "c.mp4",
            "notes.txt",
            "noext",
            ".hidden",
            "Day1/x.CR3",
            "Day1/Deep/y.png",
            "Thumbs.db",
            ".DS_Store",
            "desktop.ini",
            "._b.JPG",
            "a.ARW.peatmp",
            "Day1/._x.CR3",
            "Day1/Thumbs.db",
            "Folder.JPG/inside.JPG",
        ] {
            write(&shoot, name);
        }
        fs::create_dir_all(shoot.join("Empty/Inner")).unwrap();
        shoot
    }

    fn sorted(mut names: Vec<String>) -> Vec<String> {
        names.sort();
        names
    }

    #[test]
    fn all_extensions_lists_every_file_of_the_folder_but_no_folders_and_no_junk() {
        let dir = tempfile::tempdir().unwrap();
        let shoot = shoot(dir.path());
        let names = sorted(list_names(&shoot, &ExtFilter::Any).unwrap());
        assert_eq!(names, [".hidden", "a.ARW", "b.JPG", "c.mp4", "noext", "notes.txt"]);
        // Danh sách chỉ lấy file nằm thẳng trong thư mục: không có `Day1`, `Empty`, `Folder.JPG`.
        let listing = list_content(&shoot, &ExtFilter::Any, &ListOutput::Names(ListFormat::Newline)).unwrap().unwrap();
        assert_eq!(listing.files, 6);
        assert_eq!(listing.text.split(newline()).count(), 6);
    }

    #[test]
    fn all_extensions_draws_every_file_of_every_folder_and_prunes_folders_without_files() {
        let dir = tempfile::tempdir().unwrap();
        let shoot = shoot(dir.path());
        let listing = tree_listing(&shoot, &ExtFilter::Any).unwrap().expect("có file");
        let want = [
            "Shoot",
            "├── Day1",
            "│   ├── Deep",
            "│   │   └── y.png",
            "│   └── x.CR3",
            "├── Folder.JPG",
            "│   └── inside.JPG",
            "├── .hidden",
            "├── a.ARW",
            "├── b.JPG",
            "├── c.mp4",
            "├── noext",
            "└── notes.txt",
        ];
        assert_eq!(listing.text, want.join(newline()));
        assert_eq!(listing.files, 9, "9 file: 6 ở gốc, x.CR3, y.png và inside.JPG");
        // Không có thư mục `Empty` (rỗng) và không có file rác ở tầng nào.
        assert!(!listing.text.contains("Empty") && !listing.text.contains("Thumbs") && !listing.text.contains("._"));
    }

    #[test]
    fn all_extensions_is_none_for_a_folder_without_files() {
        let dir = tempfile::tempdir().unwrap();
        let hollow = dir.path().join("Hollow");
        fs::create_dir_all(hollow.join("a/b")).unwrap();
        // Chỉ có file rác: cũng không có gì để liệt kê.
        write(&hollow, "Thumbs.db");
        write(&hollow, "a/.DS_Store");
        for output in every_output() {
            assert_eq!(list_content(&hollow, &ExtFilter::Any, &output).unwrap(), None, "{output:?}");
            assert_eq!(build_list(&hollow, &ExtFilter::Any, &output).unwrap(), None, "{output:?}");
        }
        assert!(list_content(&dir.path().join("missing"), &ExtFilter::Any, &ListOutput::default()).is_err());
        assert!(tree_listing(&dir.path().join("missing"), &ExtFilter::Any).is_err());
    }

    #[test]
    fn a_selection_without_extensions_lists_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let shoot = shoot(dir.path());
        let none = ExtFilter::Only(Vec::new());
        assert!(list_names(&shoot, &none).unwrap().is_empty());
        assert_eq!(tree_listing(&shoot, &none).unwrap(), None);
    }

    // ---- Chỉ liệt kê file, bỏ file rác và file danh sách của chính công cụ ----

    #[test]
    fn the_name_list_never_contains_folders_even_when_their_name_looks_like_a_match() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Shoot");
        write(&root, "a.JPG");
        write(&root, "Album.JPG/x.JPG");
        fs::create_dir_all(root.join("Empty.JPG")).unwrap();
        assert_eq!(list_names(&root, &only(&[".JPG"])).unwrap(), ["a.JPG"]);
    }

    #[test]
    fn macos_appledouble_files_are_never_listed() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Shoot");
        for name in ["a.JPG", "._a.JPG", "sub/b.JPG", "sub/._b.JPG"] {
            write(&root, name);
        }
        assert_eq!(list_names(&root, &only(&[".JPG"])).unwrap(), ["a.JPG"]);
        let tree = tree_listing(&root, &only(&[".JPG"])).unwrap().unwrap();
        assert_eq!(tree.text, ["Shoot", "├── sub", "│   └── b.JPG", "└── a.JPG"].join(newline()));
        assert_eq!(tree.files, 2);
    }

    #[test]
    fn the_lists_this_tool_wrote_are_not_listed_again() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Shoot");
        for name in ["a.JPG", "b.JPG", "sub/Shoot.txt", "sub/Shoot_tree.txt", "sub/c.JPG", "Other.txt"] {
            write(&root, name);
        }
        // Hai lần xuất liên tiếp ra hai file ở thư mục gốc, rồi liệt kê "Tất cả".
        build_list(&root, &only(&[".JPG"]), &ListOutput::default()).unwrap().unwrap();
        build_list(&root, &only(&[".JPG"]), &ListOutput::Tree).unwrap().unwrap();
        assert!(root.join("Shoot.txt").is_file() && root.join("Shoot_tree.txt").is_file());
        assert_eq!(sorted(list_names(&root, &ExtFilter::Any).unwrap()), ["Other.txt", "a.JPG", "b.JPG"]);
        assert_eq!(sorted(list_names(&root, &only(&[".TXT"])).unwrap()), ["Other.txt"]);
        // Cây: hai file ở gốc bị bỏ, còn file trùng tên nằm trong thư mục con thì vẫn là file của người dùng.
        let tree = tree_listing(&root, &ExtFilter::Any).unwrap().unwrap();
        let want = [
            "Shoot",
            "├── sub",
            "│   ├── c.JPG",
            "│   ├── Shoot.txt",
            "│   └── Shoot_tree.txt",
            "├── a.JPG",
            "├── b.JPG",
            "└── Other.txt",
        ];
        assert_eq!(tree.text, want.join(newline()));
        // Không phân biệt hoa thường (tên thư mục gõ khác hoa thường với file đã xuất).
        assert!(is_own_output(&root, "SHOOT.TXT") && is_own_output(&root, "shoot_TREE.txt"));
        assert!(!is_own_output(&root, "Shoot2.txt") && !is_own_output(&root, "Shoot.txt.bak"));
    }

    #[test]
    fn an_export_of_all_files_round_trips_as_a_filter_list_without_its_own_name() {
        use crate::tools::transfer::{FilterList, MatchMode, plan};

        let dir = tempfile::tempdir().unwrap();
        let album = dir.path().join("Album");
        for name in ["DSC1.JPG", "DSC1.ARW", "DSC2.ARW", "DSC3.mp4"] {
            write(&album, name);
        }
        // Xuất hai lần: lần hai không được kéo theo file `Album.txt` của lần một.
        let first = build_list(&album, &ExtFilter::Any, &ListOutput::default()).unwrap().unwrap();
        let second = build_list(&album, &ExtFilter::Any, &ListOutput::default()).unwrap().unwrap();
        assert_eq!(first, second);
        let list = FilterList::load(&second).unwrap();
        let out = dir.path().join("Out");
        let picked = plan(&album, &out, &ExtFilter::Any, false, Some((&list, MatchMode::Exact)));
        assert_eq!(picked.files.len(), 4, "{:?}", picked.files);
        assert!(picked.missing.is_empty(), "không có mục thừa như Album.txt: {:?}", picked.missing);
    }
}
