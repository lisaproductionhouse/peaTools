//! Màn hình Dung lượng: chọn tổ hợp file/folder gần hạn mức dung lượng nhất.
//! Thuật toán chọn là logic thật (có test); bước quét ra danh sách + kích thước là mock.

use std::path::PathBuf;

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
    /// Lần lượt từ trên xuống cho tới khi hết chỗ.
    #[default]
    Sequential,
    /// Nhét đầy nhất: tìm tổ hợp gần hạn mức nhất.
    Combination,
}

impl CapacityMode {
    /// Thứ tự hiện trên công tắc chọn thuật toán.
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
    /// `false` nếu có điều kiện "Từ" nhưng không tìm thấy mục nào khớp (chế độ Lần lượt).
    pub start_found: bool,
}

/// Chọn các mục để dùng nhiều dung lượng nhất mà không vượt `limit` (byte).
/// `from` chỉ dùng ở chế độ Lần lượt: bắt đầu từ mục đầu tiên có tên chứa `from`.
pub fn plan(items: &[SizedItem], mode: CapacityMode, limit: u64, from: &str) -> CapacityPlan {
    match mode {
        CapacityMode::Combination => plan_combination(items, limit),
        CapacityMode::Sequential => plan_sequential(items, limit, from),
    }
}

fn plan_sequential(items: &[SizedItem], limit: u64, from: &str) -> CapacityPlan {
    let from = from.trim().to_lowercase();
    let start = if from.is_empty() {
        Some(0)
    } else {
        items
            .iter()
            .position(|item| item.name.to_lowercase().contains(&from))
    };
    let Some(start) = start else {
        return CapacityPlan {
            selected: Vec::new(),
            total: 0,
            start_found: false,
        };
    };

    let mut selected = Vec::new();
    let mut total = 0u64;
    for (index, item) in items.iter().enumerate().skip(start) {
        if total + item.size > limit {
            break; // lần lượt: gặp mục không vừa thì dừng
        }
        total += item.size;
        selected.push(index);
    }
    CapacityPlan {
        selected,
        total,
        start_found: true,
    }
}

/// Quy hoạch động (0/1 knapsack) trên bảng ≤ ~20.000 ô nên chạy nhanh kể cả hàng nghìn mục.
fn plan_combination(items: &[SizedItem], limit: u64) -> CapacityPlan {
    const MAX_CELLS: u64 = 20_000;
    let unit = (limit / MAX_CELLS).max(1); // số byte mỗi ô
    let cap = usize::try_from(limit / unit).unwrap_or(0);

    // Làm tròn LÊN trọng số để tổng thực tế không bao giờ vượt hạn mức.
    let weights: Vec<Option<usize>> = items
        .iter()
        .map(|item| {
            let weight = usize::try_from(item.size.div_ceil(unit)).ok()?;
            (item.size > 0 && weight <= cap).then_some(weight)
        })
        .collect();

    let mut reachable = vec![false; cap + 1];
    let mut first_item = vec![0usize; cap + 1]; // mục đầu tiên chạm tới tổng s
    reachable[0] = true;
    for (index, weight) in weights.iter().enumerate() {
        let Some(weight) = *weight else { continue };
        for sum in (weight..=cap).rev() {
            if !reachable[sum] && reachable[sum - weight] {
                reachable[sum] = true;
                first_item[sum] = index;
            }
        }
    }

    let mut sum = (0..=cap).rev().find(|&s| reachable[s]).unwrap_or(0);
    let mut selected = Vec::new();
    while sum > 0 {
        let index = first_item[sum];
        let Some(weight) = weights[index] else { break };
        selected.push(index);
        sum -= weight;
    }
    selected.sort_unstable();

    let total = selected.iter().map(|&index| items[index].size).sum();
    CapacityPlan {
        selected,
        total,
        start_found: true,
    }
}

/// Đọc hạn mức nhập bằng GB (chấp nhận dấu phẩy thập phân) → byte. `None` nếu không hợp lệ.
pub fn parse_gb(text: &str) -> Option<u64> {
    let value: f64 = text.trim().replace(',', ".").parse().ok()?;
    (value.is_finite() && value > 0.0 && value <= 100_000.0).then_some((value * GB as f64) as u64)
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

    #[test]
    fn combination_fills_better_than_sequential() {
        let data = items(&[6, 5, 4]);
        let combo = plan(&data, CapacityMode::Combination, 9, "");
        assert_eq!(combo.total, 9);
        assert_eq!(combo.selected, vec![1, 2]);

        let sequential = plan(&data, CapacityMode::Sequential, 9, "");
        assert_eq!(sequential.total, 6);
        assert_eq!(sequential.selected, vec![0]);
    }

    #[test]
    fn combination_reaches_exact_total_when_possible() {
        let combo = plan(&items(&[7, 3, 5, 2, 8]), CapacityMode::Combination, 15, "");
        assert_eq!(combo.total, 15);
    }

    #[test]
    fn oversize_and_empty_items_are_ignored() {
        let combo = plan(&items(&[100, 0, 4]), CapacityMode::Combination, 10, "");
        assert_eq!(combo.selected, vec![2]);
        assert_eq!(
            plan(&[], CapacityMode::Combination, 10, "").selected,
            Vec::<usize>::new()
        );
    }

    #[test]
    fn sequential_can_start_from_a_named_item() {
        let data = items(&[4, 4, 4, 4]);
        let from_two = plan(&data, CapacityMode::Sequential, 8, "ITEM2");
        assert_eq!(from_two.selected, vec![2, 3]);
        assert!(from_two.start_found);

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
