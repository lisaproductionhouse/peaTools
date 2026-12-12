//! Bố cục & mật độ dùng chung của ứng dụng, tính cho khung chuẩn 960×640.
//!
//! Mọi con số về khung cửa sổ, sidebar, lề và khoảng cách nằm ở đây để chỉnh mật độ toàn ứng dụng
//! tại một chỗ: cửa sổ (`main`), sidebar, khung nội dung (`screen_view`), thẻ, thanh hành động và
//! các màn hình trong `views/` đều lấy từ đây thay vì tự đặt `p_6` / `gap_5`.
//!
//! Cách tính cho 960×640:
//! - Chiều cao: 640 − thanh tiêu đề 34 = 606; trừ lề trên/dưới 2×12 còn 582 cho tiêu đề màn hình
//!   (52) + khoảng cách 12 + thân màn hình (≈ 518px gồm các thẻ và thanh hành động).
//! - Chiều rộng: sidebar 208 (≈ 22%) → vùng nội dung 752; trừ lề 2×12 → thẻ 728, lòng thẻ 702.
//! - Khoảng cách theo lưới 4px: 12 (lề ngoài, lề thẻ) > 8 (giữa các khối, trong thẻ).

use gpui_kit::*;

/// Kích thước cửa sổ khi mở; màn hình nhỏ hơn thì `Bounds::centered` tự thu cho vừa.
pub const WINDOW_DEFAULT: Size<Pixels> = size(px(960.), px(640.));

/// Kích thước nhỏ nhất khi kéo thu cửa sổ. Bố cục chỉ đảm bảo không cuộn từ `WINDOW_DEFAULT`
/// trở lên.
pub const WINDOW_MIN: Size<Pixels> = size(px(880.), px(560.));

/// Bề rộng sidebar khi mở rộng.
pub const SIDEBAR_WIDTH: Pixels = px(208.);

/// Lề quanh vùng nội dung.
pub const CONTENT_PADDING: Pixels = px(12.);

/// Bề rộng tối đa của cột nội dung trên màn hình rộng.
pub const CONTENT_MAX_WIDTH: Pixels = px(1120.);

/// Khoảng cách giữa tiêu đề màn hình và thân màn hình.
pub const HEADER_GAP: Pixels = px(12.);

/// Khoảng cách giữa các khối trong một màn hình: thẻ, khối thực thi, kết quả.
pub const SECTION_GAP: Pixels = px(8.);

/// Lề trong của thẻ.
pub const CARD_PADDING: Pixels = px(12.);

/// Khoảng cách giữa tiêu đề thẻ và các hàng nội dung, và giữa các hàng với nhau.
pub const CARD_GAP: Pixels = px(8.);

/// Lề trái/phải của thanh hành động ở cuối màn hình.
pub const BAR_PADDING_X: Pixels = px(12.);

/// Lề trên/dưới của thanh hành động (thấp hơn thẻ vì chỉ chứa một hàng nút).
pub const BAR_PADDING_Y: Pixels = px(8.);

/// Chiều cao tối đa của khung danh sách có cuộn (nhật ký, file rác, kết quả…) để danh sách dài
/// không đẩy khối thực thi ra khỏi khung hình 640px. Mỗi màn hình có thể tinh chỉnh riêng.
pub const LIST_MAX_HEIGHT: Pixels = px(240.);
