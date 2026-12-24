//! Màn hình Dung lượng: chọn các file / thư mục vừa hạn mức. Quét và thuật toán chọn lấy từ lõi (`peatools-core`).

use std::path::PathBuf;

use peatools_core::tools::pathutil::{compare_logical, splitext};
use peatools_core::tools::space;

/// Loại cần tính, tick được nhiều loại cùng lúc.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CapacityKind {
    Folder,
    Video,
    Raw,
    Image,
}

impl CapacityKind {
    pub const ALL: [CapacityKind; 4] = [
        CapacityKind::Folder,
        CapacityKind::Video,
        CapacityKind::Raw,
        CapacityKind::Image,
    ];

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|kind| *kind == self).unwrap_or(0)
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

/// Một mục (folder hoặc file) kèm dung lượng (file chính tính cả sidecar).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SizedItem {
    pub name: String,
    pub path: PathBuf,
    pub size: u64,
    /// Sidecar đi kèm, được chọn cùng trong Explorer.
    pub extra: Vec<PathBuf>,
}

/// Kết quả chọn: chỉ số các mục được chọn (tăng dần) và tổng dung lượng.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CapacityPlan {
    pub selected: Vec<usize>,
    pub total: u64,
    /// `false` nếu có điều kiện "Bắt đầu từ" mà không còn mục nào từ tên đó trở đi.
    pub start_found: bool,
    /// Tổ hợp quá lớn để tính (rất nhiều file và hạn mức rất lớn).
    pub too_big: bool,
}

/// Chọn các mục để dùng nhiều dung lượng nhất mà không vượt `limit` (byte).
///
/// `from` ("Bắt đầu từ"): bỏ mọi mục có tên (không đuôi) đứng trước tên này theo thứ tự của Explorer.
pub fn plan(items: &[SizedItem], mode: CapacityMode, limit: u64, from: &str) -> CapacityPlan {
    let start = space::start_stem_of(from);
    let candidates: Vec<usize> = (0..items.len())
        .filter(|&i| {
            start.is_empty() || compare_logical(splitext(&items[i].name).0, &start).is_ge()
        })
        .collect();
    if candidates.is_empty() && !items.is_empty() {
        return CapacityPlan::default();
    }
    let sizes: Vec<u64> = candidates.iter().map(|&i| items[i].size).collect();
    match space::select_sizes(&sizes, limit, mode == CapacityMode::Sequential) {
        Ok(selection) => {
            let mut selected: Vec<usize> =
                selection.picked.iter().map(|&k| candidates[k]).collect();
            selected.sort_unstable();
            CapacityPlan {
                selected,
                total: selection.total,
                start_found: true,
                too_big: false,
            }
        }
        Err(space::SelectError::TooBig) => CapacityPlan {
            start_found: true,
            too_big: true,
            ..CapacityPlan::default()
        },
    }
}

/// Vì sao hạn mức không dùng được.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LimitError {
    Invalid,
    TooLarge,
}

/// Hạn mức thực = "Giới hạn" − "Dùng" (GB, chấp nhận dấu phẩy thập phân) → byte.
pub fn effective_limit(limit: &str, used: &str) -> Result<u64, LimitError> {
    let limit = limit.trim().replace(',', ".");
    if limit.is_empty() {
        return Err(LimitError::Invalid);
    }
    space::parse_limit(&limit, &used.trim().replace(',', ".")).map_err(|e| match e {
        space::LimitError::TooLarge => LimitError::TooLarge,
        space::LimitError::Invalid => LimitError::Invalid,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items(names_sizes: &[(&str, u64)]) -> Vec<SizedItem> {
        names_sizes
            .iter()
            .map(|&(name, size)| SizedItem {
                name: name.into(),
                path: PathBuf::from(name),
                size,
                extra: Vec::new(),
            })
            .collect()
    }

    /// 1 GB = 1024³ byte (giống cách Windows Explorer hiển thị).
    const GB: u64 = 1024 * MB;
    const MB: u64 = 1024 * 1024;

    #[test]
    fn combination_fills_better_than_sequential() {
        let data = items(&[("a", 6 * MB), ("b", 5 * MB), ("c", 4 * MB)]);
        let combo = plan(&data, CapacityMode::Combination, 9 * MB, "");
        assert_eq!((combo.total, combo.selected), (9 * MB, vec![1, 2]));
        let sequential = plan(&data, CapacityMode::Sequential, 9 * MB, "");
        assert_eq!((sequential.total, sequential.selected), (6 * MB, vec![0]));
    }

    #[test]
    fn start_from_skips_names_ordered_before_it() {
        // Thứ tự Explorer: 2 đứng trước 10.
        let data = items(&[("IMG_2.ARW", MB), ("IMG_10.ARW", MB), ("IMG_11.ARW", MB)]);
        for mode in CapacityMode::ALL {
            let result = plan(&data, mode, 10 * MB, "IMG_10.arw");
            assert_eq!(result.selected, vec![1, 2], "{mode:?}");
            assert!(result.start_found);
        }
        let none = plan(&data, CapacityMode::Sequential, 10 * MB, "IMG_99");
        assert!(!none.start_found && none.selected.is_empty());
    }

    #[test]
    fn limit_is_total_minus_used() {
        assert_eq!(effective_limit("32", "0"), Ok(32 * GB));
        assert_eq!(effective_limit("32", "0,5"), Ok(32 * GB - GB / 2));
        assert_eq!(effective_limit("8", ""), Ok(8 * GB));
        assert_eq!(effective_limit("", "0"), Err(LimitError::Invalid));
        assert_eq!(effective_limit("4", "4"), Err(LimitError::Invalid));
        assert_eq!(effective_limit("4096", "0"), Err(LimitError::TooLarge));
        assert_eq!(effective_limit("abc", "0"), Err(LimitError::Invalid));
    }
}
