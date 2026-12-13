//! Tab Lọc file: "TẠO LIST" (`run_build_list`, nay là hai nút XUẤT .TXT và SAO CHÉP) và ba nút "Lọc RAW"
//! (`_execute_smart_sync`).
//!
//! Chỉ "TẠO LIST" tính phí (`tools`); ba nút lọc RAW miễn phí và không ghi log, đúng như bản Python. Các hàm ở đây
//! không hỏi người dùng gì: chọn thư mục/file TXT và hộp xác nhận "Di chuyển N file?" nằm ở giao diện, xen giữa
//! `prepare` -> `requests_*` -> `plan_matches` -> `write_report` -> `move_candidates` theo đúng thứ tự của Python.

use std::{
    collections::{HashMap, HashSet},
    fs, io,
    path::{Path, PathBuf},
};

use super::{
    DEFAULT_C1_FOLDERS, RAW_EXTS, SIDECAR_EXTS, has_ext,
    pathutil::{self, basename, ext_lower, listdir, splitext, stem_lower, walk},
    text::{digit_runs, extract_base_stem, parse_custom_exts, txt_tokens},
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
/// không được thoát hay đặt trong ngoặc: danh sách chỉ để đọc, dán đi nơi khác, hoặc nạp lại bằng "THEO TXT". Bộ đọc đó
/// (`requests_from_txt`) chỉ lấy các cụm chữ-số-`_`-`-` có ít nhất một chữ số nên không phụ thuộc kiểu ngăn cách: cả
/// bốn kiểu nạp lại ra cùng một danh sách yêu cầu (có test vòng tròn ở cuối file này).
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

// ---------------------------------------------------------------------------------------------------------------
// Lọc RAW: chuẩn bị
// ---------------------------------------------------------------------------------------------------------------

/// Kiểu thư mục dự án (`_get_project_type_and_dirs`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Project {
    /// Có thư mục "Capture" (Capture One): RAW nằm trong Capture, bản chọn dời vào `Selects` cạnh nó.
    C1 { capture: PathBuf, selects: PathBuf, root: PathBuf },
    /// Thư mục thường: RAW tìm ở thư mục này và các thư mục cùng cấp; bản chọn dời vào `Selects` ở thư mục cha.
    Normal { base: PathBuf, parent: PathBuf, dest: PathBuf },
}

impl Project {
    pub fn is_c1(&self) -> bool {
        matches!(self, Project::C1 { .. })
    }

    /// Nơi dời RAW được chọn tới.
    pub fn dest(&self) -> &Path {
        match self {
            Project::C1 { selects, .. } => selects,
            Project::Normal { dest, .. } => dest,
        }
    }

    /// Thư mục gốc để quét ảnh khách chọn ở chế độ tự động.
    pub fn scan_root(&self) -> &Path {
        match self {
            Project::C1 { root, .. } => root,
            Project::Normal { base, .. } => base,
        }
    }
}

/// Xác định kiểu dự án và TẠO thư mục `Selects` (kể cả khi sau đó không tìm thấy RAW nào, như Python).
pub fn project_config(dir: &Path) -> io::Result<Project> {
    for name in listdir(dir)? {
        let candidate = dir.join(&name);
        if name.to_lowercase() == "capture" && fs::metadata(&candidate).is_ok_and(|m| m.is_dir()) {
            let selects = dir.join("Selects");
            fs::create_dir_all(&selects)?;
            return Ok(Project::C1 { capture: candidate, selects, root: dir.to_path_buf() });
        }
    }
    // `os.path.dirname`: thư mục gốc ổ đĩa thì trả chính nó.
    let parent = dir.parent().map(Path::to_path_buf).unwrap_or_else(|| dir.to_path_buf());
    let dest = parent.join("Selects");
    fs::create_dir_all(&dest)?;
    Ok(Project::Normal { base: dir.to_path_buf(), parent, dest })
}

/// Từ điển RAW: tên viết thường -> đường dẫn. Giữ thứ tự thêm vào đầu tiên của mỗi tên; thêm lại cùng tên thì ghi đè
/// đường dẫn nhưng không đổi vị trí (đúng `dict` của Python), nên thư mục quét sau thắng khi trùng tên.
#[derive(Clone, Debug, Default)]
pub struct RawIndex {
    entries: Vec<(String, PathBuf)>,
    position: HashMap<String, usize>,
}

impl RawIndex {
    pub fn insert(&mut self, lower_name: String, path: PathBuf) {
        match self.position.get(&lower_name) {
            Some(&i) => self.entries[i].1 = path,
            None => {
                self.position.insert(lower_name.clone(), self.entries.len());
                self.entries.push((lower_name, path));
            }
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn get(&self, lower_name: &str) -> Option<&Path> {
        self.position.get(lower_name).map(|&i| self.entries[i].1.as_path())
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &Path)> {
        self.entries.iter().map(|(n, p)| (n.as_str(), p.as_path()))
    }
}

/// Quét sâu mọi RAW có sẵn.
pub fn find_raws(project: &Project) -> RawIndex {
    let mut search_dirs: Vec<PathBuf> = match project {
        Project::C1 { capture, .. } => vec![capture.clone()],
        Project::Normal { base, parent, .. } => {
            let mut dirs = vec![base.clone(), parent.clone()];
            for name in listdir(parent).unwrap_or_default() {
                let p2 = parent.join(&name);
                let is_dir = fs::metadata(&p2).is_ok_and(|m| m.is_dir());
                if is_dir && name.to_lowercase() != "raw_chon" && !dirs.contains(&p2) {
                    dirs.push(p2);
                }
            }
            dirs
        }
    };
    let mut index = RawIndex::default();
    for sd in search_dirs.drain(..) {
        walk(&sd, |root, _, files| {
            for f in files {
                if has_ext(RAW_EXTS, &ext_lower(f)) {
                    index.insert(f.to_lowercase(), root.join(f));
                }
            }
            true
        });
    }
    index
}

/// Kết quả bước chuẩn bị: kiểu dự án và các RAW có sẵn.
#[derive(Clone, Debug)]
pub struct Prepared {
    pub project: Project,
    pub raws: RawIndex,
}

pub fn prepare(dir: &Path) -> io::Result<Prepared> {
    let project = project_config(dir)?;
    let raws = find_raws(&project);
    Ok(Prepared { project, raws })
}

// ---------------------------------------------------------------------------------------------------------------
// Lọc RAW: thu thập yêu cầu
// ---------------------------------------------------------------------------------------------------------------

/// Chế độ "theo thư mục": mọi file có đuôi khớp trong thư mục khách trả về (quét sâu), lấy tên gốc.
pub fn requests_from_folder(folder: &Path, exts: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    walk(folder, |_, _, files| {
        out.extend(files.iter().filter(|f| matches_ext(f, exts)).map(|f| extract_base_stem(f)));
        true
    });
    out
}

/// Chế độ "theo TXT": các cụm chữ-số có ít nhất một chữ số. Không phải UTF-8 hợp lệ thì trả lỗi (Python ném ngoại lệ).
pub fn requests_from_txt(path: &Path) -> io::Result<Vec<String>> {
    Ok(txt_tokens(&fs::read_to_string(path)?))
}

/// Chế độ "tự động quét": ảnh khách đã chép vào dự án. Với dự án Capture One bỏ qua các thư mục hệ thống ở mọi cấp.
///
/// Giữ nguyên lỗi của bản Python: `DEFAULT_C1_FOLDERS` có "To_Delete" viết hoa mà tên thư mục được hạ chữ thường trước
/// khi so, nên thư mục To_Delete KHÔNG bị loại (ảnh đã dời vào đó vẫn được quét).
pub fn requests_from_project(project: &Project, exts: &[String]) -> Vec<String> {
    let c1 = project.is_c1();
    let mut out = Vec::new();
    walk(project.scan_root(), |_, dirs, files| {
        if c1 {
            dirs.retain(|d| !DEFAULT_C1_FOLDERS.contains(&d.to_lowercase().as_str()));
        }
        out.extend(files.iter().filter(|f| matches_ext(f, exts)).map(|f| extract_base_stem(f)));
        true
    });
    out
}

// ---------------------------------------------------------------------------------------------------------------
// Lọc RAW: so khớp
// ---------------------------------------------------------------------------------------------------------------

/// Tên đã tách sẵn để chấm điểm nhanh (số cuối cùng và độ dài tính theo điểm mã Unicode).
struct Stem {
    text: String,
    last_number: String,
    len: usize,
}

impl Stem {
    fn new(text: &str) -> Stem {
        Stem {
            text: text.to_string(),
            last_number: digit_runs(text).last().map(|s| s.to_string()).unwrap_or_default(),
            len: pathutil::py_len(text),
        }
    }
}

fn score(req: &Stem, raw: &Stem) -> f64 {
    if req.text == raw.text {
        return 100.0; // khớp hoàn hảo cả chữ lẫn số
    }
    if req.last_number.is_empty() || raw.last_number.is_empty() {
        return 0.0;
    }
    let len_diff = req.len.abs_diff(raw.len) as f64;
    if req.last_number == raw.last_number {
        // Cùng cụm số (DSC00034 và MNM00034): trừ nhẹ theo chênh lệch độ dài để chọn tên gần nhất.
        return 80.0 - (len_diff * 0.1);
    }
    // Chỉ hạ xuống `endswith` khi khách gửi thiếu số 0 (34 so với 00034).
    if pathutil::py_len(&req.last_number) >= 2 && raw.last_number.ends_with(req.last_number.as_str()) {
        return 50.0 - (len_diff * 0.1);
    }
    0.0
}

/// `_get_match_score(req_stem, raw_stem)`.
pub fn match_score(req_stem: &str, raw_stem: &str) -> f64 {
    score(&Stem::new(req_stem), &Stem::new(raw_stem))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ErrorEntry {
    pub request: String,
    /// Rỗng: không tìm thấy RAW nào. Ngược lại: các tên RAW (viết thường) hòa điểm cao nhất, cần xem tay.
    pub conflicts: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SyncPlan {
    /// RAW sẽ được dời (không trùng, theo thứ tự yêu cầu).
    pub candidates: Vec<PathBuf>,
    pub errors: Vec<ErrorEntry>,
}

/// Chấm điểm từng yêu cầu (đã loại trùng, viết thường) với mọi RAW có sẵn.
///
/// Python dùng `set` nên thứ tự yêu cầu và thứ tự dời file là ngẫu nhiên; ở đây giữ thứ tự xuất hiện đầu tiên cho kết quả
/// ổn định, còn tập file được dời và nội dung báo cáo thì y hệt.
pub fn plan_matches(requests: &[String], raws: &RawIndex) -> SyncPlan {
    let mut seen = HashSet::new();
    let unique: Vec<String> = requests.iter().map(|r| r.to_lowercase()).filter(|r| seen.insert(r.clone())).collect();

    let prepared: Vec<(&str, &Path, Stem)> =
        raws.iter().map(|(name, path)| (name, path, Stem::new(splitext(name).0))).collect();

    let mut plan = SyncPlan::default();
    let mut picked: HashSet<&Path> = HashSet::new();
    for req in &unique {
        let req_stem = Stem::new(req);
        let mut scored: Vec<(f64, &str, &Path)> = prepared
            .iter()
            .filter_map(|(name, path, stem)| {
                let s = score(&req_stem, stem);
                (s > 0.0).then_some((s, *name, *path))
            })
            .collect();
        // Điểm cao trước; hòa thì giữ thứ tự gốc (sort ổn định như `sort(reverse=True)` của Python).
        scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));

        match scored.as_slice() {
            [] => plan.errors.push(ErrorEntry { request: req.clone(), conflicts: Vec::new() }),
            [only] => {
                if picked.insert(only.2) {
                    plan.candidates.push(only.2.to_path_buf());
                }
            }
            [first, second, ..] => {
                if first.0 > second.0 {
                    if picked.insert(first.2) {
                        plan.candidates.push(first.2.to_path_buf());
                    }
                } else {
                    let conflicts = scored.iter().filter(|c| c.0 == first.0).map(|c| c.1.to_string()).collect();
                    plan.errors.push(ErrorEntry { request: req.clone(), conflicts });
                }
            }
        }
    }
    plan
}

// ---------------------------------------------------------------------------------------------------------------
// Báo cáo và di chuyển
// ---------------------------------------------------------------------------------------------------------------

pub const REPORT_FILE: &str = "Danh_sach_kiem_tra_lai.txt";

/// Nội dung file báo cáo (tiếng Việt cố định như bản Python, không theo ngôn ngữ giao diện).
pub fn report_text(errors: &[ErrorEntry]) -> String {
    let nl = newline();
    let mut out = String::new();
    out.push_str(&format!("DANH SÁCH FILE LỖI / TRÙNG LẶP / KHÔNG TÌM THẤY{nl}"));
    out.push_str(&format!("{}{nl}{nl}", "=".repeat(60)));
    for e in errors {
        if e.conflicts.is_empty() {
            out.push_str(&format!("[Không tìm thấy] Yêu cầu: {}{nl}", e.request));
        } else {
            out.push_str(&format!(
                "[BỊ TRÙNG TÊN] Yêu cầu: {} -> Khớp với {} file RAW thực tế:{nl}",
                e.request,
                e.conflicts.len()
            ));
            for c in &e.conflicts {
                out.push_str(&format!("   ---> {c}{nl}"));
            }
        }
        out.push_str(&format!("{}{nl}", "-".repeat(60)));
    }
    out
}

/// Ghi báo cáo vào thư mục dự án (không phải thư mục cha), trả đường dẫn file.
pub fn write_report(project_dir: &Path, errors: &[ErrorEntry]) -> io::Result<PathBuf> {
    let path = project_dir.join(REPORT_FILE);
    fs::write(&path, report_text(errors))?;
    Ok(path)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MoveSummary {
    pub moved_raw: usize,
    pub moved_side: usize,
}

/// Dời các RAW đã chọn (và sidecar đi kèm) vào thư mục `Selects`. `progress(đã xong, tổng, tên file)` được gọi sau mỗi
/// RAW. RAW đã có sẵn ở đích thì không dời nhưng vẫn được đếm (như Python); lỗi của một file chỉ bỏ qua file đó.
pub fn move_candidates(
    project: &Project,
    candidates: &[PathBuf],
    mut progress: impl FnMut(usize, usize, &str),
) -> MoveSummary {
    let dest_dir = project.dest();
    let total = candidates.len();
    let mut summary = MoveSummary::default();
    let mut listings: HashMap<PathBuf, Vec<String>> = HashMap::new();

    for (idx, rp) in candidates.iter().enumerate() {
        let fname = basename(rp);
        let raw_dir = rp.parent().map(Path::to_path_buf).unwrap_or_default();
        // Danh sách thư mục chụp một lần, trước khi dời file nào của nó.
        let listing = listings.entry(raw_dir.clone()).or_insert_with(|| listdir(&raw_dir).unwrap_or_default());

        let dest_path = dest_dir.join(rp.file_name().unwrap_or_default());
        if !pathutil::exists(&dest_path)
            && let Err(e) = pathutil::move_file(rp, &dest_path)
        {
            crate::diag::log(format!("Lỗi khi chuyển {fname}: {e}"));
            continue;
        }
        summary.moved_raw += 1;
        progress(idx + 1, total, &fname);

        let raw_stem = stem_lower(&fname);
        for sf in listing.iter() {
            let (stem, ext) = splitext(sf);
            let (stem, ext) = (stem.to_lowercase(), ext.to_lowercase());
            if has_ext(SIDECAR_EXTS, &ext) && (stem == raw_stem || stem.starts_with(&format!("{raw_stem}."))) {
                let (src, dst) = (raw_dir.join(sf), dest_dir.join(sf));
                if pathutil::exists(&src) && !pathutil::exists(&dst) {
                    match pathutil::move_file(&src, &dst) {
                        Ok(()) => summary.moved_side += 1,
                        Err(e) => {
                            // Python bắt ngoại lệ ở cấp từng RAW: một sidecar lỗi thì bỏ nốt các sidecar còn lại của RAW này.
                            crate::diag::log(format!("Lỗi khi chuyển {sf}: {e}"));
                            break;
                        }
                    }
                }
            }
        }
    }
    summary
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

    /// "THEO TXT" nạp lại được cả bốn định dạng: mỗi định dạng ra đúng các tên đã xuất, theo đúng thứ tự trong file.
    #[test]
    fn every_list_format_loads_back_through_the_txt_reader() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path().join("Album");
        // Tên thường gặp của Sony/Canon/Fuji/Panasonic: gạch dưới, gạch ngang, hoa thường lẫn lộn.
        let stems = ["DSC00034", "IMG_0035", "MNM-00036", "_MG_0037", "dsc_00038", "A9", "P1000039"];
        for stem in stems {
            write(&d, &format!("{stem}.JPG"));
        }
        write(&d, "ghi_chu.JPG"); // không có chữ số: bộ đọc bỏ qua như bản Python
        let exts = exts(&[".JPG"]);

        for format in ListFormat::ALL {
            let out = build_list(&d, &exts, format).unwrap().expect("có file");
            let names = list_names(&d, &exts).unwrap();
            assert_eq!(names.len(), stems.len() + 1);
            let in_file_order: Vec<String> = names
                .iter()
                .map(|n| n.trim_end_matches(".JPG").to_string())
                .filter(|s| s.bytes().any(|b| b.is_ascii_digit()))
                .collect();
            let loaded = requests_from_txt(&out).unwrap();
            assert_eq!(loaded, in_file_order, "{format:?}");
            let mut sorted = loaded.clone();
            sorted.sort();
            let mut expected: Vec<String> = stems.iter().map(|s| s.to_string()).collect();
            expected.sort();
            assert_eq!(sorted, expected, "{format:?}: đủ mọi tên có chữ số, không thừa không thiếu");
        }
    }

    /// Kể cả khi tên file lẻ loi (chứa khoảng trắng, dấu phẩy, chấm phẩy, ngoặc, đuôi có chữ số) thì bốn định dạng vẫn
    /// cho bộ đọc đúng cùng một dãy yêu cầu: các ký tự ngăn cách đều không thuộc `[A-Za-z0-9_-]` nên chỉ là chỗ ngắt cụm.
    #[test]
    fn the_txt_reader_gives_the_same_requests_for_all_four_formats_even_with_odd_names() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path().join("Odd");
        for name in ["IMG_0001.CR2", "IMG_0002 (1).CR2", "IMG 0003.CR2", "A,B_0004.CR2", "C;D_0005.CR2", "x.CR2"] {
            write(&d, name);
        }
        let exts = exts(&[".CR2"]);

        let mut per_format = Vec::new();
        for format in ListFormat::ALL {
            let out = build_list(&d, &exts, format).unwrap().expect("có file");
            per_format.push((format, requests_from_txt(&out).unwrap()));
        }
        let (_, first) = &per_format[0];
        assert!(first.iter().any(|t| t == "IMG_0001") && first.iter().any(|t| t == "B_0004"), "{first:?}");
        assert!(first.iter().any(|t| t == "CR2"), "đuôi có chữ số cũng là một cụm, như bản Python: {first:?}");
        for (format, tokens) in &per_format {
            assert_eq!(tokens, first, "{format:?}");
        }
    }

    // ---- dự án ----

    #[test]
    fn capture_folder_makes_a_c1_project_and_creates_selects() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("Job");
        fs::create_dir_all(project.join("CAPTURE")).unwrap();
        let cfg = project_config(&project).unwrap();
        assert!(cfg.is_c1());
        assert_eq!(cfg.dest(), project.join("Selects"));
        assert_eq!(cfg.scan_root(), project);
        assert!(project.join("Selects").is_dir());
        match cfg {
            Project::C1 { capture, .. } => assert_eq!(capture, project.join("CAPTURE")),
            _ => unreachable!(),
        }
    }

    #[test]
    fn plain_folder_selects_next_to_it() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("Job");
        fs::create_dir_all(&project).unwrap();
        let cfg = project_config(&project).unwrap();
        assert!(!cfg.is_c1());
        assert_eq!(cfg.dest(), dir.path().join("Selects"));
        assert_eq!(cfg.scan_root(), project);
        assert!(dir.path().join("Selects").is_dir());
    }

    #[test]
    fn raw_search_covers_c1_capture_only() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("Job");
        write(&project.join("Capture/day1"), "A1.ARW");
        write(&project, "OUTSIDE.ARW");
        write(&project.join("Capture"), "notes.txt");
        let prepared = prepare(&project).unwrap();
        let names: Vec<&str> = prepared.raws.iter().map(|(n, _)| n).collect();
        assert_eq!(names, ["a1.arw"]);
    }

    #[test]
    fn raw_search_for_plain_folder_covers_siblings_and_later_wins() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let base = root.join("Khach");
        fs::create_dir_all(&base).unwrap();
        write(&base, "X1.ARW");
        write(&root.join("RAW_A"), "X2.arw");
        write(&root.join("raw_chon"), "X3.ARW"); // vẫn được quét qua thư mục cha
        write(root, "X4.CR2");
        write(&root.join("A"), "DUP.ARW");
        write(&root.join("B"), "dup.arw"); // cùng tên (không phân biệt hoa thường) ở thư mục quét sau -> ghi đè
        let prepared = prepare(&base).unwrap();
        let mut names: Vec<&str> = prepared.raws.iter().map(|(n, _)| n).collect();
        names.sort();
        assert_eq!(names, ["dup.arw", "x1.arw", "x2.arw", "x3.arw", "x4.cr2"]);
        assert_eq!(prepared.raws.len(), 5);
        // hai thư mục A và B cùng liệt kê dup.arw; thư mục quét sau (B) thắng
        let winner = prepared.raws.get("dup.arw").unwrap();
        assert!(winner.ends_with("B/dup.arw") || winner.ends_with("A/DUP.ARW"));
        assert!(prepared.project.dest().is_dir());
    }

    #[test]
    fn raw_index_overwrite_keeps_first_position() {
        let mut idx = RawIndex::default();
        idx.insert("a.arw".into(), PathBuf::from("/1/a.arw"));
        idx.insert("b.arw".into(), PathBuf::from("/1/b.arw"));
        idx.insert("a.arw".into(), PathBuf::from("/2/a.arw"));
        let order: Vec<_> = idx.iter().map(|(n, p)| (n.to_string(), p.to_path_buf())).collect();
        assert_eq!(
            order,
            [("a.arw".to_string(), PathBuf::from("/2/a.arw")), ("b.arw".to_string(), PathBuf::from("/1/b.arw"))]
        );
        assert!(!idx.is_empty());
    }

    // ---- thu thập yêu cầu ----

    #[test]
    fn requests_from_folder_use_base_stems() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "DSC00034_12.JPG");
        write(&dir.path().join("deep"), "DSC00035_edit.jpg");
        write(dir.path(), "DSC00036.png"); // đuôi không chọn
        let mut got = requests_from_folder(dir.path(), &exts(&[".JPG"]));
        got.sort();
        assert_eq!(got, ["dsc00034", "dsc00035"]);
    }

    #[test]
    fn requests_from_txt_find_tokens_and_reject_bad_encoding() {
        let dir = tempfile::tempdir().unwrap();
        let ok = write(dir.path(), "list.txt");
        fs::write(&ok, "Chọn: DSC00034, MNM00035\nhết").unwrap();
        assert_eq!(requests_from_txt(&ok).unwrap(), ["DSC00034", "MNM00035"]);
        let bad = dir.path().join("ansi.txt");
        fs::write(&bad, [0x43, 0xE1, 0x31, 0x32]).unwrap(); // "Cá12" kiểu ANSI, không phải UTF-8
        assert!(requests_from_txt(&bad).is_err());
        assert!(requests_from_txt(&dir.path().join("missing.txt")).is_err());
    }

    #[test]
    fn auto_scan_skips_system_folders_for_c1_but_not_to_delete() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("Job");
        fs::create_dir_all(project.join("Capture")).unwrap();
        write(&project.join("Capture"), "RAWONLY1.jpg"); // thư mục Capture bị loại
        write(&project.join("Selects"), "SEL2.jpg"); // bị loại
        write(&project.join("Output"), "OUT3.jpg"); // bị loại
        write(&project.join("Khach"), "CLIENT4.jpg"); // được quét
        write(&project.join("To_Delete"), "OLD5.jpg"); // lỗi gốc: KHÔNG bị loại
        write(&project, "TOP6.jpg");
        let cfg = project_config(&project).unwrap();
        assert!(cfg.is_c1());
        let mut got = requests_from_project(&cfg, &exts(&[".JPG"]));
        got.sort();
        assert_eq!(got, ["client4", "old5", "top6"]);
    }

    #[test]
    fn auto_scan_of_plain_project_skips_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("Job");
        write(&project.join("Selects"), "S1.jpg");
        write(&project.join("Sub"), "S2.jpg");
        let cfg = project_config(&project).unwrap();
        let mut got = requests_from_project(&cfg, &exts(&[".JPG"]));
        got.sort();
        assert_eq!(got, ["s1", "s2"]);
    }

    // ---- so khớp ----

    #[test]
    fn scores_follow_python() {
        assert_eq!(match_score("dsc00034", "dsc00034"), 100.0);
        assert_eq!(match_score("dsc00034", "mnm00034"), 80.0);
        assert!((match_score("dsc00034", "aamnm00034") - 79.8).abs() < 1e-9, "chênh 2 ký tự trừ 0.2");
        assert_eq!(match_score("34", "dsc00034"), 50.0 - 6.0 * 0.1);
        assert_eq!(match_score("5", "dsc00005"), 0.0, "1 chữ số thì không dùng endswith");
        assert_eq!(match_score("dsc00034", "dsc10034"), 0.0);
        assert_eq!(match_score("abc", "dsc00034"), 0.0);
        assert_eq!(match_score("dsc00034", "abc"), 0.0);
        // so cụm số CUỐI CÙNG: "img1_00034" -> "00034"
        assert_eq!(match_score("img1_00034", "dsc00034"), 80.0 - 2.0 * 0.1);
    }

    fn index(names: &[&str]) -> RawIndex {
        let mut idx = RawIndex::default();
        for n in names {
            idx.insert(n.to_lowercase(), PathBuf::from(format!("/raw/{n}")));
        }
        idx
    }

    #[test]
    fn unique_best_match_is_picked() {
        let raws = index(&["MNM00034.ARW", "MNM10034.ARW", "MNM00035.ARW"]);
        let plan = plan_matches(&["dsc00034".to_string()], &raws);
        // MNM00034 = 80, MNM10034 = 0 (cụm số khác nhau, "00034" không phải hậu tố của "10034") -> chỉ một ứng viên
        assert_eq!(plan.candidates, [PathBuf::from("/raw/MNM00034.ARW")]);
        assert!(plan.errors.is_empty());
    }

    #[test]
    fn top_score_wins_over_a_weaker_second() {
        let raws = index(&["MNM00034.ARW", "AAMNM00034.ARW"]);
        let plan = plan_matches(&["dsc00034".to_string()], &raws);
        // 80 - 0 = 80 (độ dài bằng nhau) thắng 80 - 0.2
        assert_eq!(plan.candidates, [PathBuf::from("/raw/MNM00034.ARW")]);
        assert!(plan.errors.is_empty());
    }

    #[test]
    fn exact_ties_are_reported_not_moved() {
        let raws = index(&["MNM00034.ARW", "XYZ00034.ARW", "OTHER00035.ARW"]);
        let plan = plan_matches(&["dsc00034".to_string()], &raws);
        assert!(plan.candidates.is_empty());
        assert_eq!(
            plan.errors,
            [ErrorEntry { request: "dsc00034".into(), conflicts: vec!["mnm00034.arw".into(), "xyz00034.arw".into()] }]
        );
    }

    #[test]
    fn missing_requests_are_reported_and_duplicates_collapse() {
        let raws = index(&["A00001.ARW"]);
        let reqs = ["B99999", "b99999", "x00001", "X00001"].map(String::from);
        let plan = plan_matches(&reqs, &raws);
        assert_eq!(plan.errors, [ErrorEntry { request: "b99999".into(), conflicts: vec![] }]);
        assert_eq!(plan.candidates, [PathBuf::from("/raw/A00001.ARW")], "hai yêu cầu cùng một RAW chỉ dời một lần");
    }

    #[test]
    fn short_numbers_match_by_suffix() {
        let raws = index(&["DSC00034.ARW"]);
        assert_eq!(plan_matches(&["34".to_string()], &raws).candidates.len(), 1);
        assert_eq!(plan_matches(&["4".to_string()], &raws).candidates.len(), 0);
    }

    // ---- báo cáo ----

    #[test]
    fn report_has_the_python_layout() {
        let errors = vec![
            ErrorEntry { request: "dsc1".into(), conflicts: vec![] },
            ErrorEntry { request: "dsc2".into(), conflicts: vec!["a2.arw".into(), "b2.arw".into()] },
        ];
        let nl = newline();
        let expected = format!(
            "DANH SÁCH FILE LỖI / TRÙNG LẶP / KHÔNG TÌM THẤY{nl}{eq}{nl}{nl}[Không tìm thấy] Yêu cầu: dsc1{nl}{dash}{nl}[BỊ TRÙNG TÊN] Yêu cầu: dsc2 -> Khớp với 2 file RAW thực tế:{nl}   ---> a2.arw{nl}   ---> b2.arw{nl}{dash}{nl}",
            eq = "=".repeat(60),
            dash = "-".repeat(60)
        );
        assert_eq!(report_text(&errors), expected);

        let dir = tempfile::tempdir().unwrap();
        let path = write_report(dir.path(), &errors).unwrap();
        assert_eq!(path, dir.path().join("Danh_sach_kiem_tra_lai.txt"));
        assert_eq!(fs::read_to_string(path).unwrap(), expected);
    }

    // ---- di chuyển ----

    #[test]
    fn moves_raw_with_its_sidecars_and_reports_progress() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("Job");
        let cap = project.join("Capture");
        let a = write(&cap, "A1.ARW");
        write(&cap, "A1.xmp");
        write(&cap, "A1.arw.xmp"); // tên + đuôi gốc
        write(&cap, "A10.xmp"); // KHÔNG phải sidecar của A1
        write(&cap, "A1.jpg"); // không phải sidecar
        let b = write(&cap, "B2.ARW");
        let prepared = prepare(&project).unwrap();

        let mut events = Vec::new();
        let summary = move_candidates(&prepared.project, &[a.clone(), b.clone()], |done, total, name| {
            events.push((done, total, name.to_string()));
        });
        assert_eq!(summary, MoveSummary { moved_raw: 2, moved_side: 2 });
        assert_eq!(events, [(1, 2, "A1.ARW".to_string()), (2, 2, "B2.ARW".to_string())]);
        let sel = project.join("Selects");
        for moved in ["A1.ARW", "A1.xmp", "A1.arw.xmp", "B2.ARW"] {
            assert!(sel.join(moved).exists(), "{moved}");
        }
        assert!(cap.join("A10.xmp").exists() && cap.join("A1.jpg").exists());
        assert!(!a.exists() && !b.exists());
    }

    #[test]
    fn existing_destination_is_kept_but_still_counted() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("Job");
        let cap = project.join("Capture");
        let a = write(&cap, "A1.ARW");
        write(&cap, "A1.xmp");
        let prepared = prepare(&project).unwrap();
        fs::write(project.join("Selects/A1.ARW"), b"already there").unwrap();
        let summary = move_candidates(&prepared.project, std::slice::from_ref(&a), |_, _, _| {});
        assert_eq!(summary.moved_raw, 1);
        assert_eq!(summary.moved_side, 1, "sidecar vẫn được dời vì chưa có ở đích");
        assert!(a.exists(), "RAW không bị ghi đè hay xoá");
        assert_eq!(fs::read(project.join("Selects/A1.ARW")).unwrap(), b"already there");
    }

    #[test]
    fn missing_source_is_skipped_without_counting() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("Job");
        fs::create_dir_all(project.join("Capture")).unwrap();
        let prepared = prepare(&project).unwrap();
        let ghost = project.join("Capture/ghost.ARW");
        let mut called = false;
        let summary = move_candidates(&prepared.project, &[ghost], |_, _, _| called = true);
        assert_eq!(summary, MoveSummary::default());
        assert!(!called);
    }

    #[test]
    fn end_to_end_plain_folder_flow() {
        // Khách trả về ảnh JPG, lọc ra RAW ở thư mục cùng cấp rồi dời vào Selects.
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let client = root.join("Khach");
        write(&client, "DSC00034_edit.JPG");
        write(&client, "DSC00099.JPG");
        write(&root.join("RAW"), "DSC00034.ARW");
        write(&root.join("RAW"), "DSC00034.xmp");
        write(&root.join("RAW"), "DSC00050.ARW");
        let prepared = prepare(&client).unwrap();
        assert_eq!(prepared.raws.len(), 2);
        let reqs = requests_from_project(&prepared.project, &exts(&[".JPG"]));
        let plan = plan_matches(&reqs, &prepared.raws);
        assert_eq!(plan.candidates.len(), 1);
        assert_eq!(plan.errors, [ErrorEntry { request: "dsc00099".into(), conflicts: vec![] }]);
        let summary = move_candidates(&prepared.project, &plan.candidates, |_, _, _| {});
        assert_eq!(summary, MoveSummary { moved_raw: 1, moved_side: 1 });
        assert!(root.join("Selects/DSC00034.ARW").exists() && root.join("Selects/DSC00034.xmp").exists());
        assert!(root.join("RAW/DSC00050.ARW").exists());
    }
}
