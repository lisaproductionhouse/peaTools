//! Màn Dọn dẹp: tìm file rác (sidecar mồ côi, ảnh non-RAW, ảnh trùng) và dời vào `TO_DELETE` ở gốc dự án.
//!
//! Chỉ `scan` đọc hệ thống file; việc tính phí (`clean`) và ghi log do nơi gọi làm, và (theo quyết định "chỉ sửa (1)")
//! chỉ ở lần quét do người dùng bấm, KHÔNG ở lần làm mới danh sách sau khi dời/xoá.

use std::{
    collections::{HashMap, HashSet},
    fs,
    hash::{DefaultHasher, Hasher},
    io::{self, Read},
    path::{Path, PathBuf},
};

use super::{
    JPG_EXTS, PNG_EXTS, RAW_EXTS, SIDECAR_EXTS, TRASH_DIR, VIDEO_EXTS, has_ext, is_trash_dir,
    pathutil::{self, ext_lower, py_len, splitext, walk},
    text::{has_dup_suffix, strip_camera_suffix, strip_dup_suffix},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CleanMode {
    /// Sidecar (XMP, XML...) mồ côi: không còn file gốc đi kèm.
    Sidecar,
    /// Ảnh JPG/PNG/... đã có file RAW (hoặc video) gốc cùng tên trong thư mục.
    NonRaw,
    /// Ảnh trùng: cùng dung lượng, chỉ giữ một bản.
    Duplicate,
}

impl CleanMode {
    /// Chuỗi của `clean_mode` bên Python; cũng là giá trị `mode` gửi trong log sử dụng.
    pub fn code(self) -> &'static str {
        match self {
            CleanMode::Sidecar => "SIDECAR",
            CleanMode::NonRaw => "NON_RAW",
            CleanMode::Duplicate => "DUPLICATE",
        }
    }
}

/// Các ô "Giữ lại" của chế độ NON_RAW (`keep_ext_vars`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeepExts {
    pub dng: bool,
    pub jpg: bool,
    pub png: bool,
    pub psd: bool,
    pub tiff: bool,
    pub webp: bool,
}

impl KeepExts {
    fn set(&self) -> HashSet<&'static str> {
        let mut s = HashSet::new();
        if self.dng {
            s.insert(".dng");
        }
        if self.jpg {
            s.extend([".jpg", ".jpeg"]);
        }
        if self.png {
            s.insert(".png");
        }
        if self.psd {
            s.insert(".psd");
        }
        if self.tiff {
            s.extend([".tiff", ".tif"]);
        }
        if self.webp {
            s.insert(".webp");
        }
        s
    }
}

#[derive(Clone, Debug)]
pub struct CleanParams {
    pub dir: PathBuf,
    pub mode: CleanMode,
    pub keep: KeepExts,
    /// Ảnh trùng: giữ bản mới nhất (theo thời gian sửa); tắt thì giữ bản có tên "sạch" và ngắn nhất.
    pub dup_newest: bool,
    /// Ảnh trùng: bỏ hậu tố bản sao khỏi tên của bản được giữ.
    pub dup_rename: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CleanFile {
    pub path: PathBuf,
    pub name: String,
    pub dir: PathBuf,
    pub size: u64,
    /// Ảnh trùng: bản được giữ lại của nhóm.
    pub kept: Option<PathBuf>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CleanScan {
    pub files: Vec<CleanFile>,
    /// Cặp (tên cũ, tên mới) của bản được giữ khi bật "đổi tên bản giữ lại".
    pub renames: Vec<(PathBuf, PathBuf)>,
    pub total_size: u64,
}

/// "x.xx" MB như `f"{total_sz/(1024**2):.2f}"`.
pub fn format_mb(bytes: u64) -> String {
    format!("{:.2}", bytes as f64 / (1024.0 * 1024.0))
}

/// `os.path.isdir`.
pub fn is_dir(path: &str) -> bool {
    fs::metadata(path).is_ok_and(|m| m.is_dir())
}

/// Quét thư mục theo chế độ. File không đọc được dung lượng/thời gian bị bỏ qua (Python dừng cả lần quét với lỗi).
pub fn scan(params: &CleanParams) -> CleanScan {
    scan_with(params, &mut |_, _| {})
}

/// Như [`scan`], báo tiến độ (đã so, tổng cần so) khi đang so nội dung ảnh trùng.
pub fn scan_with(params: &CleanParams, on_progress: &mut dyn FnMut(usize, usize)) -> CleanScan {
    match params.mode {
        CleanMode::Duplicate => scan_duplicates(params, on_progress),
        mode => scan_orphans(&params.dir, mode, &params.keep),
    }
}

/// Số byte đầu file đem băm để loại nhanh ảnh khác nhau (cũng là cỡ khối khi so).
const BLOCK: usize = 64 * 1024;

/// Đọc cho tới khi đầy `buf` hoặc hết file.
fn read_full(reader: &mut impl Read, buf: &mut [u8]) -> io::Result<usize> {
    let mut filled = 0;
    while filled < buf.len() {
        match reader.read(&mut buf[filled..]) {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(filled)
}

fn head_hash(path: &Path) -> io::Result<u64> {
    let mut buf = vec![0; BLOCK];
    let n = read_full(&mut fs::File::open(path)?, &mut buf)?;
    let mut hasher = DefaultHasher::new();
    hasher.write(&buf[..n]);
    Ok(hasher.finish())
}

/// So từng byte, dừng ở khối đầu tiên khác nhau.
fn same_content(a: &Path, b: &Path) -> io::Result<bool> {
    let (mut file_a, mut file_b) = (fs::File::open(a)?, fs::File::open(b)?);
    let (mut buf_a, mut buf_b) = (vec![0; BLOCK], vec![0; BLOCK]);
    loop {
        let n_a = read_full(&mut file_a, &mut buf_a)?;
        let n_b = read_full(&mut file_b, &mut buf_b)?;
        if buf_a[..n_a] != buf_b[..n_b] {
            return Ok(false);
        }
        if n_a == 0 {
            return Ok(true);
        }
    }
}

/// Chia một nhóm cùng dung lượng thành các nhóm nội dung giống hệt nhau, giữ thứ tự gặp. File không đọc được
/// thì loại ra, không coi là trùng.
fn split_by_content(items: Vec<CleanFile>, on_file: &mut dyn FnMut()) -> Vec<Vec<CleanFile>> {
    // (mã băm phần đầu, các nhóm đã xác nhận giống nhau)
    let mut heads: Vec<(u64, Vec<Vec<CleanFile>>)> = Vec::new();
    for item in items {
        on_file();
        let Ok(head) = head_hash(&item.path) else { continue };
        let index = heads.iter().position(|(h, _)| *h == head).unwrap_or_else(|| {
            heads.push((head, Vec::new()));
            heads.len() - 1
        });
        let classes = &mut heads[index].1;
        match classes.iter_mut().find(|class| same_content(&class[0].path, &item.path).unwrap_or(false)) {
            Some(class) => class.push(item),
            None => classes.push(vec![item]),
        }
    }
    heads.into_iter().flat_map(|(_, classes)| classes).collect()
}

fn scan_duplicates(params: &CleanParams, on_progress: &mut dyn FnMut(usize, usize)) -> CleanScan {
    let valid = |ext: &str| has_ext(RAW_EXTS, ext) || has_ext(JPG_EXTS, ext) || has_ext(PNG_EXTS, ext);

    // Nhóm theo dung lượng, giữ thứ tự gặp đầu tiên của từng dung lượng (dict của Python).
    let mut groups: Vec<Vec<CleanFile>> = Vec::new();
    let mut index: HashMap<u64, usize> = HashMap::new();
    walk(&params.dir, |root, dirs, files| {
        dirs.retain(|d| !is_trash_dir(d));
        for f in files {
            if !valid(&ext_lower(f)) {
                continue;
            }
            let path = root.join(f);
            let Ok(size) = pathutil::getsize(&path) else { continue };
            let slot = *index.entry(size).or_insert_with(|| {
                groups.push(Vec::new());
                groups.len() - 1
            });
            groups[slot].push(CleanFile { path, name: f.clone(), dir: root.to_path_buf(), size, kept: None });
        }
        true
    });

    // Cùng dung lượng chưa phải trùng (ảnh RAW không nén cùng máy nặng y hệt nhau): so tiếp nội dung.
    groups.retain(|items| items.len() >= 2);
    let total = groups.iter().map(Vec::len).sum();
    let mut checked = 0;
    let identical: Vec<Vec<CleanFile>> = groups
        .into_iter()
        .flat_map(|items| {
            split_by_content(items, &mut || {
                checked += 1;
                on_progress(checked, total);
            })
        })
        .collect();

    let mut out = CleanScan::default();
    for items in identical {
        if items.len() < 2 {
            continue;
        }
        let ordered: Vec<CleanFile> = if params.dup_newest {
            let mut keyed = Vec::with_capacity(items.len());
            for item in items {
                // Không đọc được thời gian sửa thì bỏ cả nhóm, để khỏi xoá nhầm bản tốt.
                let Ok(mtime) = pathutil::getmtime(&item.path) else {
                    keyed.clear();
                    break;
                };
                keyed.push((mtime, item));
            }
            keyed.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
            keyed.into_iter().map(|(_, item)| item).collect()
        } else {
            let mut items = items;
            items.sort_by_key(|x| (has_dup_suffix(splitext(&x.name).0), py_len(&x.name)));
            items
        };
        let Some((kept, extras)) = ordered.split_first() else { continue };
        for extra in extras {
            out.total_size += extra.size;
            out.files.push(CleanFile { kept: Some(kept.path.clone()), ..extra.clone() });
        }
        if params.dup_rename {
            let (kept_stem, kept_ext) = splitext(&kept.name);
            if has_dup_suffix(kept_stem) {
                let clean_name = format!("{}{}", strip_dup_suffix(kept_stem), kept_ext);
                out.renames.push((kept.path.clone(), kept.dir.join(clean_name)));
            }
        }
    }
    out
}

fn scan_orphans(dir: &Path, mode: CleanMode, keep: &KeepExts) -> CleanScan {
    let keep = keep.set();
    let media = |ext: &str| {
        has_ext(RAW_EXTS, ext) || has_ext(VIDEO_EXTS, ext) || has_ext(JPG_EXTS, ext) || has_ext(PNG_EXTS, ext)
    };
    let non_raw_target = |ext: &str| {
        has_ext(JPG_EXTS, ext) || has_ext(PNG_EXTS, ext) || [".dng", ".webp", ".tiff", ".tif", ".psd"].contains(&ext)
    };
    let originals: Vec<&str> =
        RAW_EXTS.iter().copied().filter(|e| *e != ".dng").chain(VIDEO_EXTS.iter().copied()).collect();

    let mut out = CleanScan::default();
    walk(dir, |root, dirs, files| {
        dirs.retain(|d| !is_trash_dir(d));
        let (mut media_full, mut media_stems, mut base_files) = (HashSet::new(), HashSet::new(), HashSet::new());
        for f in files {
            let lower = f.to_lowercase();
            let (stem, ext) = splitext(&lower);
            if !has_ext(SIDECAR_EXTS, ext) {
                base_files.insert(lower.clone());
            }
            if media(ext) {
                media_stems.insert(stem.to_string());
                media_full.insert(lower.clone());
            }
        }
        for f in files {
            let lower = f.to_lowercase();
            let (stem, ext) = splitext(&lower);
            let is_trash = match mode {
                CleanMode::Sidecar => {
                    has_ext(SIDECAR_EXTS, ext)
                        && !media_full.contains(stem)
                        && !media_stems.contains(stem)
                        && !media_stems.contains(strip_camera_suffix(stem).as_str())
                }
                CleanMode::NonRaw => {
                    non_raw_target(ext)
                        && !keep.contains(ext)
                        && originals.iter().any(|b_ext| base_files.contains(&format!("{stem}{b_ext}")))
                }
                CleanMode::Duplicate => false,
            };
            if is_trash {
                let path = root.join(f);
                let Ok(size) = pathutil::getsize(&path) else { continue };
                out.total_size += size;
                out.files.push(CleanFile { path, name: f.clone(), dir: root.to_path_buf(), size, kept: None });
            }
        }
        true
    });
    out
}

/// Dời một file vào `root/TO_DELETE/<đường dẫn con>`. Ở đó đã có file cùng tên thì thêm `_1`, `_2`… (không đè
/// file đã dời trước đó). Trả về đường dẫn mới.
pub fn move_to_trash(root: &Path, file: &Path) -> io::Result<PathBuf> {
    let relative = file
        .strip_prefix(root)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "file nằm ngoài thư mục dự án"))?;
    if relative.components().any(|c| !matches!(c, std::path::Component::Normal(_))) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "đường dẫn không hợp lệ"));
    }
    let target = free_name(&root.join(TRASH_DIR).join(relative))?;
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    pathutil::move_file(file, &target)?;
    Ok(target)
}

/// `target` nếu chưa có gì ở đó, nếu có thì `tên_1.đuôi`, `tên_2.đuôi`…
fn free_name(target: &Path) -> io::Result<PathBuf> {
    if fs::symlink_metadata(target).is_err() {
        return Ok(target.to_path_buf());
    }
    let name = target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let (stem, ext) = splitext(&name);
    (1..10_000)
        .map(|n| target.with_file_name(format!("{stem}_{n}{ext}")))
        .find(|candidate| fs::symlink_metadata(candidate).is_err())
        .ok_or_else(|| io::Error::new(io::ErrorKind::AlreadyExists, "đã có quá nhiều file trùng tên"))
}

/// Đổi tên bản được giữ lại, chỉ khi tên mới chưa tồn tại.
pub fn apply_renames(renames: &[(PathBuf, PathBuf)]) {
    for (old, new) in renames {
        if pathutil::exists(old) && !pathutil::exists(new) {
            let _ = fs::rename(old, new);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{
        fs::{self, File},
        time::{Duration, SystemTime},
    };

    use super::*;

    fn write(dir: &Path, name: &str, size: usize) -> PathBuf {
        let p = dir.join(name);
        fs::write(&p, vec![b'x'; size]).unwrap();
        p
    }

    fn set_mtime(p: &Path, secs_since_epoch: u64) {
        let f = File::options().write(true).open(p).unwrap();
        f.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(secs_since_epoch)).unwrap();
    }

    fn params(dir: &Path, mode: CleanMode) -> CleanParams {
        CleanParams { dir: dir.to_path_buf(), mode, keep: KeepExts::default(), dup_newest: true, dup_rename: true }
    }

    fn names(scan: &CleanScan) -> Vec<String> {
        let mut n: Vec<String> = scan.files.iter().map(|f| f.name.clone()).collect();
        n.sort();
        n
    }

    #[test]
    fn mode_codes_match_python() {
        assert_eq!(CleanMode::Sidecar.code(), "SIDECAR");
        assert_eq!(CleanMode::NonRaw.code(), "NON_RAW");
        assert_eq!(CleanMode::Duplicate.code(), "DUPLICATE");
    }

    #[test]
    fn orphan_sidecars_are_found() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        write(d, "IMG_1.ARW", 10);
        write(d, "IMG_1.xmp", 1); // có RAW cùng tên -> giữ
        write(d, "IMG_2.xmp", 2); // mồ côi
        write(d, "C1642.MOV", 10);
        write(d, "C1642M01.XML", 3); // có video cùng tên gốc sau khi bỏ M01 -> giữ
        write(d, "C1642.MOV.xml", 4); // tên + đuôi video -> giữ
        write(d, "C9999M01.XML", 5); // mồ côi
        write(d, "notes.txt", 1); // không phải sidecar
        fs::create_dir_all(d.join("sub")).unwrap();
        write(&d.join("sub"), "B.xmp", 6); // mồ côi trong thư mục con (mỗi thư mục tự xét)
        write(&d.join("sub"), "IMG_1.ARW", 1); // RAW ở thư mục khác không cứu được sidecar của sub

        let scan = scan(&params(d, CleanMode::Sidecar));
        assert_eq!(names(&scan), ["B.xmp", "C9999M01.XML", "IMG_2.xmp"]);
        assert_eq!(scan.total_size, 2 + 5 + 6);
        assert!(scan.renames.is_empty());
    }

    #[test]
    fn non_raw_images_with_original_are_found() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        write(d, "A.ARW", 10);
        write(d, "A.jpg", 3); // có RAW -> rác
        write(d, "A.png", 4); // rác
        write(d, "A.dng", 5); // .dng là mục tiêu nhưng KHÔNG tính làm bản gốc
        write(d, "B.dng", 5); // chỉ có dng -> không phải rác
        write(d, "B.jpg", 3); // chỉ có dng làm "gốc" -> không phải rác
        write(d, "V.MP4", 10);
        write(d, "V.jpg", 2); // video gốc -> rác
        write(d, "C.jpg", 2); // không có gốc -> giữ
        write(d, "A.xmp", 1); // sidecar không bị tính ở chế độ này

        let all = scan(&params(d, CleanMode::NonRaw));
        assert_eq!(names(&all), ["A.dng", "A.jpg", "A.png", "V.jpg"]);

        let keep = CleanParams {
            keep: KeepExts { jpg: true, dng: true, ..Default::default() },
            ..params(d, CleanMode::NonRaw)
        };
        let kept = scan(&keep);
        assert_eq!(names(&kept), ["A.png"], "tick JPG và DNG thì chỉ còn PNG");
    }

    #[test]
    fn non_raw_checks_each_directory_separately() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        fs::create_dir_all(d.join("raw")).unwrap();
        write(&d.join("raw"), "A.ARW", 10);
        write(d, "A.jpg", 3); // RAW ở thư mục khác -> không tính
        assert!(scan(&params(d, CleanMode::NonRaw)).files.is_empty());
    }

    #[test]
    fn duplicates_keep_newest_and_rename_kept() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let old = write(d, "IMG_001.jpg", 100);
        let newest = write(d, "IMG_001 (1).jpg", 100);
        let mid = write(d, "IMG_001_2.jpg", 100);
        set_mtime(&old, 1_000_000);
        set_mtime(&mid, 2_000_000);
        set_mtime(&newest, 3_000_000);
        write(d, "other.jpg", 50); // dung lượng khác -> không trùng
        write(d, "notes.txt", 100); // không phải ảnh

        let scan = scan(&params(d, CleanMode::Duplicate));
        assert_eq!(names(&scan), ["IMG_001.jpg", "IMG_001_2.jpg"]);
        assert_eq!(scan.total_size, 200);
        // Bản mới nhất "IMG_001 (1).jpg" được giữ. Mẫu của bản gốc chỉ bỏ "(1)" chứ không bỏ dấu cách đứng trước nên
        // tên mới còn một dấu cách thừa: "IMG_001 .jpg" (lỗi của bản gốc, giữ nguyên và đã báo người dùng).
        assert_eq!(scan.renames, vec![(newest.clone(), d.join("IMG_001.jpg"))]);

        let no_rename = CleanParams { dup_rename: false, ..params(d, CleanMode::Duplicate) };
        assert!(self::scan(&no_rename).renames.is_empty());
    }

    #[test]
    fn duplicates_without_newest_prefer_clean_short_names() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        write(d, "IMG copy.jpg", 100);
        write(d, "IMG.jpg", 100);
        write(d, "IMG-2.jpg", 100);
        let p = CleanParams { dup_newest: false, ..params(d, CleanMode::Duplicate) };
        let scan = scan(&p);
        // "IMG.jpg" không có hậu tố -> được giữ; hai bản còn lại bị liệt kê
        assert_eq!(names(&scan), ["IMG copy.jpg", "IMG-2.jpg"]);
        assert!(scan.renames.is_empty(), "bản giữ lại không có hậu tố nên không đổi tên");
    }

    #[test]
    fn duplicates_without_newest_break_ties_by_shorter_name() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        // cả ba đều "có hậu tố" theo mẫu của bản gốc -> tên ngắn nhất thắng
        write(d, "A_1.jpg", 100);
        write(d, "A_22.jpg", 100);
        write(d, "A_333.jpg", 100);
        let p = CleanParams { dup_newest: false, dup_rename: false, ..params(d, CleanMode::Duplicate) };
        assert_eq!(names(&scan(&p)), ["A_22.jpg", "A_333.jpg"]);
    }

    /// Tên kiểu máy ảnh "DSC_0001.jpg" khớp mẫu hậu tố (`_0001`), nên bản được giữ bị đổi thành "DSC.jpg" khi bật
    /// "Xóa đuôi thừa" (mặc định bật). Đây là hành vi của bản gốc, giữ nguyên và đã báo người dùng.
    #[test]
    fn camera_numbers_are_never_renamed() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        write(d, "DSC_0001.jpg", 100);
        write(d, "DSC_00002.jpg", 100);
        let p = CleanParams { dup_newest: false, ..params(d, CleanMode::Duplicate) };
        let scan = self::scan(&p);
        assert_eq!(names(&scan), ["DSC_00002.jpg"]);
        assert!(scan.renames.is_empty());
    }

    #[test]
    fn same_size_but_different_content_is_not_a_duplicate() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        // Hai "ảnh RAW" nặng y hệt, khác nhau ngay đầu file.
        fs::write(d.join("a.ARW"), vec![1; 100]).unwrap();
        fs::write(d.join("b.ARW"), vec![2; 100]).unwrap();
        // Giống phần đầu, chỉ khác byte cuối (sau khối băm đầu).
        let mut long = vec![3; 3 * BLOCK];
        fs::write(d.join("c.ARW"), &long).unwrap();
        *long.last_mut().unwrap() = 4;
        fs::write(d.join("d.ARW"), &long).unwrap();
        fs::write(d.join("e.ARW"), &long).unwrap();
        let mut steps = Vec::new();
        let p = CleanParams { dup_newest: false, ..params(d, CleanMode::Duplicate) };
        let scan = scan_with(&p, &mut |done, total| steps.push((done, total)));
        assert_eq!(names(&scan), ["e.ARW"]);
        assert_eq!(scan.files[0].kept.as_deref(), Some(d.join("d.ARW").as_path()));
        assert_eq!(steps.last(), Some(&(5, 5)), "báo tiến độ đủ số file phải so");
    }

    #[test]
    fn duplicates_span_subfolders_but_ignore_non_images() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        fs::create_dir_all(d.join("a")).unwrap();
        fs::create_dir_all(d.join("b")).unwrap();
        let first = write(&d.join("a"), "x.ARW", 70);
        let second = write(&d.join("b"), "y.arw", 70);
        set_mtime(&first, 5_000_000);
        set_mtime(&second, 4_000_000);
        write(d, "clip.mp4", 70); // video không nằm trong danh sách ảnh của chế độ trùng
        let scan = scan(&params(d, CleanMode::Duplicate));
        assert_eq!(scan.files.len(), 1);
        assert_eq!(scan.files[0].name, "y.arw", "bản cũ hơn bị liệt kê");
    }

    #[test]
    fn move_to_trash_keeps_the_folder_layout_without_overwriting() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        fs::create_dir_all(d.join("sub")).unwrap();
        let first = write(&d.join("sub"), "a.xmp", 1);
        assert_eq!(move_to_trash(d, &first).unwrap(), d.join("TO_DELETE").join("sub").join("a.xmp"));
        assert!(!first.exists());
        // Dời tiếp một file cùng tên: giữ cả hai.
        let again = write(&d.join("sub"), "a.xmp", 2);
        assert_eq!(move_to_trash(d, &again).unwrap(), d.join("TO_DELETE").join("sub").join("a_1.xmp"));
        assert_eq!(fs::read(d.join("TO_DELETE/sub/a.xmp")).unwrap().len(), 1);
        // File ngoài thư mục dự án thì không đụng tới.
        let other = tempfile::tempdir().unwrap();
        let outside = write(other.path(), "x.xmp", 1);
        assert!(move_to_trash(d, &outside).is_err());
        assert!(outside.exists());
    }

    #[test]
    fn trash_folders_are_not_scanned_again() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        fs::create_dir_all(d.join("TO_DELETE")).unwrap();
        fs::create_dir_all(d.join("sub").join("Trash")).unwrap();
        write(&d.join("TO_DELETE"), "old.xmp", 1);
        write(&d.join("sub").join("Trash"), "old2.xmp", 1);
        write(d, "orphan.xmp", 1);
        assert_eq!(names(&scan(&params(d, CleanMode::Sidecar))), ["orphan.xmp"]);

        write(d, "P.jpg", 100);
        write(&d.join("TO_DELETE"), "P copy.jpg", 100);
        assert!(scan(&params(d, CleanMode::Duplicate)).files.is_empty(), "bản đã dời không được tính là trùng");
    }

    #[test]
    fn duplicates_name_their_kept_copy() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let kept = write(d, "IMG.jpg", 100);
        write(d, "IMG copy.jpg", 100);
        let p = CleanParams { dup_newest: false, ..params(d, CleanMode::Duplicate) };
        let found = scan(&p);
        assert_eq!(found.files[0].kept.as_deref(), Some(kept.as_path()));
    }

    #[test]
    fn rename_is_skipped_when_target_exists() {
        let dir = tempfile::tempdir().unwrap();
        let old = write(dir.path(), "a (1).jpg", 1);
        let new = write(dir.path(), "a.jpg", 2);
        apply_renames(&[(old.clone(), new.clone())]);
        assert!(old.exists());
        assert_eq!(fs::read(&new).unwrap().len(), 2);
        // tên cũ không còn thì không làm gì và không lỗi
        apply_renames(&[(dir.path().join("missing.jpg"), dir.path().join("zzz.jpg"))]);
    }

    #[test]
    fn size_text_and_dir_check() {
        assert_eq!(format_mb(0), "0.00");
        assert_eq!(format_mb(1572864), "1.50");
        let dir = tempfile::tempdir().unwrap();
        assert!(is_dir(dir.path().to_str().unwrap()));
        assert!(!is_dir(dir.path().join("x").to_str().unwrap()));
        assert!(!is_dir(""));
    }
}
