//! Màn hình Dung lượng: chọn file/folder vừa hạn mức dung lượng.
//! Quét và chọn đều dùng logic thật của `peamark_core::tools::space`.

use std::path::PathBuf;

use peamark_core::tools::space;

use super::ALL_RAW_EXTENSIONS;

/// 1 GB = 1024³ byte (giống cách Windows Explorer hiển thị).
pub const GB: u64 = 1024 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CapacityKind {
    #[default]
    Folder,
    Video,
    Photo,
}

impl CapacityKind {
    pub const ALL: [CapacityKind; 3] = [
        CapacityKind::Folder,
        CapacityKind::Video,
        CapacityKind::Photo,
    ];

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|kind| *kind == self).unwrap_or(0)
    }

    /// Đuôi mặc định khi ô "loại file" để trống (Folder không dùng đuôi).
    pub fn default_extensions(self) -> Vec<String> {
        let list: Vec<&str> = match self {
            CapacityKind::Folder => Vec::new(),
            CapacityKind::Video => vec!["mp4", "mov", "mkv", "avi", "mxf"],
            CapacityKind::Photo => ALL_RAW_EXTENSIONS
                .iter()
                .copied()
                .chain(["jpg", "jpeg", "png", "tif", "tiff", "heic"])
                .collect(),
        };
        list.into_iter().map(String::from).collect()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CapacityMode {
    /// Lần lượt từ trên xuống cho tới khi hết chỗ (mặc định).
    #[default]
    Sequential,
    /// Nhét đầy nhất: tìm tổ hợp gần hạn mức nhất.
    Combination,
}

impl CapacityMode {
    /// Thứ tự hiện trên công tắc.
    pub const ALL: [CapacityMode; 2] = [CapacityMode::Sequential, CapacityMode::Combination];

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|mode| *mode == self).unwrap_or(0)
    }
}

/// Một mục (folder hoặc file) kèm dung lượng.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SizedItem {
    pub name: String,
    pub path: PathBuf,
    pub size: u64,
}

/// Kết quả chọn: chỉ số các mục được chọn (tăng dần) và tổng dung lượng.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CapacityPlan {
    pub selected: Vec<usize>,
    pub total: u64,
    /// `false` nếu có điều kiện "Từ" nhưng không còn mục nào từ đó trở đi (chế độ Lần lượt).
    pub start_found: bool,
    /// Quá nhiều mục so với hạn mức để tính tổ hợp.
    pub too_big: bool,
}

/// Chọn các mục để dùng nhiều dung lượng nhất mà không vượt `limit` (byte), theo thuật toán của bản cũ.
/// `from` chỉ dùng ở chế độ Lần lượt: bỏ qua mọi mục đứng trước nó theo thứ tự tên của Explorer.
pub fn plan(items: &[SizedItem], mode: CapacityMode, limit: u64, from: &str) -> CapacityPlan {
    let sequential = mode == CapacityMode::Sequential;
    let start = if sequential {
        space::start_stem_of(from)
    } else {
        String::new()
    };
    let candidates: Vec<usize> = (0..items.len())
        .filter(|&i| items[i].size > 0 && !space::is_before_start(&items[i].name, &start))
        .collect();
    let start_found = start.is_empty() || !candidates.is_empty();
    let sizes: Vec<u64> = candidates.iter().map(|&i| items[i].size).collect();

    match space::select_sizes(&sizes, limit, sequential) {
        Ok(selection) => {
            let mut selected: Vec<usize> =
                selection.picked.iter().map(|&i| candidates[i]).collect();
            selected.sort_unstable();
            CapacityPlan {
                selected,
                total: selection.total,
                start_found,
                too_big: false,
            }
        }
        Err(space::SelectError::TooBig) => CapacityPlan {
            start_found,
            too_big: true,
            ..CapacityPlan::default()
        },
    }
}

/// Hạn mức còn lại: "Giới hạn" trừ "Đã dùng" (GB), đúng công thức và trần 2 TB của bản cũ.
pub fn parse_limit(limit: &str, used: &str) -> Option<u64> {
    let limit = limit.trim().replace(',', ".");
    if limit.is_empty() {
        return None;
    }
    space::parse_limit(&limit, &used.trim().replace(',', ".")).ok()
}

/// Đọc hạn mức nhập bằng GB (chấp nhận dấu phẩy thập phân) → byte. `None` nếu không hợp lệ.
pub fn parse_gb(text: &str) -> Option<u64> {
    let value: f64 = text.trim().replace(',', ".").parse().ok()?;
    (value.is_finite() && value > 0.0 && value <= space::MAX_LIMIT_GB)
        .then_some((value * GB as f64) as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items(sizes: &[u64]) -> Vec<SizedItem> {
        sizes
            .iter()
            .enumerate()
            .map(|(index, &size)| SizedItem {
                name: format!("item{index}"),
                path: PathBuf::from(format!("item{index}")),
                size,
            })
            .collect()
    }

    const MB: u64 = 1024 * 1024;

    #[test]
    fn used_space_is_subtracted_from_the_limit() {
        assert_eq!(parse_limit("32", ""), Some(32 * GB));
        assert_eq!(parse_limit("32", "2"), Some(30 * GB));
        assert_eq!(parse_limit("32", "40"), None);
        assert_eq!(parse_limit("", "1"), None);
    }

    #[test]
    fn sequential_is_first_and_default() {
        assert_eq!(CapacityMode::default(), CapacityMode::Sequential);
        assert_eq!(CapacityMode::ALL[0], CapacityMode::Sequential);
    }

    #[test]
    fn combination_fills_better_than_sequential() {
        let data = items(&[6 * MB, 5 * MB, 4 * MB]);
        let combo = plan(&data, CapacityMode::Combination, 9 * MB, "");
        assert_eq!(combo.total, 9 * MB);
        assert_eq!(combo.selected, vec![1, 2]);

        let sequential = plan(&data, CapacityMode::Sequential, 9 * MB, "");
        assert_eq!(sequential.total, 6 * MB);
        assert_eq!(sequential.selected, vec![0]);
    }

    #[test]
    fn combination_reaches_exact_total_when_possible() {
        let data = items(&[7 * MB, 3 * MB, 5 * MB, 2 * MB, 8 * MB]);
        let combo = plan(&data, CapacityMode::Combination, 15 * MB, "");
        assert_eq!(combo.total, 15 * MB);
    }

    #[test]
    fn oversize_and_empty_items_are_ignored() {
        let data = items(&[100 * MB, 0, 4 * MB]);
        let combo = plan(&data, CapacityMode::Combination, 10 * MB, "");
        assert_eq!(combo.selected, vec![2]);
        assert_eq!(
            plan(&[], CapacityMode::Combination, 10 * MB, "").selected,
            Vec::<usize>::new()
        );
    }

    #[test]
    fn sequential_skips_items_before_the_start_name() {
        let data = items(&[4, 4, 4, 4]);
        let from_two = plan(&data, CapacityMode::Sequential, 8, "ITEM2");
        assert_eq!(from_two.selected, vec![2, 3]);
        assert!(from_two.start_found);

        // Không cần khớp đúng tên: bắt đầu từ mục đầu tiên đứng sau theo thứ tự tên.
        let between = plan(&data, CapacityMode::Sequential, 8, "item1b");
        assert_eq!(between.selected, vec![2, 3]);

        let missing = plan(&data, CapacityMode::Sequential, 8, "nope");
        assert!(!missing.start_found);
        assert!(missing.selected.is_empty());
    }

    #[test]
    fn large_scale_never_exceeds_the_limit() {
        // 64 GB, 120 mục kích thước "lộn xộn": bảng DP bị quy đổi đơn vị nhưng tổng vẫn ≤ hạn mức.
        let limit = 64 * GB;
        let sizes: Vec<u64> = (1..=120u64)
            .map(|n| (n * 7_919 % 4_000 + 150) * 1024 * 1024)
            .collect();
        let result = plan(&items(&sizes), CapacityMode::Combination, limit, "");
        assert!(result.total <= limit);
        assert!(
            result.total > limit - GB,
            "nên lấp gần đầy: {}",
            result.total
        );
        let recount: u64 = result.selected.iter().map(|&i| sizes[i]).sum();
        assert_eq!(recount, result.total);
    }

    #[test]
    fn parses_gb_input() {
        assert_eq!(parse_gb("32"), Some(32 * GB));
        assert_eq!(parse_gb("0,5"), Some(GB / 2));
        for bad in ["", "0", "-1", "abc"] {
            assert_eq!(parse_gb(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn photo_defaults_include_raw_and_jpeg() {
        let photo = CapacityKind::Photo.default_extensions();
        assert!(photo.contains(&"arw".to_owned()) && photo.contains(&"jpg".to_owned()));
        assert!(CapacityKind::Folder.default_extensions().is_empty());
    }
}
