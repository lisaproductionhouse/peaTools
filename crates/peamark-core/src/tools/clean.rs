//! Tab Dọn dẹp (`run_clean`, `move_to_predel` của bản Python nay là `move_to_trash`, `delete_clean_files`): tìm file rác
//! và dọn.
//!
//! Chỉ `scan` đọc hệ thống file; việc tính phí (`clean`) và ghi log do nơi gọi làm, và (theo quyết định "chỉ sửa (1)")
//! chỉ ở lần quét do người dùng bấm, KHÔNG ở lần làm mới danh sách sau khi dời/xoá.

use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};

use super::{
    JPG_EXTS, PNG_EXTS, RAW_EXTS, SIDECAR_EXTS, TRASH_DIR, VIDEO_EXTS, has_ext,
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
    /// Chế độ ảnh trùng: bản được giữ lại của nhóm (`None` ở các chế độ khác).
    pub duplicate_of: Option<PathBuf>,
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
    match params.mode {
        CleanMode::Duplicate => pick_extras(params, group_by_size(&params.dir)),
        mode => scan_orphans(&params.dir, mode, &params.keep),
    }
}

/// Như `scan`, nhưng ở chế độ ảnh trùng chỉ coi là trùng khi NỘI DUNG giống hệt nhau (không chỉ bằng dung lượng —
/// ảnh RAW không nén của cùng một máy thường bằng nhau từng byte dù là ảnh khác nhau). `progress(đã, tổng)` tính theo số
/// file phải đọc; trả `None` khi `cancelled()` báo huỷ.
pub fn scan_verified(
    params: &CleanParams,
    mut progress: impl FnMut(usize, usize),
    cancelled: &dyn Fn() -> bool,
) -> Option<CleanScan> {
    if params.mode != CleanMode::Duplicate {
        let found = scan(params);
        return (!cancelled()).then_some(found);
    }
    // Bản đã nằm trong thư mục Trash không được tính: nếu không, nó có thể thành "bản giữ lại" và bản đang dùng
    // bị đề nghị dọn.
    let groups: Vec<Vec<CleanFile>> = group_by_size(&params.dir)
        .into_iter()
        .map(|mut group| {
            group.retain(|file| !in_trash(&params.dir, &file.path));
            group
        })
        .filter(|g| g.len() > 1)
        .collect();
    let total: usize = groups.iter().map(Vec::len).sum();
    let mut done = 0;
    let mut identical = Vec::new();
    for group in groups {
        identical.extend(split_by_content(
            group,
            &mut || {
                done += 1;
                progress(done, total);
            },
            cancelled,
        ));
        if cancelled() {
            return None;
        }
    }
    Some(pick_extras(params, identical))
}

fn in_trash(root: &Path, path: &Path) -> bool {
    let relative = path.strip_prefix(root).unwrap_or(path);
    relative.parent().is_some_and(|parent| parent.iter().any(|part| part.eq_ignore_ascii_case(TRASH_DIR)))
}

const HEAD_BYTES: u64 = 16 * 1024;
const CHUNK_BYTES: usize = 256 * 1024;

/// Chia một nhóm cùng dung lượng thành các nhóm giống hệt nhau. File không đọc được thì bị loại (không coi là trùng).
fn split_by_content(
    files: Vec<CleanFile>,
    on_file: &mut dyn FnMut(),
    cancelled: &dyn Fn() -> bool,
) -> Vec<Vec<CleanFile>> {
    // Ảnh khác nhau thường lộ ngay ở đầu file (EXIF) nên so phần đầu trước, chỉ đọc hết khi phần đầu trùng.
    let mut classes: Vec<(Vec<u8>, Vec<CleanFile>)> = Vec::new();
    for file in files {
        if cancelled() {
            break;
        }
        on_file();
        let mut head = Vec::new();
        let read = fs::File::open(&file.path).and_then(|f| f.take(HEAD_BYTES).read_to_end(&mut head));
        if read.is_err() {
            continue;
        }
        let same = classes
            .iter_mut()
            .find(|(other, members)| *other == head && same_content(&members[0].path, &file.path, cancelled));
        match same {
            Some((_, members)) => members.push(file),
            None => classes.push((head, vec![file])),
        }
    }
    classes.into_iter().map(|(_, members)| members).collect()
}

fn same_content(a: &Path, b: &Path, cancelled: &dyn Fn() -> bool) -> bool {
    let (Ok(mut a), Ok(mut b)) = (fs::File::open(a), fs::File::open(b)) else { return false };
    let (mut buf_a, mut buf_b) = (vec![0u8; CHUNK_BYTES], vec![0u8; CHUNK_BYTES]);
    while !cancelled() {
        let (Ok(n), Ok(m)) = (read_full(&mut a, &mut buf_a), read_full(&mut b, &mut buf_b)) else { return false };
        if buf_a[..n] != buf_b[..m] {
            return false;
        }
        if n == 0 {
            return true;
        }
    }
    false
}

/// Đọc đầy `buf` (trừ khi hết file) để hai luồng đọc so được từng khối.
fn read_full(reader: &mut impl Read, buf: &mut [u8]) -> io::Result<usize> {
    let mut filled = 0;
    while filled < buf.len() {
        match reader.read(&mut buf[filled..])? {
            0 => break,
            n => filled += n,
        }
    }
    Ok(filled)
}

/// Nhóm ảnh theo dung lượng, giữ thứ tự gặp đầu tiên của từng dung lượng (dict của Python).
fn group_by_size(dir: &Path) -> Vec<Vec<CleanFile>> {
    let valid = |ext: &str| has_ext(RAW_EXTS, ext) || has_ext(JPG_EXTS, ext) || has_ext(PNG_EXTS, ext);

    let mut groups: Vec<Vec<CleanFile>> = Vec::new();
    let mut index: HashMap<u64, usize> = HashMap::new();
    walk(dir, |root, _, files| {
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
            groups[slot].push(CleanFile { path, name: f.clone(), dir: root.to_path_buf(), size, duplicate_of: None });
        }
        true
    });
    groups
}

/// Trong mỗi nhóm trùng: chọn bản giữ lại, các bản còn lại là file dư.
fn pick_extras(params: &CleanParams, groups: Vec<Vec<CleanFile>>) -> CleanScan {
    let mut out = CleanScan::default();
    for items in groups {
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
            out.files.push(CleanFile { duplicate_of: Some(kept.path.clone()), ..extra.clone() });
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
    walk(dir, |root, _, files| {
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
                out.files.push(CleanFile { path, name: f.clone(), dir: root.to_path_buf(), size, duplicate_of: None });
            }
        }
        true
    });
    out
}

/// "Dời vào Trash": chuyển từng file vào thư mục con `Trash` cạnh nó (tạo nếu chưa có), rồi đổi tên các bản giữ
/// lại. Lỗi từng file bị bỏ qua như Python. Trả về số file đã dời.
pub fn move_to_trash(scan: &CleanScan) -> usize {
    let moved = scan.files.iter().filter(|f| move_beside(f, TRASH_DIR).is_ok()).count();
    apply_renames(&scan.renames);
    moved
}

/// Chuyển một file vào thư mục con `folder` nằm cạnh nó (tạo nếu chưa có).
pub fn move_beside(file: &CleanFile, folder: &str) -> io::Result<()> {
    let target_dir = file.dir.join(folder);
    let name = file.path.file_name().map(|n| n.to_os_string()).unwrap_or_else(|| file.name.clone().into());
    fs::create_dir_all(&target_dir)?;
    pathutil::move_file(&file.path, &target_dir.join(name))?;
    Ok(())
}

/// "Xoá vĩnh viễn": xoá từng file (lỗi bị bỏ qua), rồi đổi tên các bản giữ lại. Trả về số file đã xoá.
pub fn delete_files(scan: &CleanScan) -> usize {
    let deleted = scan.files.iter().filter(|f| fs::remove_file(&f.path).is_ok()).count();
    apply_renames(&scan.renames);
    deleted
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
        assert_eq!(scan.renames, vec![(newest.clone(), d.join("IMG_001 .jpg"))]);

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
    fn camera_style_names_are_renamed_like_the_original() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let kept = write(d, "DSC_0001.jpg", 100);
        write(d, "DSC_00002.jpg", 100);
        let p = CleanParams { dup_newest: false, ..params(d, CleanMode::Duplicate) };
        let scan = scan(&p);
        assert_eq!(names(&scan), ["DSC_00002.jpg"]);
        assert_eq!(scan.renames, vec![(kept, d.join("DSC.jpg"))]);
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
    fn move_to_trash_moves_next_to_the_file_then_renames() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        fs::create_dir_all(d.join("sub")).unwrap();
        let trash_a = write(d, "IMG_001.jpg", 100);
        let trash_b = write(&d.join("sub"), "IMG_001_2.jpg", 100);
        let kept = write(d, "IMG_001 (1).jpg", 100);
        set_mtime(&trash_a, 1_000);
        set_mtime(&trash_b, 2_000);
        set_mtime(&kept, 3_000);

        let scan = scan(&params(d, CleanMode::Duplicate));
        assert_eq!(scan.files.len(), 2);
        let moved = move_to_trash(&scan);
        assert_eq!(moved, 2);
        assert!(d.join("Trash/IMG_001.jpg").exists());
        assert!(d.join("sub/Trash/IMG_001_2.jpg").exists());
        assert!(!trash_a.exists() && !trash_b.exists());
        // bản giữ lại được đổi tên (bỏ "(1)" nhưng còn dấu cách đứng trước, như bản gốc)
        assert!(!kept.exists());
        assert!(d.join("IMG_001 .jpg").exists());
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
    fn delete_files_removes_and_renames() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        write(d, "IMG_001.jpg", 100);
        write(d, "IMG_001_1.jpg", 100);
        let kept = write(d, "IMG_001 copy.jpg", 100);
        set_mtime(&d.join("IMG_001.jpg"), 1);
        set_mtime(&d.join("IMG_001_1.jpg"), 2);
        set_mtime(&kept, 3);
        let scan = scan(&params(d, CleanMode::Duplicate));
        assert_eq!(names(&scan), ["IMG_001.jpg", "IMG_001_1.jpg"]);
        assert_eq!(delete_files(&scan), 2);
        assert!(!d.join("IMG_001_1.jpg").exists());
        // "IMG_001.jpg" cũ đã bị xoá nên tên sạch trống: bản giữ lại ("IMG_001 copy.jpg", mtime 3) được đổi về tên đó
        assert!(!kept.exists());
        let renamed = d.join("IMG_001.jpg");
        assert!(renamed.exists());
        assert_eq!(pathutil::getmtime(&renamed).unwrap(), 3.0);
        // dùng lại danh sách cũ khi các file đã không còn: chỉ bỏ qua, không lỗi
        fs::remove_file(&renamed).unwrap();
        assert_eq!(delete_files(&scan), 0);
    }

    #[test]
    fn a_rescan_after_moving_to_trash_is_what_the_ui_refreshes() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        write(d, "A.ARW", 10);
        write(d, "A.jpg", 3);
        let first = scan(&params(d, CleanMode::NonRaw));
        assert_eq!(first.files.len(), 1);
        move_to_trash(&first);
        // file đã sang Trash (không còn RAW cùng thư mục) nên lần quét lại trống
        assert!(scan(&params(d, CleanMode::NonRaw)).files.is_empty());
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
