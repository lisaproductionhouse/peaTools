//! Tab Dung lượng (`run_optimize`, `_get_group_info`): chọn nhóm file vừa đủ một hạn mức dung lượng.
//!
//! Việc gọi server (trừ phí `opt`, ghi log "optimize") do nơi gọi làm, xen giữa `scan_pool` và `select` đúng như
//! thứ tự của Python: quét -> (không có file thì dừng, không tính phí) -> trừ phí -> chọn.

use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use super::{
    RAW_EXTS, SIDECAR_EXTS, VIDEO_EXTS, has_ext, is_image_ext,
    pathutil::{self, compare_logical, entry_kind, ext_lower, splitext, stem_lower},
    text::strip_camera_suffix,
};
use crate::pycompat;

const BYTES_PER_GIB: f64 = 1024.0 * 1024.0 * 1024.0;
const MIB: u64 = 1024 * 1024;
/// Hạn mức tối đa cho phép, tính bằng GB (2TB).
pub const MAX_LIMIT_GB: f64 = 2048.0;
/// Hạn mức mặc định khi để trống ô "Giới hạn".
pub const DEFAULT_LIMIT_GB: f64 = 14.8;
/// Bảng quy hoạch động cần khoảng `số file * hạn mức(MiB) / 8` byte; vượt mức này thì không tính tổ hợp (bản Python lúc
/// đó chạy hàng giờ và ngốn hết bộ nhớ).
const MAX_KNAPSACK_TABLE_BYTES: u64 = 3 * 1024 * 1024 * 1024;

// ---------------------------------------------------------------------------------------------------------------
// Hạn mức
// ---------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LimitError {
    /// "Invalid value!": không đọc được số, hoặc hạn mức còn lại <= 0.
    Invalid,
    /// "Limit too large! Max allowed is 2TB (2048GB)."
    TooLarge,
}

/// Hạn mức còn lại (byte) = `float(limit hoặc 14.8) - float(minus hoặc 0.0)` GB.
///
/// Thứ tự kiểm tra như Python: lỗi đọc số hoặc kết quả không hữu hạn -> `Invalid`; `int(bytes) <= 0` -> `Invalid`;
/// quá 2048 GB -> `TooLarge`.
pub fn parse_limit(limit_text: &str, minus_text: &str) -> Result<u64, LimitError> {
    let limit = if limit_text.is_empty() {
        DEFAULT_LIMIT_GB
    } else {
        pycompat::py_float(limit_text).ok_or(LimitError::Invalid)?
    };
    let minus = if minus_text.is_empty() { 0.0 } else { pycompat::py_float(minus_text).ok_or(LimitError::Invalid)? };
    let actual_gb = limit - minus;
    let bytes = actual_gb * (1024.0 * 1024.0 * 1024.0);
    if !bytes.is_finite() {
        return Err(LimitError::Invalid);
    }
    if bytes.trunc() <= 0.0 {
        return Err(LimitError::Invalid);
    }
    if actual_gb > MAX_LIMIT_GB {
        return Err(LimitError::TooLarge);
    }
    Ok(bytes.trunc() as u64)
}

// ---------------------------------------------------------------------------------------------------------------
// Quét
// ---------------------------------------------------------------------------------------------------------------

/// Một mục có thể chọn: file chính cùng các sidecar đi kèm (hoặc cả thư mục).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PoolItem {
    pub dir: PathBuf,
    pub name: String,
    pub size: u64,
    /// Tên file chính, rồi các sidecar (`group` của Python).
    pub group: Vec<String>,
    /// Tên mọi mục trong thư mục theo thứ tự Explorer (thư mục trước, file sau), dùng khi chọn trong Explorer.
    pub explorer: Arc<Vec<String>>,
}

#[derive(Clone, Debug, Default)]
pub struct SpaceScan {
    /// Các thư mục nguồn đã chuẩn hoá và tồn tại (xem `resolve_dirs`).
    pub dirs: Vec<PathBuf>,
    pub include_dirs: bool,
    pub include_video: bool,
    pub include_raw: bool,
    pub include_image: bool,
    /// Tên file (không đuôi) bắt đầu quét; rỗng là từ đầu.
    pub start_stem: String,
}

/// `get_opt_dirs`: giữ các ô đường dẫn tồn tại (file cũng được tính là tồn tại, như `os.path.exists`), chuẩn hoá.
pub fn resolve_dirs(texts: &[String]) -> Vec<PathBuf> {
    texts.iter().filter(|t| pathutil::exists(Path::new(t.as_str()))).map(|t| pathutil::normpath(Path::new(t))).collect()
}

/// `os.path.splitext(start.strip())[0]` (rỗng nếu ô trống).
pub fn start_stem_of(raw: &str) -> String {
    let raw = raw.trim();
    if raw.is_empty() { String::new() } else { splitext(raw).0.to_string() }
}

/// Dung lượng một thư mục: tổng mọi file bên trong. Gặp lỗi đầu tiên thì dừng và giữ phần đã cộng (`try/except: pass`
/// bao quanh cả vòng lặp bên Python).
fn dir_size(path: &Path, cancelled: &dyn Fn() -> bool) -> u64 {
    let mut total = 0u64;
    pathutil::walk(path, |root, _, files| {
        if cancelled() {
            return false;
        }
        for f in files {
            match pathutil::getsize(&root.join(f)) {
                Ok(n) => total += n,
                Err(_) => return false,
            }
        }
        true
    });
    total
}

/// Tên file `main` có khớp làm sidecar của `main_name` không (`_get_group_info`)?
///
/// Khớp khi cùng tên gốc, hoặc cùng cả tên lẫn đuôi gốc (C1642.MOV.xml), hoặc có hậu tố M01/S01 kiểu máy quay
/// (C1642M01.XML). KHÔNG dùng "bắt đầu bằng" vì sẽ ghép nhầm C16420.xml vào C1642.
fn is_sidecar_of(main_name: &str, candidate: &str) -> bool {
    let (cand_stem, cand_ext) = splitext(candidate);
    if !has_ext(SIDECAR_EXTS, &cand_ext.to_lowercase()) {
        return false;
    }
    let cand_stem = cand_stem.to_lowercase();
    let main_stem = stem_lower(main_name);
    let main_full = main_name.to_lowercase();
    cand_stem == main_stem || cand_stem == main_full || strip_camera_suffix(&cand_stem) == main_stem
}

struct Entry {
    name: String,
    path: PathBuf,
    is_dir: bool,
}

/// Mục `name` đứng trước ô "Bắt đầu" theo thứ tự tên của Explorer (so tên không đuôi) — các mục này bị bỏ qua.
pub fn is_before_start(name: &str, start_stem: &str) -> bool {
    !start_stem.is_empty() && compare_logical(splitext(name).0, start_stem).is_lt()
}

/// Quét các thư mục nguồn, trả danh sách mục theo thứ tự thư mục (mỗi thư mục: thư mục con trước, file sau, đều theo
/// thứ tự tên của Explorer).
pub fn scan_pool(scan: &SpaceScan) -> Vec<PoolItem> {
    let accept = |name: &str, is_dir: bool| {
        if is_before_start(name, &scan.start_stem) {
            return false;
        }
        let ext = ext_lower(name);
        // `if/elif` của Python: một điều kiện đúng là đủ.
        (scan.include_dirs && is_dir)
            || (scan.include_video && has_ext(VIDEO_EXTS, &ext))
            || (scan.include_raw && has_ext(RAW_EXTS, &ext))
            || (scan.include_image && is_image_ext(&ext))
    };
    scan_pool_with(&scan.dirs, accept, |_, _, _| {}, &|| false).unwrap_or_default()
}

/// Như `scan_pool` nhưng nơi gọi quyết định mục nào được lấy, theo dõi tiến độ và được huỷ giữa chừng.
///
/// `accept(tên, là_thư_mục)` chọn mục; `on_entry(đã_xét, tổng, tên)` được gọi trước mỗi mục. Trả `None` khi
/// `cancelled()` báo huỷ (được kiểm tra cả trong lúc đo dung lượng một thư mục lớn).
pub fn scan_pool_with(
    dirs: &[PathBuf],
    mut accept: impl FnMut(&str, bool) -> bool,
    mut on_entry: impl FnMut(usize, usize, &str),
    cancelled: &dyn Fn() -> bool,
) -> Option<Vec<PoolItem>> {
    // Đọc hết các thư mục nguồn trước để biết tổng số mục (cho thanh tiến độ).
    let mut listed: Vec<(&PathBuf, Vec<Entry>, Vec<Entry>)> = Vec::new();
    for path in dirs {
        let Ok(read_dir) = fs::read_dir(path) else { continue };
        let mut folders: Vec<Entry> = Vec::new();
        let mut files: Vec<Entry> = Vec::new();
        for entry in read_dir {
            let Ok(entry) = entry else { continue };
            let kind = entry_kind(&entry);
            let item = Entry {
                name: entry.file_name().to_string_lossy().into_owned(),
                path: entry.path(),
                is_dir: kind.is_dir,
            };
            if kind.is_dir {
                folders.push(item);
            } else if kind.is_file {
                files.push(item);
            }
        }
        listed.push((path, folders, files));
    }
    let entries_total: usize = listed.iter().map(|(_, folders, files)| folders.len() + files.len()).sum();
    let mut visited = 0usize;

    let mut pool: Vec<PoolItem> = Vec::new();
    for (path, mut folders, mut files) in listed {
        folders.sort_by(|a, b| compare_logical(&a.name, &b.name));
        files.sort_by(|a, b| compare_logical(&a.name, &b.name));
        let listing: Arc<Vec<String>> = Arc::new(folders.iter().chain(files.iter()).map(|e| e.name.clone()).collect());

        let mut used_sidecars: HashSet<String> = HashSet::new();
        for e in folders.iter().chain(files.iter()) {
            if cancelled() {
                return None;
            }
            on_entry(visited, entries_total, &e.name);
            visited += 1;
            if used_sidecars.contains(&e.name) || !accept(&e.name, e.is_dir) {
                continue;
            }

            let mut group = vec![e.name.clone()];
            let size = if e.is_dir {
                dir_size(&e.path, cancelled)
            } else {
                let Ok(mut size) = pathutil::getsize(&e.path) else { continue };
                for f in &files {
                    if f.name == e.name || !is_sidecar_of(&e.name, &f.name) {
                        continue;
                    }
                    if let Ok(n) = pathutil::getsize(&f.path) {
                        size += n;
                        group.push(f.name.clone());
                    }
                }
                size
            };
            if size > 0 {
                if group.len() > 1 {
                    used_sidecars.extend(group[1..].iter().cloned());
                }
                pool.push(PoolItem {
                    dir: path.clone(),
                    name: e.name.clone(),
                    size,
                    group,
                    explorer: Arc::clone(&listing),
                });
            }
        }
    }
    (!cancelled()).then_some(pool)
}

// ---------------------------------------------------------------------------------------------------------------
// Chọn
// ---------------------------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection {
    /// Chỉ số vào `pool`, theo thứ tự hiển thị.
    pub picked: Vec<usize>,
    pub total: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectError {
    /// Bảng quy hoạch động quá lớn (nhiều file và hạn mức rất lớn).
    TooBig,
}

/// Chế độ "Lần lượt": lấy từ trên xuống cho tới khi gặp mục đầu tiên không còn vừa thì dừng hẳn.
fn select_sequential(sizes: &[u64], limit_bytes: u64) -> Selection {
    let mut picked = Vec::new();
    let mut total = 0u64;
    for (i, &size) in sizes.iter().enumerate() {
        if total + size <= limit_bytes {
            picked.push(i);
            total += size;
        } else {
            break;
        }
    }
    Selection { picked, total }
}

/// Bộ nhớ (byte) của bảng "mục nào làm dp[w] tốt hơn" cho `items` mục và sức chứa `capacity` MiB.
fn knapsack_table_bytes(items: usize, capacity: usize) -> u64 {
    items as u64 * (capacity as u64 + 1).div_ceil(64) * 8
}

/// Kiểm tra TRƯỚC khi trừ phí: chế độ Tổ hợp có đủ bộ nhớ cho số file và hạn mức này không? (Bản Python không có kiểm
/// tra này: với số file và hạn mức rất lớn nó chạy hàng giờ rồi hết bộ nhớ, sau khi đã trừ phí.)
pub fn check_select(pool: &[PoolItem], limit_bytes: u64, sequential: bool) -> Result<(), SelectError> {
    if sequential {
        return Ok(());
    }
    let capacity = (limit_bytes / MIB) as usize;
    let candidates = pool.iter().filter(|it| it.size.div_ceil(MIB) as usize <= capacity).count();
    if knapsack_table_bytes(candidates, capacity) > MAX_KNAPSACK_TABLE_BYTES {
        Err(SelectError::TooBig)
    } else {
        Ok(())
    }
}

/// Chế độ "Tổ hợp": bài toán cái túi tính theo MiB (làm tròn lên) để vừa đầy hạn mức nhất, rồi nhét thêm các mục còn
/// lại từ lớn tới nhỏ nếu còn chỗ. Cách phá thế hòa và thứ tự kết quả giữ đúng như Python (xem chú thích từng bước).
fn select_knapsack(sizes: &[u64], limit_bytes: u64) -> Result<Selection, SelectError> {
    let capacity = (limit_bytes / MIB) as usize;
    let candidates: Vec<(usize, usize)> = sizes
        .iter()
        .enumerate()
        .filter_map(|(i, size)| {
            let weight = size.div_ceil(MIB) as usize;
            (weight <= capacity).then_some((weight, i))
        })
        .collect();

    if knapsack_table_bytes(candidates.len(), capacity) > MAX_KNAPSACK_TABLE_BYTES {
        return Err(SelectError::TooBig);
    }
    let row_words = (capacity + 1).div_ceil(64);

    // dp[w] = tổng trọng lượng lớn nhất không vượt w. `took[k]` ghi những w mà mục thứ k làm dp[w] tốt hơn (so sánh
    // `>` chặt như Python nên khi hòa thì giữ phương án cũ); dựa vào đó lần ngược ra đúng danh sách của Python.
    let mut dp = vec![0u32; capacity + 1];
    let mut took = vec![0u64; candidates.len() * row_words];
    for (k, &(weight, _)) in candidates.iter().enumerate() {
        let row = &mut took[k * row_words..(k + 1) * row_words];
        for w in (weight..=capacity).rev() {
            let better = dp[w - weight] + weight as u32;
            if better > dp[w] {
                dp[w] = better;
                row[w / 64] |= 1u64 << (w % 64);
            }
        }
    }

    let mut picked = Vec::new();
    let mut w = capacity;
    for k in (0..candidates.len()).rev() {
        if took[k * row_words + w / 64] >> (w % 64) & 1 == 1 {
            let (weight, index) = candidates[k];
            picked.push(index);
            w -= weight;
        }
    }
    picked.reverse();
    let mut total: u64 = picked.iter().map(|&i| sizes[i]).sum();

    let mut remaining: Vec<usize> = (0..sizes.len()).filter(|i| !picked.contains(i)).collect();
    remaining.sort_by(|&a, &b| sizes[b].cmp(&sizes[a])); // ổn định: bằng nhau thì giữ thứ tự quét
    for i in remaining {
        if total + sizes[i] <= limit_bytes {
            picked.push(i);
            total += sizes[i];
        }
    }
    Ok(Selection { picked, total })
}

/// Chọn mục theo chế độ. `limit_bytes` lấy từ `parse_limit`.
pub fn select(pool: &[PoolItem], limit_bytes: u64, sequential: bool) -> Result<Selection, SelectError> {
    let sizes: Vec<u64> = pool.iter().map(|item| item.size).collect();
    select_sizes(&sizes, limit_bytes, sequential)
}

/// Như `select` nhưng chỉ cần dung lượng từng mục (giao diện tính lại khi đổi hạn mức mà không quét lại).
pub fn select_sizes(sizes: &[u64], limit_bytes: u64, sequential: bool) -> Result<Selection, SelectError> {
    if sequential { Ok(select_sequential(sizes, limit_bytes)) } else { select_knapsack(sizes, limit_bytes) }
}

/// "x.xxxx GB" như `f"{size / (1024**3):.4f} GB"`.
pub fn format_gb(bytes: u64) -> String {
    format!("{:.4} GB", bytes as f64 / BYTES_PER_GIB)
}

/// Các thư mục có file được chọn, kèm tập tên cần chọn và danh sách tên của thư mục (cho việc chọn trong Explorer).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExplorerTask {
    pub dir: PathBuf,
    /// Tên cần chọn, theo thứ tự xuất hiện trong thư mục.
    pub names: Vec<String>,
}

/// `focus_explorer_opt`: gom các mục đã chọn theo thư mục (theo thứ tự lần đầu gặp), mỗi thư mục là tập tên file chính
/// và sidecar; sắp theo thứ tự Explorer của thư mục đó.
pub fn explorer_tasks(items: &[PoolItem]) -> Vec<ExplorerTask> {
    struct Grouped<'a> {
        dir: PathBuf,
        wanted: HashSet<&'a str>,
        listing: Arc<Vec<String>>,
    }
    let mut tasks: Vec<Grouped> = Vec::new();
    for item in items {
        let slot = match tasks.iter().position(|t| t.dir == item.dir) {
            Some(i) => i,
            None => {
                tasks.push(Grouped {
                    dir: item.dir.clone(),
                    wanted: HashSet::new(),
                    listing: Arc::clone(&item.explorer),
                });
                tasks.len() - 1
            }
        };
        tasks[slot].wanted.extend(item.group.iter().map(String::as_str));
    }
    tasks
        .into_iter()
        .map(|t| ExplorerTask {
            dir: t.dir,
            names: t.listing.iter().filter(|n| t.wanted.contains(n.as_str())).cloned().collect(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn write(dir: &Path, name: &str, size: usize) {
        fs::write(dir.join(name), vec![b'x'; size]).unwrap();
    }

    fn scan_all(dir: &Path) -> SpaceScan {
        SpaceScan {
            dirs: vec![dir.to_path_buf()],
            include_dirs: true,
            include_video: true,
            include_raw: true,
            include_image: true,
            start_stem: String::new(),
        }
    }

    // ---- hạn mức ----

    #[test]
    fn limit_defaults_and_arithmetic() {
        assert_eq!(parse_limit("", ""), Ok((14.8 * 1073741824.0) as u64));
        assert_eq!(parse_limit("10", "2.5"), Ok((7.5 * 1073741824.0) as u64));
        assert_eq!(parse_limit(" 1 ", "0"), Ok(1073741824));
        assert_eq!(parse_limit("1e1", ""), Ok(10 * 1073741824));
        assert_eq!(parse_limit("2_0", ""), Ok(20 * 1073741824));
    }

    #[test]
    fn limit_errors_follow_python_order() {
        for (limit, minus) in [
            ("abc", ""),
            ("", "x"),
            ("14,8", ""),
            ("nan", ""),
            ("inf", ""),
            ("5", "5"),
            ("5", "6"),
            (" ", ""),
            ("0", ""),
        ] {
            assert_eq!(parse_limit(limit, minus), Err(LimitError::Invalid), "{limit:?} - {minus:?}");
        }
        // dưới 1 byte -> int() ra 0 -> "Invalid value!"
        assert_eq!(parse_limit("0.0000000001", ""), Err(LimitError::Invalid));
        assert_eq!(parse_limit("2048", ""), Ok(2048 * 1073741824));
        assert_eq!(parse_limit("2048.01", ""), Err(LimitError::TooLarge));
        assert_eq!(parse_limit("1e200", ""), Err(LimitError::TooLarge));
        // float * 2^30 tràn thành inf -> int() ném OverflowError -> "Invalid value!"
        assert_eq!(parse_limit("1e300", ""), Err(LimitError::Invalid));
        // trừ một số lớn hơn: kết quả âm
        assert_eq!(parse_limit("3000", "2999"), Ok(1073741824));
    }

    #[test]
    fn start_stem_drops_extension() {
        assert_eq!(start_stem_of(" C1643.ARW "), "C1643");
        assert_eq!(start_stem_of("C1643"), "C1643");
        assert_eq!(start_stem_of(""), "");
        assert_eq!(start_stem_of("   "), "");
    }

    // ---- quét ----

    #[test]
    fn groups_sidecars_with_their_main_file() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        write(d, "C1642.MOV", 1000);
        write(d, "C1642M01.XML", 10); // hậu tố M01 của máy quay
        write(d, "C1642.MOV.xml", 20); // tên + đuôi gốc
        write(d, "C1642.xmp", 30); // cùng tên gốc
        write(d, "C16420.xml", 40); // KHÔNG phải của C1642
        write(d, "C1643.MOV", 500);

        let pool =
            scan_pool(&SpaceScan { include_dirs: false, include_raw: false, include_image: false, ..scan_all(d) });
        assert_eq!(pool.len(), 2);
        let first = &pool[0];
        assert_eq!(first.name, "C1642.MOV");
        assert_eq!(first.size, 1000 + 10 + 20 + 30);
        assert_eq!(first.group[0], "C1642.MOV");
        let mut sidecars = first.group[1..].to_vec();
        sidecars.sort();
        assert_eq!(sidecars, ["C1642.MOV.xml", "C1642.xmp", "C1642M01.XML"]);
        assert_eq!(pool[1].name, "C1643.MOV");
        assert_eq!(pool[1].group, ["C1643.MOV"]);
        assert_eq!(pool[1].size, 500);
    }

    #[test]
    fn folders_come_first_and_sizes_are_recursive() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        fs::create_dir_all(d.join("Album/sub")).unwrap();
        write(&d.join("Album"), "a.bin", 100);
        write(&d.join("Album/sub"), "b.bin", 200);
        write(d, "clip.mp4", 50);
        fs::create_dir_all(d.join("Empty")).unwrap();

        let pool = scan_pool(&SpaceScan { include_raw: false, include_image: false, ..scan_all(d) });
        let names: Vec<_> = pool.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Album", "clip.mp4"], "thư mục rỗng (0 byte) bị bỏ");
        assert_eq!(pool[0].size, 300);
        assert_eq!(pool[0].explorer.as_slice(), ["Album", "Empty", "clip.mp4"]);
    }

    #[test]
    fn type_filters_and_start_file_apply() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        for n in ["a1.ARW", "a2.ARW", "a10.ARW", "b.mp4", "c.jpg", "d.png", "e.txt"] {
            write(d, n, 10);
        }
        let only_raw = SpaceScan { include_dirs: false, include_video: false, include_image: false, ..scan_all(d) };
        let names = |p: Vec<PoolItem>| p.into_iter().map(|i| i.name).collect::<Vec<_>>();
        assert_eq!(names(scan_pool(&only_raw)), ["a1.ARW", "a2.ARW", "a10.ARW"]);

        let from_a2 = SpaceScan { start_stem: "a2".into(), ..only_raw.clone() };
        assert_eq!(names(scan_pool(&from_a2)), ["a2.ARW", "a10.ARW"], "so sánh tự nhiên: a10 đứng sau a2");

        let images = SpaceScan { include_raw: false, include_dirs: false, include_video: false, ..scan_all(d) };
        assert_eq!(names(scan_pool(&images)), ["c.jpg", "d.png"]);
        let video = SpaceScan { include_raw: false, include_dirs: false, include_image: false, ..scan_all(d) };
        assert_eq!(names(scan_pool(&video)), ["b.mp4"]);
    }

    #[test]
    fn zero_byte_files_and_missing_dirs_are_skipped() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "empty.ARW", 0);
        write(dir.path(), "full.ARW", 5);
        let mut scan = scan_all(dir.path());
        scan.dirs.insert(0, dir.path().join("không-có"));
        let pool = scan_pool(&scan);
        assert_eq!(pool.len(), 1);
        assert_eq!(pool[0].name, "full.ARW");
    }

    #[test]
    fn resolve_dirs_keeps_existing_and_normalizes() {
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("sub");
        fs::create_dir(&sub).unwrap();
        let texts = vec![
            format!("{}/./sub/../sub", dir.path().display()),
            String::new(),
            format!("{}/missing", dir.path().display()),
        ];
        assert_eq!(resolve_dirs(&texts), vec![sub]);
    }

    // ---- chọn ----

    fn item(name: &str, size: u64) -> PoolItem {
        PoolItem {
            dir: PathBuf::from("/d"),
            name: name.into(),
            size,
            group: vec![name.into()],
            explorer: Arc::new(vec![name.into()]),
        }
    }

    fn names(pool: &[PoolItem], sel: &Selection) -> Vec<String> {
        sel.picked.iter().map(|&i| pool[i].name.clone()).collect()
    }

    #[test]
    fn sequential_stops_at_first_that_does_not_fit() {
        let pool = vec![item("a", 4 * MIB), item("b", 5 * MIB), item("c", MIB)];
        let sel = select(&pool, 7 * MIB, true).unwrap();
        // b không vừa -> dừng, dù c còn vừa
        assert_eq!(names(&pool, &sel), ["a"]);
        assert_eq!(sel.total, 4 * MIB);
    }

    #[test]
    fn knapsack_packs_tighter_than_sequential() {
        // Kết quả khớp bản Python chạy tay: Lần lượt dừng ở b (6+5 > 9), Tổ hợp chọn a+c (6+3) cho đầy 9 MiB.
        let pool = vec![item("a", 6 * MIB), item("b", 5 * MIB), item("c", 3 * MIB), item("d", 4 * MIB)];
        let limit = 9 * MIB;
        let seq = select(&pool, limit, true).unwrap();
        assert_eq!(names(&pool, &seq), ["a"]);
        assert_eq!(seq.total, 6 * MIB);
        let knap = select(&pool, limit, false).unwrap();
        assert_eq!(names(&pool, &knap), ["a", "c"]);
        assert_eq!(knap.total, 9 * MIB);
    }

    #[test]
    fn sequential_takes_every_prefix_that_fits() {
        let pool = vec![item("a", 4 * MIB), item("b", 5 * MIB), item("c", 3 * MIB)];
        let sel = select(&pool, 9 * MIB, true).unwrap();
        assert_eq!(names(&pool, &sel), ["a", "b"]);
        assert_eq!(sel.total, 9 * MIB);
    }

    /// Đối chiếu với kết quả của NGUYÊN VĂN thuật toán Python (`tests/data/gen_space_vectors.py` sinh ra file này):
    /// cùng danh sách chỉ số theo đúng thứ tự và cùng tổng, kể cả khi các tổ hợp hòa nhau.
    #[test]
    fn matches_python_reference_vectors() {
        let cases: Vec<serde_json::Value> =
            serde_json::from_str(include_str!("../../tests/data/space_vectors.json")).unwrap();
        assert!(cases.len() >= 300);
        let mut knapsack_cases = 0;
        for (n, case) in cases.iter().enumerate() {
            let sizes: Vec<u64> = case["sizes"].as_array().unwrap().iter().map(|v| v.as_u64().unwrap()).collect();
            let limit = case["limit"].as_u64().unwrap();
            let sequential = case["sequential"].as_bool().unwrap();
            let want: Vec<usize> =
                case["picked"].as_array().unwrap().iter().map(|v| v.as_u64().unwrap() as usize).collect();
            let pool: Vec<PoolItem> = sizes.iter().enumerate().map(|(i, &size)| item(&format!("f{i}"), size)).collect();
            let got = select(&pool, limit, sequential).unwrap();
            assert_eq!(got.picked, want, "ca #{n}: sizes={sizes:?} limit={limit} sequential={sequential}");
            assert_eq!(got.total, case["total"].as_u64().unwrap(), "ca #{n}");
            knapsack_cases += usize::from(!sequential);
        }
        assert!(knapsack_cases > 200);
    }

    #[test]
    fn knapsack_tie_breaking_and_order_match_python() {
        // Đối chiếu từng bước với bản Python (chạy tay): trọng lượng (MiB) 3,4,2,5 và sức chứa 7.
        // dp cuối: dp[7]=7 đạt đầu tiên nhờ {3,4}; các tổ hợp {2,5} hòa nên giữ {3,4} (so sánh `>` chặt).
        let pool = vec![item("w3", 3 * MIB), item("w4", 4 * MIB), item("w2", 2 * MIB), item("w5", 5 * MIB)];
        let sel = select(&pool, 7 * MIB, false).unwrap();
        assert_eq!(names(&pool, &sel), ["w3", "w4"]);
        assert_eq!(sel.total, 7 * MIB);
    }

    #[test]
    fn knapsack_rounds_weights_up_then_greedy_fills_by_size() {
        // Nửa MiB làm tròn lên thành 1 MiB nên bảng DP coi mỗi mục là 1: capacity 2 chỉ nhận 2 mục.
        let half = MIB / 2;
        let pool = vec![item("x", half), item("y", half), item("z", half)];
        let sel = select(&pool, 2 * MIB, false).unwrap();
        // DP chọn x,y (2 MiB trọng lượng); phần nhét thêm: z còn vừa theo byte (1.5 MiB <= 2 MiB) nên được thêm.
        assert_eq!(names(&pool, &sel), ["x", "y", "z"]);
        assert_eq!(sel.total, 3 * half);
    }

    #[test]
    fn knapsack_greedy_fill_goes_largest_first() {
        // Hạn mức 10 MiB, các mục 6, 3.5 (->4), 1.2 (->2), 0.9 (->1) MiB.
        let pool = vec![
            item("six", 6 * MIB),
            item("mid", MIB * 7 / 2),
            item("small", MIB * 6 / 5),
            item("tiny", MIB * 9 / 10),
        ];
        let sel = select(&pool, 10 * MIB, false).unwrap();
        assert!(sel.total <= 10 * MIB);
        assert!(sel.picked.contains(&0), "mục 6 MiB phải được chọn");
        let unique: HashSet<_> = sel.picked.iter().collect();
        assert_eq!(unique.len(), sel.picked.len(), "không chọn trùng");
    }

    #[test]
    fn nothing_fits_in_a_tiny_limit() {
        let pool = vec![item("a", 10 * MIB)];
        assert_eq!(select(&pool, 5 * MIB, false).unwrap().picked, Vec::<usize>::new());
        assert_eq!(select(&pool, 5 * MIB, true).unwrap().picked, Vec::<usize>::new());
        // hạn mức dưới 1 MiB: capacity 0, vẫn nhét được mục nhỏ nhờ bước cuối
        let small = vec![item("s", 1000)];
        assert_eq!(select(&small, 2000, false).unwrap().picked, vec![0]);
    }

    #[test]
    fn huge_tables_are_refused_not_attempted() {
        // 100.000 mục x hạn mức 2TB: bảng ~ 26 GB.
        let pool: Vec<PoolItem> = (0..100_000).map(|i| item(&format!("f{i}"), MIB)).collect();
        assert_eq!(select(&pool, 2048 * 1024 * MIB, false), Err(SelectError::TooBig));
        // Cùng kết luận khi kiểm tra trước (để không trừ phí rồi mới báo lỗi) và chế độ Lần lượt không bị ảnh hưởng.
        assert_eq!(check_select(&pool, 2048 * 1024 * MIB, false), Err(SelectError::TooBig));
        assert_eq!(check_select(&pool, 2048 * 1024 * MIB, true), Ok(()));
        assert_eq!(check_select(&pool[..10], 2048 * 1024 * MIB, false), Ok(()));
    }

    #[test]
    fn explorer_tasks_group_by_dir_and_follow_listing_order() {
        let listing =
            Arc::new(vec!["Album".to_string(), "a.arw".to_string(), "a.xmp".to_string(), "b.arw".to_string()]);
        let mk = |name: &str, group: &[&str]| PoolItem {
            dir: PathBuf::from("/d1"),
            name: name.into(),
            size: 1,
            group: group.iter().map(|s| s.to_string()).collect(),
            explorer: Arc::clone(&listing),
        };
        let other = PoolItem { dir: PathBuf::from("/d2"), ..mk("z.arw", &["z.arw"]) };
        let tasks = explorer_tasks(&[mk("b.arw", &["b.arw"]), mk("a.arw", &["a.arw", "a.xmp"]), other]);
        assert_eq!(tasks.len(), 2);
        assert_eq!(tasks[0].dir, PathBuf::from("/d1"));
        assert_eq!(tasks[0].names, ["a.arw", "a.xmp", "b.arw"]);
        assert_eq!(tasks[1].dir, PathBuf::from("/d2"));
    }

    #[test]
    fn gb_text_has_four_decimals() {
        assert_eq!(format_gb(0), "0.0000 GB");
        assert_eq!(format_gb(1073741824), "1.0000 GB");
        assert_eq!(format_gb(1610612736), "1.5000 GB");
    }
}
