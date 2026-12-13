//! Các công cụ xử lý file của bản Python (tab Dung lượng, Dọn dẹp, Lọc file, LR → C1, C1 → XMP), tách khỏi giao diện.
//!
//! Mọi hàm ở đây chạy đồng bộ trên hệ thống file thật và KHÔNG gọi server: việc trừ phí và ghi log nằm ở `service`
//! (giao diện gọi từ luồng nền). Thứ tự duyệt thư mục giữ đúng như Python (`os.scandir`/`os.walk`/`os.listdir` đều
//! trả theo thứ tự của hệ thống file, nên ở đây cũng không tự sắp xếp, trừ chỗ Python có `sorted`).

pub mod c1sync;
pub mod clean;
pub mod convert;
pub mod filter;
pub mod nle;
pub mod pathutil;
pub mod preset;
pub mod pytext;
pub mod space;
pub mod text;
pub mod transfer;

/// `VIDEO_EXTS` của `PeaTools.py`.
pub const VIDEO_EXTS: &[&str] = &[".mp4", ".mkv", ".avi", ".mov", ".wmv", ".flv", ".mpeg", ".mpg", ".mxf"];
/// `RAW_EXT_LIST`.
pub const RAW_EXTS: &[&str] = &[".cr2", ".nef", ".arw", ".orf", ".dng", ".raf", ".cr3", ".rw2"];
/// `JPG_EXT_LIST`.
pub const JPG_EXTS: &[&str] = &[".jpg", ".jpeg", ".avif", ".webp"];
/// `PNG_EXT_LIST`.
pub const PNG_EXTS: &[&str] = &[".png", ".tiff", ".tif", ".psd"];
/// `SIDECAR_EXTS`.
pub const SIDECAR_EXTS: &[&str] = &[".xml", ".xmp", ".edl", ".thm", ".acr"];
/// `DEFAULT_C1_FOLDERS`. Giữ nguyên "To_Delete" có chữ hoa như bản Python: nơi dùng so với tên đã hạ chữ thường nên
/// thư mục To_Delete thực tế KHÔNG bị loại (xem `filter::auto_scan_requests`).
pub const DEFAULT_C1_FOLDERS: &[&str] = &["capture", "selects", "output", "trash", "To_Delete"];

/// Tên thư mục tạm của nút "Dời vào To_Delete".
pub const TO_DELETE_DIR: &str = "To_Delete";

/// `ext in SET` với `ext` đã là chữ thường kèm dấu chấm.
pub fn has_ext(set: &[&str], ext: &str) -> bool {
    set.contains(&ext)
}

/// Mọi đuôi ảnh (`JPG_EXT_LIST | PNG_EXT_LIST`).
pub fn is_image_ext(ext: &str) -> bool {
    has_ext(JPG_EXTS, ext) || has_ext(PNG_EXTS, ext)
}
