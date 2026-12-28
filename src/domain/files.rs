//! Màn hình Files: lọc & sao chép / di chuyển file RAW.

use std::path::{Path, PathBuf};

/// Nếu file trùng tên ở thư mục đích.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ConflictPolicy {
    Overwrite,
    #[default]
    Skip,
    /// Giữ cả hai (đổi tên bản mới).
    Rename,
}

impl ConflictPolicy {
    pub const ALL: [ConflictPolicy; 3] = [
        ConflictPolicy::Overwrite,
        ConflictPolicy::Skip,
        ConflictPolicy::Rename,
    ];

    pub fn index(self) -> usize {
        Self::ALL
            .iter()
            .position(|policy| *policy == self)
            .unwrap_or(0)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TransferMode {
    #[default]
    Copy,
    Move,
}

impl TransferMode {
    pub const ALL: [TransferMode; 2] = [TransferMode::Copy, TransferMode::Move];

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|mode| *mode == self).unwrap_or(0)
    }
}

/// Danh sách lọc: một file `.txt` (mỗi dòng một tên) hoặc một thư mục mẫu (vd. `Selects` JPEG của khách).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FilterSource {
    TextFile(PathBuf),
    Folder(PathBuf),
}

impl FilterSource {
    /// Phân loại một đường dẫn người dùng chọn / thả vào; `None` nếu không hợp lệ.
    pub fn classify(path: &Path, is_dir: bool) -> Option<Self> {
        if is_dir {
            return Some(FilterSource::Folder(path.to_path_buf()));
        }
        let is_txt = path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("txt"));
        is_txt.then(|| FilterSource::TextFile(path.to_path_buf()))
    }

    pub fn path(&self) -> &Path {
        match self {
            FilterSource::TextFile(path) | FilterSource::Folder(path) => path,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogStatus {
    Copied,
    Moved,
    Overwritten,
    Renamed,
    Skipped,
    Failed,
    /// Tên có trong danh sách lọc nhưng thư mục nguồn không có file nào khớp.
    Missing,
    /// Đã chuyển đổi (Preset, C1 → XMP, NLE).
    Converted,
    /// Đã chuyển nhưng không đọc được timecode nên dùng mặc định.
    DefaultTc,
    /// Bù trừ không làm preset thay đổi (không trừ phí).
    Unchanged,
    /// Lô dừng giữa chừng (huỷ / không trừ được phí) trước khi tới file này.
    NotRun,
}

/// Một dòng trong "Nhật ký / Danh sách file kết quả".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogEntry {
    pub status: LogStatus,
    pub name: String,
    /// Đường dẫn đích, tên mới (khi đổi tên) hoặc lý do lỗi.
    pub detail: String,
    pub size: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_txt_files_and_folders_only() {
        assert_eq!(
            FilterSource::classify(Path::new("list.TXT"), false),
            Some(FilterSource::TextFile(PathBuf::from("list.TXT")))
        );
        assert_eq!(
            FilterSource::classify(Path::new("Selects"), true),
            Some(FilterSource::Folder(PathBuf::from("Selects")))
        );
        assert_eq!(FilterSource::classify(Path::new("photo.jpg"), false), None);
    }

    #[test]
    fn defaults_are_the_safe_options() {
        assert_eq!(ConflictPolicy::default(), ConflictPolicy::Skip);
        assert_eq!(TransferMode::default(), TransferMode::Copy);
    }
}
