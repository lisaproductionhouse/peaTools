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
    /// Với "Xóa đuôi thừa": tên mới của bản được giữ, đổi sau khi dời / xóa bản trùng.
    pub rename_kept_to: Option<String>,
}

/// Đuôi có thể giữ lại ở chế độ ảnh non-RAW.
pub const KEEP_TYPES: [&str; 6] = ["DNG", "JPG", "PNG", "PSD", "TIFF", "WEBP"];

/// Tuỳ chọn của từng loại quét (mặc định như bản cũ, trừ `strip_suffix`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CleanOptions {
    /// Theo thứ tự `KEEP_TYPES`: đuôi được giữ, không tính là rác.
    pub keep: [bool; KEEP_TYPES.len()],
    /// Ảnh trùng: giữ bản sửa cuối; tắt thì giữ bản có tên "sạch" và ngắn nhất.
    pub keep_newest: bool,
    /// Ảnh trùng: bỏ hậu tố bản sao khỏi tên bản được giữ (quy tắc của bản cũ: `_1`, `-2`, `(3)`, ` copy`).
    /// Mặc định TẮT vì quy tắc này cắt cả số máy ảnh (`DSC_0001` → `DSC`).
    pub strip_suffix: bool,
}

impl Default for CleanOptions {
    fn default() -> Self {
        Self {
            keep: [false; KEEP_TYPES.len()],
            keep_newest: true,
            strip_suffix: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CleanAction {
    /// Dời vào thư mục `TO_DELETE` (có thể khôi phục).
    MoveToDelete,
    /// Xóa hẳn khỏi ổ đĩa.
    DeletePermanently,
}
