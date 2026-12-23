//! Màn hình Dọn dẹp: loại file rác và hành động dọn.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum JunkKind {
    /// File sidecar (.xmp, .cos...) mà ảnh gốc đi kèm không còn.
    #[default]
    OrphanSidecar,
    /// Ảnh không phải RAW nằm lẫn trong thư mục dự án.
    NonRaw,
    /// Ảnh trùng nội dung.
    Duplicate,
}

impl JunkKind {
    pub const ALL: [JunkKind; 3] = [
        JunkKind::OrphanSidecar,
        JunkKind::NonRaw,
        JunkKind::Duplicate,
    ];

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|kind| *kind == self).unwrap_or(0)
    }
}

/// Một file rác tìm thấy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JunkItem {
    /// Đường dẫn tương đối so với thư mục dự án.
    pub path: String,
    pub size: u64,
    /// Với ảnh trùng: bản gốc được giữ lại.
    pub duplicate_of: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CleanAction {
    /// Dời vào thư mục `TO_DELETE` (có thể khôi phục).
    MoveToDelete,
    /// Xóa hẳn khỏi ổ đĩa.
    DeletePermanently,
}
