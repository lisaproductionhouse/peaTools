//! Nhịp bố cục dùng chung của vùng nội dung (mật độ gọn, vừa cả laptop màn hình thấp).
//!
//! Khung nội dung (`screen_view`) và mọi màn hình trong `views/` lấy khoảng cách từ đây thay vì
//! tự đặt `p_6` / `gap_5`, nên muốn chỉnh mật độ toàn ứng dụng chỉ cần sửa một chỗ.
//! Khoảng cách bên trong từng widget (thẻ, khối thực thi…) vẫn do chính widget đó quyết định.

use gpui_kit::*;

/// Lề quanh vùng nội dung (trước đây `p_6` = 24px).
pub const CONTENT_PADDING: Pixels = px(16.);

/// Bề rộng tối đa của cột nội dung trên màn hình rộng.
pub const CONTENT_MAX_WIDTH: Pixels = px(1120.);

/// Khoảng cách giữa tiêu đề màn hình và thân màn hình (trước đây `gap_5` = 20px).
pub const HEADER_GAP: Pixels = px(16.);

/// Khoảng cách giữa các khối trong một màn hình: thẻ, khối thực thi, kết quả
/// (trước đây `gap_5` = 20px).
pub const SECTION_GAP: Pixels = px(12.);

/// Chiều cao tối đa của khung danh sách có cuộn (nhật ký, file rác, kết quả…) để danh sách dài
/// không đẩy khối thực thi ra khỏi màn hình thấp (trước đây 340/360px).
pub const LIST_MAX_HEIGHT: Pixels = px(300.);
