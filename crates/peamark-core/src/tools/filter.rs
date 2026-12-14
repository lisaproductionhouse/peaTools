//! Tab Tạo list: "TẠO LIST" (`run_build_list` của bản Python, nay là hai nút XUẤT .TXT và SAO CHÉP) liệt kê tên các file
//! của một thư mục theo các đuôi đã chọn, rồi ghi ra `<tên thư mục>.txt` hoặc đưa vào clipboard.
//!
//! Tab này tính phí (`tools`). Các hàm ở đây không hỏi người dùng gì. Danh sách xuất ra nạp lại được ở tab Lọc file làm
//! danh sách lọc (`transfer::FilterList`).

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use super::{
    pathutil::{basename, listdir},
    text::parse_custom_exts,
};

/// Xuống dòng mà `open(path, "w")` của Python ghi ra: `\r\n` trên Windows, `\n` nơi khác.
pub fn newline() -> &'static str {
    if cfg!(windows) { "\r\n" } else { "\n" }
}

/// Các ô tick đuôi file (`build_ext_vars`), theo thứ tự hiển thị; chỉ `.JPG` được tick sẵn.
pub const BUILD_EXTS: [&str; 5] = [".ARW", ".CR2", ".JPG", ".PNG", ".MP4"];
pub const DEFAULT_CHECKED_EXT: &str = ".JPG";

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

/// Kiểu ngăn cách giữa các tên file trong danh sách của tab Tạo list. Bản Python chỉ có `Lines`; ba kiểu còn lại là thêm
/// mới theo yêu cầu của chủ dự án.
///
/// Danh sách không có ký tự ngăn cách ở cuối. Tên file chứa chính ký tự ngăn cách (dấu phẩy, chấm phẩy, khoảng trắng)
/// không được thoát hay đặt trong ngoặc: danh sách chỉ để đọc, dán đi nơi khác, hoặc nạp lại làm danh sách lọc của tab Lọc
/// file (`transfer::FilterList` tách theo xuống dòng, dấu phẩy, chấm phẩy và, với danh sách một hàng, khoảng trắng): cả
/// bốn kiểu nạp lại chọn cùng các file (có test vòng tròn ở cuối file này).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ListFormat {
    /// Mỗi file một hàng (xuống dòng), đúng như bản Python. Mặc định.
    #[default]
    Lines,
    /// Cách nhau bởi dấu phẩy và một khoảng trắng: `a.JPG, b.JPG`.
    Comma,
    /// Cách nhau bởi dấu chấm phẩy và một khoảng trắng: `a.JPG; b.JPG`.
    Semicolon,
    /// Một hàng, cách nhau bởi một khoảng trắng: `a.JPG b.JPG`.
    Space,
}

impl ListFormat {
    /// Bốn kiểu theo thứ tự hiển thị trên giao diện.
    pub const ALL: [ListFormat; 4] = [ListFormat::Lines, ListFormat::Comma, ListFormat::Semicolon, ListFormat::Space];

    /// Chuỗi đặt giữa hai tên file liền nhau. Xuống dòng theo hệ điều hành như file Python ghi ra (`newline`).
    pub fn separator(self) -> &'static str {
        match self {
            ListFormat::Lines => newline(),
            ListFormat::Comma => ", ",
            ListFormat::Semicolon => "; ",
            ListFormat::Space => " ",
        }
    }

    /// Nội dung danh sách: các tên nối bằng `separator`, không có ký tự ngăn cách thừa ở đầu hay cuối. Nội dung này
    /// là chuỗi nằm trong file `.txt` (nút XUẤT .TXT) và cũng là chuỗi đưa vào clipboard (nút SAO CHÉP).
    pub fn join(self, names: &[String]) -> String {
        names.join(self.separator())
    }
}

/// Các mục trong thư mục có đuôi khớp, theo thứ tự của `os.listdir`; thư mục con trùng đuôi cũng được liệt kê như Python.
pub fn list_names(dir: &Path, exts: &[String]) -> io::Result<Vec<String>> {
    Ok(listdir(dir)?.into_iter().filter(|f| matches_ext(f, exts)).collect())
}

/// Ghi `<tên thư mục>.txt` gồm các mục trong thư mục có đuôi khớp (`list_names`), ngăn cách theo `format`. Không có mục
/// nào thì không ghi gì và trả `None`.
pub fn build_list(dir: &Path, exts: &[String], format: ListFormat) -> io::Result<Option<PathBuf>> {
    let names = list_names(dir, exts)?;
    if names.is_empty() {
        return Ok(None);
    }
    // `Path::file_name` bỏ dấu `\` cuối ("D:\Anh\" -> "Anh"); Python trả "" và ra file ".txt".
    let out = dir.join(format!("{}.txt", basename(dir)));
    fs::write(&out, format.join(&names))?;
    Ok(Some(out))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn write(dir: &Path, name: &str) -> PathBuf {
        fs::create_dir_all(dir).unwrap();
        let p = dir.join(name);
        fs::write(&p, name.as_bytes()).unwrap();
        p
    }

    fn exts(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    // ---- TẠO LIST ----

    #[test]
    fn extension_list_combines_checked_and_custom() {
        assert_eq!(collect_exts(&[".jpg"], ""), [".JPG"]);
        assert_eq!(collect_exts(&[".JPG", ".ARW"], "png, .cr3"), [".JPG", ".ARW", ".PNG", ".CR3"]);
        assert!(collect_exts(&[], "  ").is_empty());
        assert_eq!(BUILD_EXTS, [".ARW", ".CR2", ".JPG", ".PNG", ".MP4"]);
        assert_eq!(DEFAULT_CHECKED_EXT, ".JPG");
    }

    #[test]
    fn matches_extension_case_insensitively() {
        let e = exts(&[".JPG"]);
        assert!(matches_ext("a.jpg", &e) && matches_ext("A.JPG", &e) && matches_ext("x.y.Jpg", &e));
        assert!(!matches_ext("a.jpeg", &e) && !matches_ext("jpg", &e));
        // `endswith` thuần tuý: ".JPG" khớp cả "photo.tmp.JPG" nhưng "x.JPG.bak" thì không
        assert!(!matches_ext("x.JPG.bak", &e));
    }

    #[test]
    fn build_list_writes_names_one_per_line() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path().join("Album");
        write(&d, "b.jpg");
        write(&d, "a.JPG");
        write(&d, "c.png");
        let out = build_list(&d, &exts(&[".JPG"]), ListFormat::Lines).unwrap().expect("có file");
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
        for format in ListFormat::ALL {
            assert_eq!(build_list(dir.path(), &exts(&[".JPG"]), format).unwrap(), None);
            assert!(build_list(&dir.path().join("missing"), &exts(&[".JPG"]), format).is_err());
        }
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1, "không tạo file nào");
        assert!(list_names(&dir.path().join("missing"), &exts(&[".JPG"])).is_err());
        assert!(list_names(dir.path(), &exts(&[".JPG"])).unwrap().is_empty());
    }

    #[test]
    fn list_formats_join_names_with_their_separator() {
        let names: Vec<String> = ["a.JPG", "b.JPG", "c.JPG"].iter().map(|s| s.to_string()).collect();
        assert_eq!(ListFormat::default(), ListFormat::Lines, "mặc định là mỗi file một hàng");
        assert_eq!(ListFormat::ALL, [ListFormat::Lines, ListFormat::Comma, ListFormat::Semicolon, ListFormat::Space]);
        assert_eq!(ListFormat::Lines.join(&names), ["a.JPG", "b.JPG", "c.JPG"].join(newline()));
        assert_eq!(ListFormat::Comma.join(&names), "a.JPG, b.JPG, c.JPG");
        assert_eq!(ListFormat::Semicolon.join(&names), "a.JPG; b.JPG; c.JPG");
        assert_eq!(ListFormat::Space.join(&names), "a.JPG b.JPG c.JPG");
        assert_eq!(ListFormat::Comma.separator(), ", ");
        assert_eq!(ListFormat::Semicolon.separator(), "; ");
        assert_eq!(ListFormat::Space.separator(), " ");
        // Một tên: không có ký tự ngăn cách thừa; không có tên nào: chuỗi rỗng.
        for format in ListFormat::ALL {
            assert_eq!(format.join(&names[..1]), "a.JPG", "{format:?}");
            assert_eq!(format.join(&[]), "", "{format:?}");
        }
    }

    #[test]
    fn build_list_writes_the_chosen_separator() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path().join("Album");
        for name in ["b.jpg", "a.JPG", "c.png"] {
            write(&d, name);
        }
        for format in ListFormat::ALL {
            let out = build_list(&d, &exts(&[".JPG"]), format).unwrap().expect("có file");
            assert_eq!(out, d.join("Album.txt"), "{format:?}");
            let text = fs::read_to_string(&out).unwrap();
            // Đúng hai tên và một ký tự ngăn cách ở giữa, không có gì thừa ở đầu hay cuối (thứ tự là của listdir).
            let sep = format.separator();
            assert!(text == format!("a.JPG{sep}b.jpg") || text == format!("b.jpg{sep}a.JPG"), "{format:?}: {text:?}");
        }
    }

    /// Danh sách xuất ra (cả bốn định dạng) nạp lại được ở tab Lọc file làm danh sách lọc: mỗi định dạng chọn đúng các
    /// file đã liệt kê, không thiếu không thừa.
    #[test]
    fn every_list_format_loads_back_as_a_filter_list() {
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

        for format in ListFormat::ALL {
            let out = build_list(&album, &exts(&[".JPG"]), format).unwrap().expect("có file");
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
}
