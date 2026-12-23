//! Tab Lọc file ("Lọc & Sao chép"): lấy các file có đuôi đã chọn trong thư mục nguồn (RAW của các hãng máy ảnh, đuôi tuỳ ý,
//! hoặc mọi file khi chọn [`ExtFilter::Any`]), tuỳ chọn chỉ giữ những file có trong một danh sách lọc (file `.txt` hoặc
//! một thư mục), rồi sao chép hoặc di chuyển sang thư mục đích.
//!
//! Luồng này học theo màn "Quản lý & Sao chép File RAW" của RAW Preset Toolkit, khác ở chỗ thư mục đích không có sẵn trên
//! giao diện: giao diện chỉ hỏi lúc bấm Bắt đầu. Việc so khớp là đúng tên (không so khớp mờ):
//!
//! - [`MatchMode::Exact`]: cả tên lẫn đuôi phải giống mục trong danh sách (`DSC0001.ARW`), không phân biệt hoa thường.
//! - [`MatchMode::NameOnly`]: chỉ cần trùng tên, bỏ qua đuôi (`DSC0001` hay `DSC0001.JPG` trong danh sách đều khớp
//!   `DSC0001.ARW`). File đi kèm của Capture One (`DSC0001.ARW.cos`) cũng được tính là tên `DSC0001`.
//!
//! Các hàm ở đây không hỏi người dùng gì và không gọi server (tab này miễn phí): chọn thư mục đích và hiện kết quả nằm ở
//! giao diện, xen giữa [`FilterList::load`] -> [`plan`] -> [`run`].
//!
//! # Danh sách lọc
//!
//! Danh sách là file văn bản (UTF-8 có hoặc không có BOM, hoặc UTF-16 có BOM) hoặc một thư mục (mọi file trong đó, kể cả
//! thư mục con, lấy tên đầy đủ). Trong file văn bản, các mục cách nhau bởi xuống dòng, dấu phẩy, dấu chấm phẩy hoặc dấu
//! tab; dấu nháy quanh tên và phần đường dẫn đứng trước tên bị bỏ (dán trực tiếp được kết quả "Copy as path" của
//! Explorer). Mục có khoảng trắng bên trong được thử nguyên văn trước (`IMG 0001.ARW`); không có file nào khớp thì mới
//! tách theo khoảng trắng (danh sách một hàng `DSC0001 DSC0002`).
//!
//! # Trùng tên ở đích
//!
//! Đích là một thư mục phẳng: file của các thư mục con khác nhau có thể trùng tên. [`OnConflict`] quyết định cách xử lý
//! khi đích đã có file cùng tên. File trùng tên với một file vừa được đặt vào đích CHÍNH TRONG LẦN CHẠY NÀY thì không bao
//! giờ bị ghi đè (chọn Ghi đè cũng đổi tên), để một file nguồn không xoá mất file nguồn khác.

use std::{
    collections::{BTreeSet, HashMap, HashSet},
    fmt, fs, io,
    path::{Path, PathBuf},
};

use super::{
    RAW_EXTS,
    filter::matches_ext,
    has_ext,
    pathutil::{self, abspath, basename, compare_logical, copy2, splitext, walk},
};

/// Các ô tick đuôi file, đúng thứ tự hiển thị (ngay sau ô "Tất cả"), dùng chung cho hai tab Lọc file và Tạo list: RAW của
/// Sony (`.arw`), Canon (`.cr3`), Adobe (`.dng`) và Nikon (`.nef`), cộng `.jpeg`, `.mp4` và `.png`. Đuôi cũ hay ít dùng
/// (`.cr2`, `.raf`, `.jpg`, `.mov`, `.txt`...) gõ vào ô "Đuôi khác". Ô `.jpeg` chỉ khớp đúng đuôi `.jpeg`: file `.jpg` phải
/// gõ vào ô "Đuôi khác" (so khớp theo đuôi thật của tên file, không gộp hai đuôi này).
pub const QUICK_EXTS: [&str; 7] = [".arw", ".cr3", ".dng", ".jpeg", ".mp4", ".nef", ".png"];

/// File danh sách lớn hơn mức này không được coi là danh sách (một danh sách tên file chỉ vài trăm KB; lớn hơn nhiều khả
/// năng là ảnh hay RAW kéo nhầm vào ô danh sách).
pub const MAX_LIST_BYTES: u64 = 8 * 1024 * 1024;

/// Số lần thử đặt tên mới (`name_1`, `name_2`...) trước khi bỏ cuộc.
const MAX_RENAME_TRIES: u32 = 9999;

/// Đuôi của file tạm khi chép (xem [`temp_path`]).
const TEMP_SUFFIX: &str = ".peatmp";

/// File rác của macOS ("._DSC0001.ARW" do AppleDouble sinh ra khi chép sang ổ exFAT/FAT) mang đúng đuôi RAW nhưng không
/// phải ảnh: luôn bị bỏ qua khi quét.
fn is_appledouble(name: &str) -> bool {
    name.starts_with("._")
}

/// Tên file rác: không đáng nằm trong danh sách lấy từ một thư mục, và không được quét khi chọn "Tất cả" (file hệ điều hành
/// tự sinh, và file tạm `.peatmp` còn sót lại của một lần chép bị ngắt giữa chừng).
fn is_junk_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    is_appledouble(name)
        || matches!(lower.as_str(), ".ds_store" | "thumbs.db" | "desktop.ini")
        || lower.ends_with(TEMP_SUFFIX)
}

// ---------------------------------------------------------------------------------------------------------------
// Các lựa chọn
// ---------------------------------------------------------------------------------------------------------------

/// Kiểu khớp khi lọc theo danh sách.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MatchMode {
    /// Khớp 100% cả tên lẫn đuôi file. Mặc định.
    #[default]
    Exact,
    /// Chỉ cần trùng tên file, bỏ qua đuôi.
    NameOnly,
}

impl MatchMode {
    /// Theo thứ tự hiển thị trên giao diện.
    pub const ALL: [MatchMode; 2] = [MatchMode::Exact, MatchMode::NameOnly];

    pub fn label_key(self) -> &'static str {
        match self {
            MatchMode::Exact => "opt_tr_match_exact",
            MatchMode::NameOnly => "opt_tr_match_name",
        }
    }
}

/// Sao chép (giữ file gốc) hay di chuyển (xoá file gốc sau khi sang đích).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Action {
    /// Sao chép. Mặc định: không động tới file gốc.
    #[default]
    Copy,
    Move,
}

impl Action {
    pub const ALL: [Action; 2] = [Action::Copy, Action::Move];

    pub fn label_key(self) -> &'static str {
        match self {
            Action::Copy => "opt_tr_copy",
            Action::Move => "opt_tr_move",
        }
    }
}

/// Cách xử lý khi thư mục đích đã có file cùng tên.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OnConflict {
    /// Ghi đè file ở đích.
    Overwrite,
    /// Bỏ qua file nguồn, giữ nguyên file ở đích. Mặc định: không làm mất dữ liệu nào, chạy lại nhiều lần vẫn an toàn.
    #[default]
    Skip,
    /// Giữ cả hai: file nguồn được lưu với tên mới `tên_1.đuôi`, `tên_2.đuôi`...
    KeepBoth,
}

impl OnConflict {
    /// Theo thứ tự hiển thị trên giao diện (như màn của RAW Preset Toolkit).
    pub const ALL: [OnConflict; 3] = [OnConflict::Overwrite, OnConflict::Skip, OnConflict::KeepBoth];

    pub fn label_key(self) -> &'static str {
        match self {
            OnConflict::Overwrite => "opt_tr_overwrite",
            OnConflict::Skip => "opt_tr_skip",
            OnConflict::KeepBoth => "opt_tr_keep_both",
        }
    }
}

/// Đuôi file cần quét: bộ chọn đuôi dùng chung của hai tab Lọc file (quét thư mục nguồn) và Tạo list (liệt kê thư mục dự án).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExtFilter {
    /// "Tất cả": không phân biệt đuôi, mọi file đều được quét (trừ file rác của hệ điều hành); chỉ danh sách lọc, nếu có,
    /// quyết định file nào được chọn.
    Any,
    /// Chỉ các file có một trong những đuôi này (viết hoa kèm dấu chấm, như `filter::collect_exts` trả về). Danh sách rỗng
    /// không khớp file nào.
    Only(Vec<String>),
}

impl ExtFilter {
    /// `Only` mà không có đuôi nào: không quét được gì (giao diện nhắc người dùng chọn đuôi trước khi hỏi nơi lưu).
    pub fn is_empty(&self) -> bool {
        matches!(self, ExtFilter::Only(exts) if exts.is_empty())
    }

    /// File có tên này được quét (hay liệt kê) không. File rác của macOS (`._DSC0001.ARW` do AppleDouble sinh ra) mang đúng
    /// đuôi RAW nhưng không phải ảnh nên không bao giờ được nhận; với [`ExtFilter::Any`] thì các file rác khác (`.DS_Store`,
    /// `Thumbs.db`, `desktop.ini`, `.peatmp`) cũng bị bỏ.
    pub fn accepts(&self, name: &str) -> bool {
        if is_appledouble(name) {
            return false;
        }
        match self {
            ExtFilter::Any => !is_junk_name(name),
            ExtFilter::Only(exts) => matches_ext(name, exts),
        }
    }

    /// Đuôi file như ghi vào log sử dụng của tab Tạo list: danh sách đuôi (viết hoa kèm dấu chấm) hoặc `["*"]` khi chọn "Tất
    /// cả".
    pub fn labels(&self) -> Vec<String> {
        match self {
            ExtFilter::Any => vec!["*".to_string()],
            ExtFilter::Only(exts) => exts.clone(),
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Danh sách lọc
// ---------------------------------------------------------------------------------------------------------------

/// Lỗi nạp danh sách lọc.
#[derive(Debug)]
pub enum ListError {
    /// Không đọc được file hoặc thư mục.
    Io(io::Error),
    /// Không phải file văn bản (quá lớn, hoặc có byte NUL như ảnh/RAW).
    NotText,
}

impl fmt::Display for ListError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ListError::Io(e) => write!(f, "{e}"),
            ListError::NotText => f.write_str("not a text file"),
        }
    }
}

impl std::error::Error for ListError {}

/// Một mục của danh sách: tên file như người dùng ghi (đã bỏ nháy và đường dẫn).
#[derive(Clone, Debug, PartialEq, Eq)]
struct Entry {
    name: String,
    /// Được phép tách theo khoảng trắng khi nguyên văn không khớp file nào (chỉ với mục từ file văn bản).
    splittable: bool,
}

/// Danh sách lọc: các tên file (có hoặc không có đuôi) cần giữ lại.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FilterList {
    entries: Vec<Entry>,
}

impl FilterList {
    /// Từ nội dung file văn bản. Bỏ mục trống và mục trùng (không phân biệt hoa thường), giữ thứ tự xuất hiện.
    pub fn from_text(text: &str) -> FilterList {
        let mut seen = HashSet::new();
        let mut entries = Vec::new();
        for part in text.split(['\n', '\r', ',', ';', '\t']) {
            if let Some(name) = clean_entry(part)
                && seen.insert(name.to_lowercase())
            {
                let splittable = name.chars().any(char::is_whitespace);
                entries.push(Entry { name, splittable });
            }
        }
        FilterList { entries }
    }

    /// Từ một thư mục: tên đầy đủ của mọi file trong đó (kể cả thư mục con), trừ file rác của hệ điều hành. Tên được giữ
    /// nguyên văn (không tách theo khoảng trắng).
    pub fn from_folder(dir: &Path) -> FilterList {
        let mut seen = HashSet::new();
        let mut names = Vec::new();
        walk(dir, |_, _, files| {
            for file in files {
                if !is_junk_name(file) && seen.insert(file.to_lowercase()) {
                    names.push(file.clone());
                }
            }
            true
        });
        names.sort_by(|a, b| compare_logical(a, b).then_with(|| a.cmp(b)));
        FilterList { entries: names.into_iter().map(|name| Entry { name, splittable: false }).collect() }
    }

    /// Nạp từ đường dẫn người dùng chọn: thư mục thì liệt kê file, ngược lại đọc như file văn bản.
    pub fn load(path: &Path) -> Result<FilterList, ListError> {
        if path.is_dir() {
            return Ok(FilterList::from_folder(path));
        }
        let meta = fs::metadata(path).map_err(ListError::Io)?;
        if meta.len() > MAX_LIST_BYTES {
            return Err(ListError::NotText);
        }
        let bytes = fs::read(path).map_err(ListError::Io)?;
        Ok(FilterList::from_text(&decode_text(&bytes)?))
    }

    /// Số mục.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Tên các mục theo thứ tự trong danh sách.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().map(|e| e.name.as_str())
    }
}

/// Bỏ khoảng trắng, dấu nháy quanh tên và phần đường dẫn đứng trước tên. Rỗng thì `None`.
fn clean_entry(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_matches(|c| matches!(c, '"' | '\'' | '“' | '”' | '‘' | '’')).trim();
    let name = trimmed.rsplit(['/', '\\']).next().unwrap_or(trimmed).trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// Giải mã file văn bản: UTF-8 (BOM bỏ đi), UTF-16 LE/BE theo BOM; byte hỏng thành U+FFFD. Có byte NUL thì không phải văn
/// bản.
fn decode_text(bytes: &[u8]) -> Result<String, ListError> {
    fn utf16(bytes: &[u8], read: fn([u8; 2]) -> u16) -> String {
        let units: Vec<u16> = bytes.chunks_exact(2).map(|pair| read([pair[0], pair[1]])).collect();
        String::from_utf16_lossy(&units)
    }
    let text = if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        String::from_utf8_lossy(rest).into_owned()
    } else if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        utf16(rest, u16::from_le_bytes)
    } else if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        utf16(rest, u16::from_be_bytes)
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    };
    if text.contains('\0') { Err(ListError::NotText) } else { Ok(text) }
}

// ---------------------------------------------------------------------------------------------------------------
// Quét và so khớp
// ---------------------------------------------------------------------------------------------------------------

/// Đường dẫn để so sánh: đã giải symlink nếu được (không thì chỉ chuẩn hoá), viết thường trên Windows.
fn compare_key(path: &Path) -> PathBuf {
    let resolved = fs::canonicalize(path).unwrap_or_else(|_| abspath(path));
    if cfg!(windows) { PathBuf::from(resolved.to_string_lossy().to_lowercase()) } else { resolved }
}

/// Hai đường dẫn trỏ tới cùng một mục không (thư mục đích trùng thư mục nguồn...).
pub fn same_path(a: &Path, b: &Path) -> bool {
    compare_key(a) == compare_key(b)
}

/// `child` nằm trong `parent` (khác chính `parent`) không.
pub fn is_inside(child: &Path, parent: &Path) -> bool {
    let (child, parent) = (compare_key(child), compare_key(parent));
    child != parent && child.starts_with(parent)
}

fn file_name(path: &Path) -> String {
    basename(path)
}

/// Mọi file có đuôi khớp `exts` trong `source` (chỉ cấp trên cùng nếu không `recursive`), theo thứ tự tên như Explorer.
/// Thư mục `dest` nằm trong `source` bị bỏ qua để file vừa chép/dời không bị quét lại.
pub fn scan(source: &Path, dest: &Path, exts: &ExtFilter, recursive: bool) -> Vec<PathBuf> {
    let skip = is_inside(dest, source).then(|| compare_key(dest));
    let mut found = Vec::new();
    walk(source, |root, dirs, files| {
        found.extend(files.iter().filter(|f| exts.accepts(f)).map(|f| root.join(f)));
        if !recursive {
            dirs.clear();
        } else if let Some(skip) = &skip {
            dirs.retain(|d| compare_key(&root.join(d)) != *skip);
        }
        true
    });
    found.sort_by(|a, b| {
        compare_logical(&a.to_string_lossy(), &b.to_string_lossy()).then_with(|| a.as_os_str().cmp(b.as_os_str()))
    });
    found
}

/// Phần sau dấu chấm cuối có giống một đuôi file thật không: 1-5 ký tự chữ-số ASCII và có ít nhất một chữ cái (`jpg`,
/// `cr3`, `mp4`; không phải `0001` của tên `IMG.0001`).
fn looks_like_ext(ext_with_dot: &str) -> bool {
    let ext = ext_with_dot.strip_prefix('.').unwrap_or("");
    (1..=5).contains(&ext.len())
        && ext.bytes().all(|b| b.is_ascii_alphanumeric())
        && ext.bytes().any(|b| b.is_ascii_alphabetic())
}

/// Tên có đuôi file thật không (`DSC0001.JPG` có; `DSC0001` và `IMG.0001` không).
pub fn has_file_extension(name: &str) -> bool {
    looks_like_ext(splitext(name).1)
}

/// Tên không đuôi của một tên file (đã viết thường). Nếu phần còn lại vẫn kết thúc bằng đuôi RAW (`dsc0001.arw.cos`, file
/// đi kèm của Capture One) thì có thêm tên bỏ luôn đuôi RAW đó (`dsc0001`). Phần sau dấu chấm cuối không giống đuôi file
/// (`img.0001`) thì giữ nguyên tên.
fn stem_keys(lower: &str) -> Vec<String> {
    let (stem, ext) = splitext(lower);
    if !looks_like_ext(ext) {
        return vec![lower.to_string()];
    }
    let mut keys = vec![stem.to_string()];
    let (inner, inner_ext) = splitext(stem);
    if has_ext(RAW_EXTS, inner_ext) {
        keys.push(inner.to_string());
    }
    keys
}

/// Các khoá của một tên file trong chỉ mục: nguyên tên thường (khớp đủ) hoặc tên không đuôi (chỉ trùng tên).
fn file_keys(name: &str, mode: MatchMode) -> Vec<String> {
    let lower = name.to_lowercase();
    match mode {
        MatchMode::Exact => vec![lower],
        MatchMode::NameOnly => stem_keys(&lower),
    }
}

/// Các khoá tra cứu của một mục danh sách. Ở chế độ chỉ trùng tên, mục có đuôi (`DSC0001.JPG`) tra cả tên không đuôi lẫn
/// nguyên văn (nguyên văn để khớp `DSC0001.JPG.cos`).
fn entry_keys(name: &str, mode: MatchMode) -> Vec<String> {
    let lower = name.to_lowercase();
    match mode {
        MatchMode::Exact => vec![lower],
        MatchMode::NameOnly => {
            let mut keys = vec![lower.clone()];
            for key in stem_keys(&lower) {
                if !keys.contains(&key) {
                    keys.push(key);
                }
            }
            keys
        }
    }
}

/// Kết quả lọc một danh sách các file đã quét.
struct Selection {
    /// Chỉ số các file được chọn, tăng dần (theo thứ tự quét).
    chosen: BTreeSet<usize>,
    /// Các mục của danh sách không có file khớp, theo thứ tự xuất hiện, không trùng.
    missing: Vec<String>,
}

fn select(files: &[PathBuf], list: &FilterList, mode: MatchMode) -> Selection {
    let mut index: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, path) in files.iter().enumerate() {
        for key in file_keys(&file_name(path), mode) {
            index.entry(key).or_default().push(i);
        }
    }
    let lookup = |name: &str| -> Vec<usize> {
        entry_keys(name, mode).iter().filter_map(|key| index.get(key)).flatten().copied().collect()
    };

    let mut chosen = BTreeSet::new();
    let mut missing = Vec::new();
    let mut reported = HashSet::new();
    let mut report = |name: &str| {
        if reported.insert(name.to_lowercase()) {
            missing.push(name.to_string());
        }
    };
    for entry in &list.entries {
        let hits = lookup(&entry.name);
        if !hits.is_empty() {
            chosen.extend(hits);
            continue;
        }
        if entry.splittable {
            // Không có file nào tên đúng nguyên văn: coi là danh sách một hàng cách nhau bởi khoảng trắng.
            let parts: Vec<(&str, Vec<usize>)> =
                entry.name.split_whitespace().map(|part| (part, lookup(part))).collect();
            if parts.iter().any(|(_, hits)| !hits.is_empty()) {
                for (part, hits) in parts {
                    if hits.is_empty() {
                        report(part);
                    } else {
                        chosen.extend(hits);
                    }
                }
                continue;
            }
        }
        report(&entry.name);
    }
    Selection { chosen, missing }
}

/// Việc sẽ làm: các file được chọn và những gì cần báo cho người dùng.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    /// File sẽ sao chép/di chuyển, theo thứ tự quét.
    pub files: Vec<PathBuf>,
    /// Số file có đuôi khớp trong thư mục nguồn (trước khi lọc theo danh sách).
    pub scanned: usize,
    /// Các mục của danh sách không có file nào khớp.
    pub missing: Vec<String>,
}

/// Quét `source` rồi (nếu có danh sách) giữ lại các file khớp danh sách theo `mode`. `dest` chỉ dùng để không quét lại
/// chính thư mục đích khi nó nằm trong `source`.
pub fn plan(
    source: &Path,
    dest: &Path,
    exts: &ExtFilter,
    recursive: bool,
    filter: Option<(&FilterList, MatchMode)>,
) -> Plan {
    let found = scan(source, dest, exts, recursive);
    let scanned = found.len();
    match filter {
        None => Plan { files: found, scanned, missing: Vec::new() },
        Some((list, mode)) => {
            let Selection { chosen, missing } = select(&found, list, mode);
            let files = chosen.into_iter().map(|i| found[i].clone()).collect();
            Plan { files, scanned, missing }
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Sao chép / di chuyển
// ---------------------------------------------------------------------------------------------------------------

/// Kết quả của một file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Đã sang đích với tên gốc.
    Done,
    /// Đã sang đích và ghi đè file cùng tên có sẵn.
    Overwritten,
    /// Đích đã có file cùng tên: file được lưu với tên mới này.
    Renamed(String),
    /// Bỏ qua: đích đã có file cùng tên (hoặc chính file này).
    Skipped,
    /// Không làm được; chuỗi là thông báo lỗi của hệ thống.
    Failed(String),
    /// Chỉ khi di chuyển: đã chép sang đích nhưng không xoá được file gốc (đang bị chương trình khác giữ...), nên file
    /// vẫn còn ở cả hai nơi.
    SourceKept(String),
}

/// Một dòng đáng chú ý của kết quả (mọi file không phải [`Outcome::Done`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub name: String,
    pub outcome: Outcome,
}

/// Tổng kết một lần chạy.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    /// Số file đã xử lý.
    pub total: usize,
    /// Số file đã sang đích (gồm cả ghi đè và đổi tên).
    pub done: usize,
    pub overwritten: usize,
    pub renamed: usize,
    pub skipped: usize,
    /// Số file lỗi (gồm cả [`Outcome::SourceKept`]).
    pub failed: usize,
    /// Mọi file không phải [`Outcome::Done`], theo thứ tự xử lý.
    pub notable: Vec<Item>,
}

impl Summary {
    fn record(&mut self, name: &str, outcome: Outcome) {
        match &outcome {
            Outcome::Done => self.done += 1,
            Outcome::Overwritten => {
                self.done += 1;
                self.overwritten += 1;
            }
            Outcome::Renamed(_) => {
                self.done += 1;
                self.renamed += 1;
            }
            Outcome::Skipped => self.skipped += 1,
            Outcome::Failed(_) | Outcome::SourceKept(_) => self.failed += 1,
        }
        if outcome != Outcome::Done {
            self.notable.push(Item { name: name.to_string(), outcome });
        }
    }
}

/// Tên tạm khi chép: file đích chỉ xuất hiện (đổi tên) khi đã chép trọn vẹn, nên không bao giờ có file dở dang mang tên
/// thật, và ghi đè thất bại giữa chừng không làm hỏng file cũ.
fn temp_path(dst: &Path) -> PathBuf {
    dst.with_file_name(format!(".{}{TEMP_SUFFIX}", basename(dst)))
}

fn copy_via_temp(src: &Path, dst: &Path) -> io::Result<()> {
    let tmp = temp_path(dst);
    let result = copy2(src, &tmp).and_then(|()| fs::rename(&tmp, dst));
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

/// Lỗi khi đặt một file vào đích.
enum PlaceError {
    Failed(io::Error),
    /// Di chuyển: đã chép nhưng không xoá được file gốc.
    SourceKept(io::Error),
}

fn place(src: &Path, dst: &Path, action: Action) -> Result<(), PlaceError> {
    match action {
        Action::Copy => copy_via_temp(src, dst).map_err(PlaceError::Failed),
        Action::Move => {
            if fs::rename(src, dst).is_ok() {
                return Ok(());
            }
            // Khác ổ đĩa (hoặc đổi tên bị từ chối): chép trọn vẹn rồi mới xoá bản gốc.
            copy_via_temp(src, dst).map_err(PlaceError::Failed)?;
            fs::remove_file(src).map_err(PlaceError::SourceKept)
        }
    }
}

/// Tên còn trống dạng `tên_N.đuôi` (N từ 1), không trùng file có sẵn ở `dest` lẫn tên đã dùng trong lần chạy này.
fn free_name(dest: &Path, name: &str, claimed: &HashSet<String>) -> Option<String> {
    let (stem, ext) = splitext(name);
    (1..=MAX_RENAME_TRIES)
        .map(|n| format!("{stem}_{n}{ext}"))
        .find(|candidate| !claimed.contains(&candidate.to_lowercase()) && !pathutil::exists(&dest.join(candidate)))
}

/// Cách đặt tên file ở đích.
enum Target {
    /// Tên gốc, đích chưa có.
    Plain,
    /// Tên gốc, ghi đè file có sẵn.
    Overwrite,
    /// Tên mới.
    Renamed(String),
}

fn transfer_one(
    src: &Path,
    dest: &Path,
    name: &str,
    action: Action,
    on_conflict: OnConflict,
    claimed: &mut HashSet<String>,
) -> Outcome {
    let target = dest.join(name);
    let on_disk = pathutil::exists(&target);
    if on_disk && same_path(src, &target) {
        return Outcome::Skipped;
    }
    let placed_in_run = claimed.contains(&name.to_lowercase());
    let how = if !on_disk && !placed_in_run {
        Target::Plain
    } else {
        match on_conflict {
            OnConflict::Skip => return Outcome::Skipped,
            // Ghi đè chỉ áp dụng cho file có sẵn từ trước, không cho file vừa đặt vào trong lần chạy này.
            OnConflict::Overwrite if !placed_in_run => Target::Overwrite,
            OnConflict::Overwrite | OnConflict::KeepBoth => match free_name(dest, name, claimed) {
                Some(new_name) => Target::Renamed(new_name),
                None => return Outcome::Failed("no free file name".to_string()),
            },
        }
    };
    let final_name = match &how {
        Target::Renamed(new_name) => new_name.as_str(),
        Target::Plain | Target::Overwrite => name,
    };
    match place(src, &dest.join(final_name), action) {
        Ok(()) => {
            claimed.insert(final_name.to_lowercase());
            match how {
                Target::Plain => Outcome::Done,
                Target::Overwrite => Outcome::Overwritten,
                Target::Renamed(new_name) => Outcome::Renamed(new_name),
            }
        }
        Err(PlaceError::Failed(e)) => Outcome::Failed(e.to_string()),
        Err(PlaceError::SourceKept(e)) => {
            // Bản chép đã nằm ở đích: giữ tên đó để file sau không đè lên.
            claimed.insert(final_name.to_lowercase());
            Outcome::SourceKept(e.to_string())
        }
    }
}

/// Sao chép/di chuyển `files` vào `dest` (tạo nếu chưa có), từng file một. `progress(đã xong, tổng, tên file)` được gọi
/// sau mỗi file. Lỗi của một file chỉ bỏ qua file đó (có trong [`Summary::notable`]); `Err` chỉ khi không tạo được `dest`.
pub fn run(
    files: &[PathBuf],
    dest: &Path,
    action: Action,
    on_conflict: OnConflict,
    mut progress: impl FnMut(usize, usize, &str),
) -> io::Result<Summary> {
    let total = files.len();
    run_each(files, dest, action, on_conflict, |i, name, _| {
        progress(i + 1, total, name);
        true
    })
}

/// Như `run`, nhưng báo kết quả từng file (`each(chỉ_số, tên, kết_quả)`); `each` trả `false` thì dừng, không làm tiếp
/// các file còn lại.
pub fn run_each(
    files: &[PathBuf],
    dest: &Path,
    action: Action,
    on_conflict: OnConflict,
    mut each: impl FnMut(usize, &str, &Outcome) -> bool,
) -> io::Result<Summary> {
    fs::create_dir_all(dest)?;
    let mut summary = Summary { total: files.len(), ..Summary::default() };
    let mut claimed = HashSet::new();
    for (i, src) in files.iter().enumerate() {
        let name = file_name(src);
        let outcome = transfer_one(src, dest, &name, action, on_conflict, &mut claimed);
        let more = each(i, &name, &outcome);
        summary.record(&name, outcome);
        if !more {
            break;
        }
    }
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Lang, tr};

    fn write(dir: &Path, name: &str, content: &str) -> PathBuf {
        fs::create_dir_all(dir).unwrap();
        let path = dir.join(name);
        fs::write(&path, content).unwrap();
        path
    }

    fn exts(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    fn only(list: &[&str]) -> ExtFilter {
        ExtFilter::Only(exts(list))
    }

    fn names(paths: &[PathBuf]) -> Vec<String> {
        paths.iter().map(|p| file_name(p)).collect()
    }

    fn listing(dir: &Path) -> Vec<String> {
        let mut out = Vec::new();
        walk(dir, |root, _, files| {
            for f in files {
                out.push(root.strip_prefix(dir).unwrap().join(f).to_string_lossy().replace('\\', "/"));
            }
            true
        });
        out.sort();
        out
    }

    fn entry_names(list: &FilterList) -> Vec<&str> {
        list.names().collect()
    }

    fn plan_names(source: &Path, ext_list: &[&str], list: &str, mode: MatchMode) -> (Vec<String>, Vec<String>) {
        let list = FilterList::from_text(list);
        let plan = plan(source, &source.join("__dest__"), &only(ext_list), true, Some((&list, mode)));
        (names(&plan.files), plan.missing)
    }

    // ---- Giao diện: nhãn và đuôi file ----

    #[test]
    fn option_labels_exist_in_every_language() {
        for lang in Lang::ALL {
            for key in MatchMode::ALL
                .iter()
                .map(|m| m.label_key())
                .chain(Action::ALL.iter().map(|a| a.label_key()))
                .chain(OnConflict::ALL.iter().map(|c| c.label_key()))
            {
                assert_ne!(tr(lang, key), key, "thiếu chữ cho {key}");
            }
        }
    }

    #[test]
    fn defaults_are_the_safest_choices() {
        assert_eq!(MatchMode::default(), MatchMode::Exact);
        assert_eq!(Action::default(), Action::Copy);
        assert_eq!(OnConflict::default(), OnConflict::Skip);
    }

    #[test]
    fn quick_extensions_are_the_seven_common_formats_in_display_order() {
        assert_eq!(QUICK_EXTS, [".arw", ".cr3", ".dng", ".jpeg", ".mp4", ".nef", ".png"]);
        // Đuôi cũ hay ít dùng không có ô tick riêng nữa: gõ vào ô "Đuôi khác".
        for typed in [".cr2", ".raf", ".jpg", ".mov", ".txt"] {
            assert!(!QUICK_EXTS.contains(&typed), "{typed}");
        }
        // Ô `.jpeg` chỉ khớp đúng đuôi `.jpeg`, không khớp `.jpg`.
        let jpeg = only(&[".JPEG"]);
        assert!(jpeg.accepts("a.jpeg") && jpeg.accepts("A.JPEG") && !jpeg.accepts("a.jpg") && !jpeg.accepts("a.JPG"));
    }

    #[test]
    fn the_usage_log_lists_the_extensions_or_a_star_for_all() {
        assert_eq!(only(&[".ARW", ".JPG"]).labels(), [".ARW", ".JPG"]);
        assert_eq!(ExtFilter::Any.labels(), ["*"]);
        assert!(ExtFilter::Only(Vec::new()).labels().is_empty());
    }

    #[test]
    fn the_filter_accepts_names_by_extension_and_never_the_junk() {
        let any = ExtFilter::Any;
        for name in ["a.ARW", "b.jpg", "c", ".hidden", "notes.txt", "x.y.z"] {
            assert!(any.accepts(name), "{name}");
        }
        for junk in ["._a.ARW", ".DS_Store", "Thumbs.db", "desktop.ini", "a.ARW.peatmp"] {
            assert!(!any.accepts(junk), "{junk}");
        }
        let arw = only(&[".ARW"]);
        assert!(arw.accepts("a.arw") && !arw.accepts("a.cr3") && !arw.accepts("._a.ARW"));
        assert!(!ExtFilter::Only(Vec::new()).accepts("a.ARW"));
    }

    // ---- Danh sách: đọc file văn bản ----

    #[test]
    fn text_list_splits_on_lines_commas_semicolons_and_tabs() {
        let list = FilterList::from_text("a.ARW\r\nb.ARW, c.ARW;d.ARW\te.ARW\n\n  \n");
        assert_eq!(entry_names(&list), ["a.ARW", "b.ARW", "c.ARW", "d.ARW", "e.ARW"]);
        assert_eq!(list.len(), 5);
        assert!(!list.is_empty());
        assert!(FilterList::from_text(" \n,;\t\r").is_empty());
    }

    #[test]
    fn text_list_drops_quotes_paths_and_duplicates() {
        let list = FilterList::from_text(
            "\"D:\\Shoot 1\\DSC0001.ARW\"\n'/mnt/x/DSC0002.ARW'\n“DSC0003.ARW”\nDSC0001.arw\n\"\"\n",
        );
        assert_eq!(entry_names(&list), ["DSC0001.ARW", "DSC0002.ARW", "DSC0003.ARW"]);
    }

    #[test]
    fn list_files_are_decoded_from_utf8_bom_and_utf16() {
        let dir = tempfile::tempdir().unwrap();
        let read = |name: &str, bytes: &[u8]| {
            let path = dir.path().join(name);
            fs::write(&path, bytes).unwrap();
            FilterList::load(&path).map(|l| l.names().map(str::to_string).collect::<Vec<_>>())
        };
        let want = ["ảnh 1.ARW", "b.ARW"];
        assert_eq!(read("plain.txt", "ảnh 1.ARW\nb.ARW".as_bytes()).unwrap(), want);
        let mut bom = vec![0xEF, 0xBB, 0xBF];
        bom.extend("ảnh 1.ARW\r\nb.ARW\r\n".as_bytes());
        assert_eq!(read("bom.txt", &bom).unwrap(), want, "BOM không dính vào tên đầu tiên");
        let units: Vec<u16> = "ảnh 1.ARW\r\nb.ARW".encode_utf16().collect();
        let mut le = vec![0xFF, 0xFE];
        le.extend(units.iter().flat_map(|u| u.to_le_bytes()));
        assert_eq!(read("le.txt", &le).unwrap(), want);
        let mut be = vec![0xFE, 0xFF];
        be.extend(units.iter().flat_map(|u| u.to_be_bytes()));
        assert_eq!(read("be.txt", &be).unwrap(), want);
        assert!(read("empty.txt", b"").unwrap().is_empty());
    }

    #[test]
    fn invalid_utf8_becomes_replacement_characters_not_missing_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ansi.txt");
        fs::write(&path, b"a\xffb.ARW\nok.ARW").unwrap();
        let list = FilterList::load(&path).unwrap();
        assert_eq!(entry_names(&list), ["a\u{fffd}b.ARW", "ok.ARW"]);
    }

    #[test]
    fn binary_missing_and_oversized_lists_are_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let binary = dir.path().join("photo.jpg");
        fs::write(&binary, b"\xff\xd8\xff\xe0\x00\x10JFIF\x00").unwrap();
        assert!(matches!(FilterList::load(&binary), Err(ListError::NotText)));
        // UTF-16 không có BOM cũng không đọc được: có byte NUL.
        let nobom = dir.path().join("nobom.txt");
        fs::write(&nobom, b"a\x00b\x00").unwrap();
        assert!(matches!(FilterList::load(&nobom), Err(ListError::NotText)));
        assert!(matches!(FilterList::load(&dir.path().join("khong_co.txt")), Err(ListError::Io(_))));
        let big = dir.path().join("big.txt");
        fs::File::create(&big).unwrap().set_len(MAX_LIST_BYTES + 1).unwrap();
        assert!(matches!(FilterList::load(&big), Err(ListError::NotText)));
        assert!(!ListError::NotText.to_string().is_empty());
    }

    // ---- Danh sách: lấy từ thư mục ----

    #[test]
    fn folder_list_takes_every_file_name_recursively_without_junk() {
        let dir = tempfile::tempdir().unwrap();
        let sel = dir.path().join("Selects");
        write(&sel, "IMG 0002.JPG", "");
        write(&sel, "IMG_0010.JPG", "");
        write(&sel.join("sub"), "IMG_0001.jpg", "");
        write(&sel, "Thumbs.db", "");
        write(&sel, "desktop.ini", "");
        write(&sel, "._IMG_0003.JPG", "");
        write(&sel, ".DS_Store", "");
        // Đường dẫn là thư mục thì `load` liệt kê file; tên có khoảng trắng giữ nguyên văn.
        let list = FilterList::load(&sel).unwrap();
        assert_eq!(entry_names(&list), ["IMG 0002.JPG", "IMG_0001.jpg", "IMG_0010.JPG"]);
        assert!(list.entries.iter().all(|e| !e.splittable));
    }

    #[test]
    fn empty_folder_gives_an_empty_list() {
        let dir = tempfile::tempdir().unwrap();
        assert!(FilterList::load(dir.path()).unwrap().is_empty());
    }

    // ---- Quét ----

    #[test]
    fn scan_picks_the_chosen_extensions_case_insensitively_and_sorts_like_explorer() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src");
        for name in ["IMG_10.ARW", "img_2.arw", "IMG_1.ARW", "IMG_1.JPG", "notes.txt", "x.Cr3"] {
            write(&src, name, "");
        }
        write(&src.join("card2"), "IMG_5.NEF", "");
        let found = scan(&src, &dir.path().join("dest"), &only(&[".ARW", ".CR3", ".NEF"]), true);
        let rel: Vec<String> =
            found.iter().map(|p| p.strip_prefix(&src).unwrap().to_string_lossy().replace('\\', "/")).collect();
        // Sắp theo đường dẫn đầy đủ, số trong tên so như số (IMG_2 trước IMG_10), không phân biệt hoa thường.
        assert_eq!(rel, ["card2/IMG_5.NEF", "IMG_1.ARW", "img_2.arw", "IMG_10.ARW", "x.Cr3"]);
    }

    #[test]
    fn scan_without_recursion_stays_in_the_top_folder() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src");
        write(&src, "a.ARW", "");
        write(&src.join("sub"), "b.ARW", "");
        let found = scan(&src, &dir.path().join("dest"), &only(&[".ARW"]), false);
        assert_eq!(names(&found), ["a.ARW"]);
        assert_eq!(names(&scan(&src, &dir.path().join("dest"), &only(&[".ARW"]), true)), ["a.ARW", "b.ARW"]);
    }

    #[test]
    fn scan_skips_macos_appledouble_files_and_accepts_custom_extensions() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src");
        for name in ["DSC1.ARW", "._DSC1.ARW", "doc.PDF", "note.pdf", "DSC1.ARW.cos"] {
            write(&src, name, "");
        }
        let mut wanted = exts(&[".ARW"]);
        wanted.extend(crate::tools::text::parse_custom_exts("pdf, cos"));
        assert_eq!(
            names(&scan(&src, &dir.path().join("dest"), &ExtFilter::Only(wanted), true)),
            ["doc.PDF", "DSC1.ARW", "DSC1.ARW.cos", "note.pdf"]
        );
    }

    #[test]
    fn scan_leaves_out_a_destination_that_lives_inside_the_source() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src");
        write(&src, "a.ARW", "");
        write(&src.join("Picked"), "a.ARW", "");
        write(&src.join("Other"), "b.ARW", "");
        let found = scan(&src, &src.join("Picked"), &only(&[".ARW"]), true);
        let rel: Vec<String> =
            found.iter().map(|p| p.strip_prefix(&src).unwrap().to_string_lossy().replace('\\', "/")).collect();
        assert_eq!(rel, ["a.ARW", "Other/b.ARW"]);
        // Đích ở ngoài nguồn thì không bỏ thư mục nào, kể cả thư mục trùng tên.
        let found = scan(&src, &dir.path().join("Picked"), &only(&[".ARW"]), true);
        assert_eq!(found.len(), 3);
    }

    #[test]
    fn any_extension_scans_every_file_except_system_junk() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src");
        for name in [
            "a.ARW",
            "a.JPG",
            "a.xmp",
            "a.ARW.cos",
            "noext",
            "._a.ARW",
            ".DS_Store",
            "Thumbs.db",
            "desktop.ini",
            ".b.ARW.peatmp",
        ] {
            write(&src, name, "");
        }
        write(&src.join("sub"), "c.mp4", "");
        let mut got = names(&scan(&src, &dir.path().join("dest"), &ExtFilter::Any, true));
        got.sort();
        assert_eq!(got, ["a.ARW", "a.ARW.cos", "a.JPG", "a.xmp", "c.mp4", "noext"]);
        // Không đệ quy: chỉ cấp trên cùng.
        let top = scan(&src, &dir.path().join("dest"), &ExtFilter::Any, false);
        assert_eq!(top.len(), 5);
        // Chọn đuôi cụ thể thì file rác hệ điều hành vẫn do đuôi quyết định, riêng "._" của macOS luôn bị bỏ.
        let ini = names(&scan(&src, &dir.path().join("dest"), &only(&[".INI", ".ARW"]), false));
        assert!(ini.contains(&"desktop.ini".to_string()) && !ini.contains(&"._a.ARW".to_string()), "{ini:?}");
    }

    #[test]
    fn any_extension_with_a_name_list_takes_every_file_of_those_names() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src");
        for name in ["DSC1.ARW", "DSC1.JPG", "DSC1.xmp", "DSC1.ARW.cos", "DSC2.ARW", "DSC2.JPG", "DSC3.CR3"] {
            write(&src, name, "");
        }
        let out = dir.path().join("out");
        let sorted = |plan: &Plan| {
            let mut names = names(&plan.files);
            names.sort();
            names
        };

        let list = FilterList::from_text("DSC1, DSC3");
        let by_name = plan(&src, &out, &ExtFilter::Any, true, Some((&list, MatchMode::NameOnly)));
        assert_eq!(sorted(&by_name), ["DSC1.ARW", "DSC1.ARW.cos", "DSC1.JPG", "DSC1.xmp", "DSC3.CR3"]);
        assert_eq!((by_name.scanned, by_name.missing.len()), (7, 0));

        let list = FilterList::from_text("DSC1.JPG, DSC9.ARW");
        let exact = plan(&src, &out, &ExtFilter::Any, true, Some((&list, MatchMode::Exact)));
        assert_eq!(sorted(&exact), ["DSC1.JPG"]);
        assert_eq!(exact.missing, ["DSC9.ARW"]);

        // Không có danh sách: lấy mọi file.
        assert_eq!(plan(&src, &out, &ExtFilter::Any, true, None).files.len(), 7);
        // Cùng danh sách nhưng chỉ đuôi .ARW: các file đi kèm khác đuôi bị loại bởi đuôi, không phải bởi danh sách.
        let list = FilterList::from_text("DSC1");
        let arw = plan(&src, &out, &only(&[".ARW"]), true, Some((&list, MatchMode::NameOnly)));
        assert_eq!(sorted(&arw), ["DSC1.ARW"]);
    }

    #[test]
    fn an_empty_extension_choice_scans_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src");
        write(&src, "a.ARW", "");
        assert!(ExtFilter::Only(Vec::new()).is_empty());
        assert!(!ExtFilter::Any.is_empty());
        assert!(!only(&[".ARW"]).is_empty());
        assert!(scan(&src, &dir.path().join("dest"), &ExtFilter::Only(Vec::new()), true).is_empty());
    }

    #[test]
    fn leftover_temp_files_count_as_junk_names() {
        assert!(is_junk_name(".DSC0001.ARW.peatmp") && is_junk_name("Thumbs.DB") && is_junk_name("._x.ARW"));
        assert!(!is_junk_name("DSC0001.ARW") && !is_junk_name("notes.txt"));
    }

    #[test]
    fn path_relations_ignore_trailing_separators_and_dots() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a");
        fs::create_dir_all(a.join("b")).unwrap();
        assert!(same_path(&a, &a.join(".")));
        assert!(same_path(&a, &a.join("b").join("..")));
        assert!(!same_path(&a, &a.join("b")));
        assert!(is_inside(&a.join("b"), &a));
        assert!(!is_inside(&a, &a), "chính nó không tính là nằm trong");
        assert!(!is_inside(&a, &a.join("b")));
        // Cả hai chưa tồn tại: vẫn so sánh theo chữ.
        assert!(same_path(&dir.path().join("x"), &dir.path().join("x").join(".")));
        assert!(is_inside(&dir.path().join("x").join("y"), &dir.path().join("x")));
    }

    // ---- Lọc theo danh sách ----

    #[test]
    fn only_real_looking_extensions_are_stripped_in_name_only_mode() {
        assert!(looks_like_ext(".jpg") && looks_like_ext(".CR3") && looks_like_ext(".mp4") && looks_like_ext(".7z"));
        assert!(!looks_like_ext(".0001") && !looks_like_ext(".") && !looks_like_ext("") && !looks_like_ext(".toolong"));
        assert!(!looks_like_ext(".a b") && !looks_like_ext(".ảnh"));
        assert!(has_file_extension("DSC0001.JPG") && !has_file_extension("DSC0001") && !has_file_extension("IMG.0001"));
        assert_eq!(stem_keys("dsc0001.arw"), ["dsc0001"]);
        assert_eq!(stem_keys("dsc0001.arw.cos"), ["dsc0001.arw", "dsc0001"]);
        assert_eq!(stem_keys("dsc0001.jpg.cos"), ["dsc0001.jpg"]);
        assert_eq!(stem_keys("img.0001"), ["img.0001"]);
        assert_eq!(stem_keys("dsc0001"), ["dsc0001"]);
        assert_eq!(entry_keys("DSC0001.JPG", MatchMode::NameOnly), ["dsc0001.jpg", "dsc0001"]);
        assert_eq!(entry_keys("IMG.0001", MatchMode::NameOnly), ["img.0001"]);
        assert_eq!(entry_keys("DSC0001.ARW", MatchMode::Exact), ["dsc0001.arw"]);
    }

    fn shoot(dir: &Path) -> PathBuf {
        let src = dir.join("src");
        for name in ["DSC0001.ARW", "DSC0002.ARW", "DSC0003.ARW", "DSC0001.JPG", "DSC0002.XMP"] {
            write(&src, name, name);
        }
        src
    }

    #[test]
    fn no_list_takes_every_scanned_file() {
        let dir = tempfile::tempdir().unwrap();
        let src = shoot(dir.path());
        let plan = plan(&src, &dir.path().join("out"), &only(&[".ARW"]), true, None);
        assert_eq!(names(&plan.files), ["DSC0001.ARW", "DSC0002.ARW", "DSC0003.ARW"]);
        assert_eq!((plan.scanned, plan.missing.is_empty()), (3, true));
    }

    #[test]
    fn exact_mode_needs_the_whole_name_including_the_extension() {
        let dir = tempfile::tempdir().unwrap();
        let src = shoot(dir.path());
        let (files, missing) =
            plan_names(&src, &[".ARW", ".JPG"], "dsc0001.arw\nDSC0003.ARW\nDSC0002\nDSC0002.JPG\n", MatchMode::Exact);
        assert_eq!(files, ["DSC0001.ARW", "DSC0003.ARW"]);
        // Thiếu đuôi hoặc sai đuôi thì không khớp và được báo lại.
        assert_eq!(missing, ["DSC0002", "DSC0002.JPG"]);
    }

    #[test]
    fn name_only_mode_ignores_the_extension_on_both_sides() {
        let dir = tempfile::tempdir().unwrap();
        let src = shoot(dir.path());
        // Danh sách ghi tên ảnh JPG khách chọn, thư mục nguồn có RAW và JPG cùng tên.
        let (files, missing) =
            plan_names(&src, &[".ARW", ".JPG"], "DSC0001.jpg\nDSC0003\nDSC0009.JPG\n", MatchMode::NameOnly);
        assert_eq!(files, ["DSC0001.ARW", "DSC0001.JPG", "DSC0003.ARW"]);
        assert_eq!(missing, ["DSC0009.JPG"]);
    }

    #[test]
    fn name_only_mode_counts_capture_one_sidecars_under_the_raw_name() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src");
        for name in ["DSC0001.ARW", "DSC0001.ARW.cos", "DSC0002.ARW.cos", "DSC0003.JPG.cos"] {
            write(&src, name, "");
        }
        let (files, _) = plan_names(&src, &[".ARW", ".COS"], "DSC0001\nDSC0002", MatchMode::NameOnly);
        assert_eq!(files, ["DSC0001.ARW", "DSC0001.ARW.cos", "DSC0002.ARW.cos"]);
        // Mục ghi đầy đủ tên RAW cũng kéo theo file .cos của nó.
        let (files, _) = plan_names(&src, &[".ARW", ".COS"], "DSC0001.ARW", MatchMode::NameOnly);
        assert_eq!(files, ["DSC0001.ARW", "DSC0001.ARW.cos"]);
        // JPG không phải RAW nên `.JPG.cos` chỉ khớp khi ghi đủ `DSC0003.JPG`.
        let (files, _) = plan_names(&src, &[".COS"], "DSC0003.JPG", MatchMode::NameOnly);
        assert_eq!(files, ["DSC0003.JPG.cos"]);
        // Khớp đủ thì phải ghi đúng cả đuôi `.cos`.
        let (files, _) = plan_names(&src, &[".ARW", ".COS"], "DSC0001.ARW", MatchMode::Exact);
        assert_eq!(files, ["DSC0001.ARW"]);
    }

    #[test]
    fn name_only_mode_keeps_dots_inside_names() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src");
        write(&src, "IMG.0001.ARW", "");
        write(&src, "IMG.ARW", "");
        let (files, missing) = plan_names(&src, &[".ARW"], "IMG.0001", MatchMode::NameOnly);
        assert_eq!(files, ["IMG.0001.ARW"]);
        assert!(missing.is_empty());
    }

    #[test]
    fn a_list_may_be_one_line_separated_by_spaces_or_commas() {
        let dir = tempfile::tempdir().unwrap();
        let src = shoot(dir.path());
        for text in [
            "DSC0001.ARW DSC0003.ARW",
            "DSC0001.ARW, DSC0003.ARW",
            "DSC0001.ARW;DSC0003.ARW",
            "DSC0001.ARW\tDSC0003.ARW",
        ] {
            let (files, missing) = plan_names(&src, &[".ARW"], text, MatchMode::Exact);
            assert_eq!(files, ["DSC0001.ARW", "DSC0003.ARW"], "{text:?}");
            assert!(missing.is_empty(), "{text:?}");
        }
        // Một phần của hàng không có file: chỉ phần đó được báo thiếu (không báo cả hàng).
        let (files, missing) = plan_names(&src, &[".ARW"], "DSC0001.ARW DSC0009.ARW", MatchMode::Exact);
        assert_eq!((files, missing), (vec!["DSC0001.ARW".to_string()], vec!["DSC0009.ARW".to_string()]));
        // Không phần nào khớp: báo nguyên hàng.
        let (files, missing) = plan_names(&src, &[".ARW"], "X1.ARW X2.ARW", MatchMode::Exact);
        assert_eq!((files, missing), (Vec::<String>::new(), vec!["X1.ARW X2.ARW".to_string()]));
    }

    #[test]
    fn a_name_with_spaces_is_tried_whole_before_splitting() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src");
        write(&src, "IMG 0001.ARW", "");
        write(&src, "0001.ARW", "");
        let (files, _) = plan_names(&src, &[".ARW"], "IMG 0001.ARW", MatchMode::Exact);
        assert_eq!(files, ["IMG 0001.ARW"], "tên nguyên văn khớp thì không tách ra thêm 0001.ARW");
    }

    #[test]
    fn a_folder_list_is_never_split_on_spaces() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src");
        write(&src, "0001.ARW", "");
        let picks = dir.path().join("picks");
        write(&picks, "IMG 0001.JPG", "");
        let list = FilterList::load(&picks).unwrap();
        let plan = plan(&src, &dir.path().join("out"), &only(&[".ARW"]), true, Some((&list, MatchMode::NameOnly)));
        assert!(plan.files.is_empty(), "tên có khoảng trắng của thư mục không được tách thành 0001");
        assert_eq!(plan.missing, ["IMG 0001.JPG"]);
    }

    #[test]
    fn missing_entries_are_reported_once_in_list_order() {
        let dir = tempfile::tempdir().unwrap();
        let src = shoot(dir.path());
        let (files, missing) = plan_names(&src, &[".ARW"], "Z.ARW\nDSC0002.ARW\ny.arw\nz.arw\nZ.ARW", MatchMode::Exact);
        assert_eq!(files, ["DSC0002.ARW"]);
        assert_eq!(missing, ["Z.ARW", "y.arw"]);
    }

    #[test]
    fn an_empty_list_matches_nothing_instead_of_everything() {
        let dir = tempfile::tempdir().unwrap();
        let src = shoot(dir.path());
        let list = FilterList::from_text("");
        let plan = plan(&src, &dir.path().join("out"), &only(&[".ARW"]), true, Some((&list, MatchMode::Exact)));
        assert!(plan.files.is_empty());
        assert_eq!(plan.scanned, 3);
    }

    #[test]
    fn same_named_files_in_different_folders_are_all_selected() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src");
        write(&src.join("card1"), "DSC0001.ARW", "one");
        write(&src.join("card2"), "DSC0001.ARW", "two");
        let (files, _) = plan_names(&src, &[".ARW"], "dsc0001.arw", MatchMode::Exact);
        assert_eq!(files, ["DSC0001.ARW", "DSC0001.ARW"]);
    }

    // ---- Sao chép / di chuyển ----

    fn run_all(src: &Path, out: &Path, action: Action, conflict: OnConflict) -> Summary {
        let plan = plan(src, out, &only(&[".ARW"]), true, None);
        run(&plan.files, out, action, conflict, |_, _, _| {}).unwrap()
    }

    #[test]
    fn copy_keeps_the_sources_and_creates_the_destination() {
        let dir = tempfile::tempdir().unwrap();
        let src = shoot(dir.path());
        let out = dir.path().join("deep").join("out");
        let summary = run_all(&src, &out, Action::Copy, OnConflict::Skip);
        assert_eq!((summary.total, summary.done, summary.skipped, summary.failed), (3, 3, 0, 0));
        assert!(summary.notable.is_empty());
        assert_eq!(listing(&out), ["DSC0001.ARW", "DSC0002.ARW", "DSC0003.ARW"]);
        assert_eq!(fs::read_to_string(out.join("DSC0002.ARW")).unwrap(), "DSC0002.ARW");
        assert_eq!(listing(&src).len(), 5, "sao chép không đụng tới file gốc");
    }

    #[test]
    fn move_takes_the_files_out_of_the_source() {
        let dir = tempfile::tempdir().unwrap();
        let src = shoot(dir.path());
        let out = dir.path().join("out");
        let summary = run_all(&src, &out, Action::Move, OnConflict::Skip);
        assert_eq!((summary.total, summary.done), (3, 3));
        assert_eq!(listing(&out), ["DSC0001.ARW", "DSC0002.ARW", "DSC0003.ARW"]);
        assert_eq!(listing(&src), ["DSC0001.JPG", "DSC0002.XMP"], "chỉ file khớp đuôi bị dời");
    }

    #[test]
    fn copy_preserves_modification_times_and_leaves_no_temp_file() {
        let dir = tempfile::tempdir().unwrap();
        let src = shoot(dir.path());
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(86_400 * 30);
        let file = fs::File::options().write(true).open(src.join("DSC0001.ARW")).unwrap();
        file.set_modified(old).unwrap();
        drop(file);
        let out = dir.path().join("out");
        run_all(&src, &out, Action::Copy, OnConflict::Skip);
        let copied = fs::metadata(out.join("DSC0001.ARW")).unwrap().modified().unwrap();
        let drift = copied.duration_since(old).unwrap_or_else(|e| e.duration());
        assert!(drift.as_secs() < 2, "thời gian sửa đổi phải giữ nguyên: {drift:?}");
        assert!(listing(&out).iter().all(|n| !n.ends_with(".peatmp")), "{:?}", listing(&out));
    }

    #[test]
    fn skip_leaves_existing_destination_files_alone() {
        let dir = tempfile::tempdir().unwrap();
        let src = shoot(dir.path());
        let out = dir.path().join("out");
        write(&out, "DSC0002.ARW", "OLD");
        let summary = run_all(&src, &out, Action::Copy, OnConflict::Skip);
        assert_eq!((summary.done, summary.skipped), (2, 1));
        assert_eq!(summary.notable, [Item { name: "DSC0002.ARW".into(), outcome: Outcome::Skipped }]);
        assert_eq!(fs::read_to_string(out.join("DSC0002.ARW")).unwrap(), "OLD");
    }

    #[test]
    fn skip_with_move_keeps_the_source_of_a_skipped_file() {
        let dir = tempfile::tempdir().unwrap();
        let src = shoot(dir.path());
        let out = dir.path().join("out");
        write(&out, "DSC0002.ARW", "OLD");
        run_all(&src, &out, Action::Move, OnConflict::Skip);
        assert!(src.join("DSC0002.ARW").exists(), "file bị bỏ qua phải còn ở nguồn");
        assert!(!src.join("DSC0001.ARW").exists());
    }

    #[test]
    fn overwrite_replaces_existing_destination_files() {
        let dir = tempfile::tempdir().unwrap();
        let src = shoot(dir.path());
        let out = dir.path().join("out");
        write(&out, "DSC0002.ARW", "OLD");
        let summary = run_all(&src, &out, Action::Copy, OnConflict::Overwrite);
        assert_eq!((summary.done, summary.overwritten, summary.skipped, summary.failed), (3, 1, 0, 0));
        assert_eq!(summary.notable, [Item { name: "DSC0002.ARW".into(), outcome: Outcome::Overwritten }]);
        assert_eq!(fs::read_to_string(out.join("DSC0002.ARW")).unwrap(), "DSC0002.ARW");
        assert_eq!(listing(&out), ["DSC0001.ARW", "DSC0002.ARW", "DSC0003.ARW"]);
    }

    #[test]
    fn overwrite_with_move_replaces_and_removes_the_source() {
        let dir = tempfile::tempdir().unwrap();
        let src = shoot(dir.path());
        let out = dir.path().join("out");
        write(&out, "DSC0001.ARW", "OLD");
        let summary = run_all(&src, &out, Action::Move, OnConflict::Overwrite);
        assert_eq!((summary.done, summary.overwritten), (3, 1));
        assert_eq!(fs::read_to_string(out.join("DSC0001.ARW")).unwrap(), "DSC0001.ARW");
        assert!(!src.join("DSC0001.ARW").exists());
    }

    #[test]
    fn keep_both_numbers_the_new_names_until_one_is_free() {
        let dir = tempfile::tempdir().unwrap();
        let src = shoot(dir.path());
        let out = dir.path().join("out");
        write(&out, "DSC0002.ARW", "OLD");
        write(&out, "DSC0002_1.ARW", "OLD1");
        write(&out, "DSC0002_2.ARW", "OLD2");
        let summary = run_all(&src, &out, Action::Copy, OnConflict::KeepBoth);
        assert_eq!((summary.done, summary.renamed), (3, 1));
        assert_eq!(
            summary.notable,
            [Item { name: "DSC0002.ARW".into(), outcome: Outcome::Renamed("DSC0002_3.ARW".into()) }]
        );
        assert_eq!(fs::read_to_string(out.join("DSC0002.ARW")).unwrap(), "OLD");
        assert_eq!(fs::read_to_string(out.join("DSC0002_3.ARW")).unwrap(), "DSC0002.ARW");
    }

    #[test]
    fn same_name_from_two_folders_is_never_overwritten_in_one_run() {
        // Hai thẻ nhớ cùng có DSC0001.ARW: dù chọn gì, file thứ hai không được đè lên file thứ nhất vừa chép.
        for (conflict, second) in [
            (OnConflict::Overwrite, Outcome::Renamed("DSC0001_1.ARW".into())),
            (OnConflict::KeepBoth, Outcome::Renamed("DSC0001_1.ARW".into())),
            (OnConflict::Skip, Outcome::Skipped),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let src = dir.path().join("src");
            write(&src.join("card1"), "DSC0001.ARW", "one");
            write(&src.join("card2"), "DSC0001.ARW", "two");
            let out = dir.path().join("out");
            let summary = run_all(&src, &out, Action::Copy, conflict);
            assert_eq!(summary.notable, [Item { name: "DSC0001.ARW".into(), outcome: second.clone() }], "{conflict:?}");
            assert_eq!(fs::read_to_string(out.join("DSC0001.ARW")).unwrap(), "one", "{conflict:?}");
            if second == Outcome::Skipped {
                assert_eq!(listing(&out), ["DSC0001.ARW"]);
            } else {
                assert_eq!(fs::read_to_string(out.join("DSC0001_1.ARW")).unwrap(), "two", "{conflict:?}");
            }
        }
    }

    #[test]
    fn a_name_taken_by_a_folder_is_a_conflict_not_a_crash() {
        let dir = tempfile::tempdir().unwrap();
        let src = shoot(dir.path());
        let out = dir.path().join("out");
        fs::create_dir_all(out.join("DSC0002.ARW")).unwrap();
        // Ghi đè lên một thư mục không làm được: báo lỗi, các file khác vẫn chạy, không để lại file tạm.
        let summary = run_all(&src, &out, Action::Copy, OnConflict::Overwrite);
        assert_eq!((summary.done, summary.failed), (2, 1));
        assert!(
            matches!(&summary.notable[0], Item { name, outcome: Outcome::Failed(e) } if name == "DSC0002.ARW" && !e.is_empty())
        );
        assert!(out.join("DSC0002.ARW").is_dir());
        assert!(!out.join(".DSC0002.ARW.peatmp").exists());
        assert!(src.join("DSC0002.ARW").exists());
        // Giữ cả hai thì đổi tên và thành công.
        let summary = run_all(&src, &out, Action::Copy, OnConflict::KeepBoth);
        assert!(summary.notable.iter().any(|i| i.outcome == Outcome::Renamed("DSC0002_1.ARW".into())), "{summary:?}");
    }

    #[test]
    fn a_failed_move_keeps_the_source_and_leaves_nothing_behind() {
        let dir = tempfile::tempdir().unwrap();
        let src = shoot(dir.path());
        let out = dir.path().join("out");
        fs::create_dir_all(out.join("DSC0001.ARW")).unwrap();
        let summary = run_all(&src, &out, Action::Move, OnConflict::Overwrite);
        assert_eq!((summary.done, summary.failed), (2, 1));
        assert!(src.join("DSC0001.ARW").exists(), "dời lỗi thì file gốc còn nguyên");
        assert!(!out.join(".DSC0001.ARW.peatmp").exists());
    }

    #[test]
    fn a_file_is_never_transferred_onto_itself() {
        let dir = tempfile::tempdir().unwrap();
        let src = shoot(dir.path());
        for action in Action::ALL {
            for conflict in OnConflict::ALL {
                let files = [src.join("DSC0001.ARW")];
                let summary = run(&files, &src, action, conflict, |_, _, _| {}).unwrap();
                assert_eq!((summary.done, summary.skipped), (0, 1), "{action:?} {conflict:?}");
                assert_eq!(fs::read_to_string(src.join("DSC0001.ARW")).unwrap(), "DSC0001.ARW");
            }
        }
    }

    #[test]
    fn progress_reports_every_file_in_order() {
        let dir = tempfile::tempdir().unwrap();
        let src = shoot(dir.path());
        let out = dir.path().join("out");
        let plan = plan(&src, &out, &only(&[".ARW"]), true, None);
        let mut seen = Vec::new();
        run(&plan.files, &out, Action::Copy, OnConflict::Skip, |done, total, name| {
            seen.push((done, total, name.to_string()))
        })
        .unwrap();
        assert_eq!(
            seen,
            [(1, 3, "DSC0001.ARW".to_string()), (2, 3, "DSC0002.ARW".to_string()), (3, 3, "DSC0003.ARW".to_string())]
        );
    }

    #[test]
    fn a_destination_that_cannot_be_created_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let src = shoot(dir.path());
        let blocker = write(dir.path(), "out", "i am a file");
        let files = [src.join("DSC0001.ARW")];
        assert!(run(&files, &blocker.join("sub"), Action::Copy, OnConflict::Skip, |_, _, _| {}).is_err());
    }

    #[test]
    fn nothing_to_do_still_succeeds_and_creates_the_destination() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("out");
        let summary = run(&[], &out, Action::Copy, OnConflict::Skip, |_, _, _| panic!("không có file nào")).unwrap();
        assert_eq!(summary, Summary::default());
        assert!(out.is_dir());
    }

    #[test]
    fn destination_inside_the_source_is_not_scanned_again_on_the_next_run() {
        let dir = tempfile::tempdir().unwrap();
        let src = shoot(dir.path());
        let out = src.join("Picked");
        let first = plan(&src, &out, &only(&[".ARW"]), true, None);
        run(&first.files, &out, Action::Copy, OnConflict::Skip, |_, _, _| {}).unwrap();
        let second = plan(&src, &out, &only(&[".ARW"]), true, None);
        assert_eq!(second.scanned, 3, "các bản đã chép trong Picked không bị quét lại");
        let summary = run(&second.files, &out, Action::Copy, OnConflict::Skip, |_, _, _| {}).unwrap();
        assert_eq!((summary.done, summary.skipped), (0, 3), "chạy lại thì mọi file đều đã có ở đích");
    }

    #[test]
    fn summary_counts_every_outcome() {
        let mut summary = Summary::default();
        summary.record("a", Outcome::Done);
        summary.record("b", Outcome::Overwritten);
        summary.record("c", Outcome::Renamed("c_1".into()));
        summary.record("d", Outcome::Skipped);
        summary.record("e", Outcome::Failed("x".into()));
        summary.record("f", Outcome::SourceKept("y".into()));
        assert_eq!(
            (summary.done, summary.overwritten, summary.renamed, summary.skipped, summary.failed),
            (3, 1, 1, 1, 2)
        );
        assert_eq!(summary.notable.len(), 5, "file thành công bình thường không có trong danh sách đáng chú ý");
    }
}
