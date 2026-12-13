//! Kích thước và vị trí cửa sổ lúc mở.
//!
//! Cửa sổ mặc định 1120×740 cao hơn vùng làm việc của màn hình 1366×768 (chỉ còn chừng 728 px sau thanh tác vụ, chưa kể
//! thanh tiêu đề) và của màn hình Full HD thu phóng 150% (720 điểm logic, còn chừng 693), nên mở ra là thanh tác vụ che
//! mất phần dưới (nút chạy, ô log). Ở đây tính kích thước vừa với vùng làm việc của màn hình chính rồi đặt cửa sổ ở
//! giữa vùng đó. Không hỏi được vùng làm việc (ngoài Windows) thì giữ kích thước mặc định và để hệ điều hành đặt chỗ.

use crate::platform::WorkArea;

/// Kích thước mặc định của phần nội dung (điểm logic).
pub const DEFAULT_SIZE: [f32; 2] = [1120.0, 740.0];
/// Nhỏ nhất mà giao diện còn bố trí được; cũng là mức sàn của phép "vừa màn hình".
pub const MIN_SIZE: [f32; 2] = [900.0, 620.0];

/// Phần cửa sổ do hệ điều hành thêm quanh vùng nội dung: ngang chừng 16 (hai viền), dọc chừng 40 (thanh tiêu đề ≈ 31 và
/// viền dưới). Ước lượng dư một chút để cửa sổ không bao giờ chạm thanh tác vụ.
const FRAME: [f32; 2] = [16.0, 40.0];
/// Khoảng hở tối thiểu giữa cửa sổ và mép vùng làm việc.
const MARGIN: f32 = 12.0;

/// Kích thước nội dung và vị trí của cửa sổ lúc mở.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geometry {
    /// Kích thước phần nội dung (điểm logic).
    pub inner_size: [f32; 2],
    /// Góc trên-trái của cả cửa sổ (gồm thanh tiêu đề); `None` thì để hệ điều hành chọn.
    pub position: Option<[f32; 2]>,
}

/// Kích thước vừa vùng làm việc (trừ viền và khoảng hở) nhưng không vượt mặc định và không nhỏ hơn mức tối thiểu của
/// giao diện: màn hình còn bé hơn nữa thì cửa sổ vẫn dùng được và người dùng tự phóng to. Vị trí là giữa vùng làm việc,
/// góc trên-trái không bao giờ ra ngoài vùng đó nên thanh tiêu đề luôn kéo được.
pub fn initial_geometry(work: Option<WorkArea>) -> Geometry {
    let Some(work) = work else {
        return Geometry { inner_size: DEFAULT_SIZE, position: None };
    };
    let fit = |axis: usize, available: f32| {
        DEFAULT_SIZE[axis].min(available - FRAME[axis] - 2.0 * MARGIN).max(MIN_SIZE[axis]).round()
    };
    let inner_size = [fit(0, work.width), fit(1, work.height)];
    let center = |origin: f32, available: f32, outer: f32| (origin + (available - outer) / 2.0).max(origin).round();
    let position =
        [center(work.x, work.width, inner_size[0] + FRAME[0]), center(work.y, work.height, inner_size[1] + FRAME[1])];
    Geometry { inner_size, position: Some(position) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(x: f32, y: f32, width: f32, height: f32) -> Option<WorkArea> {
        Some(WorkArea { x, y, width, height })
    }

    #[test]
    fn unknown_work_area_keeps_default_size_and_lets_the_system_place_it() {
        assert_eq!(initial_geometry(None), Geometry { inner_size: DEFAULT_SIZE, position: None });
    }

    #[test]
    fn big_screens_keep_the_default_size_and_center_the_window() {
        // Full HD 100%, thanh tác vụ 40 px: còn 1920×1040.
        let g = initial_geometry(area(0.0, 0.0, 1920.0, 1040.0));
        assert_eq!(g.inner_size, DEFAULT_SIZE);
        // Cửa sổ ngoài = 1136×780: lề ngang (1920-1136)/2, lề dọc (1040-780)/2.
        assert_eq!(g.position, Some([392.0, 130.0]));
    }

    #[test]
    fn short_laptop_screens_shrink_the_height_only() {
        // 1366×768 100%: vùng làm việc 1366×728.
        let g = initial_geometry(area(0.0, 0.0, 1366.0, 728.0));
        assert_eq!(g.inner_size, [1120.0, 664.0]);
        assert_eq!(g.position, Some([115.0, 12.0]));
        // Full HD thu phóng 150%: 1280×720 điểm logic, thanh tác vụ ≈ 27 điểm.
        let g = initial_geometry(area(0.0, 0.0, 1280.0, 693.0));
        assert_eq!(g.inner_size, [1120.0, 629.0]);
        assert_eq!(g.position, Some([72.0, 12.0]));
    }

    #[test]
    fn narrow_screens_shrink_the_width_but_never_below_the_minimum() {
        let g = initial_geometry(area(0.0, 0.0, 1000.0, 900.0));
        assert_eq!(g.inner_size, [960.0, 740.0]);
        // Bé hơn cả mức tối thiểu: giữ mức tối thiểu và neo vào góc vùng làm việc.
        let g = initial_geometry(area(0.0, 0.0, 800.0, 500.0));
        assert_eq!(g.inner_size, MIN_SIZE);
        assert_eq!(g.position, Some([0.0, 0.0]));
    }

    #[test]
    fn position_follows_the_work_area_origin() {
        // Thanh tác vụ ở trên (40 px) và bên trái (60 px).
        let g = initial_geometry(area(60.0, 40.0, 1860.0, 1040.0));
        let [x, y] = g.position.unwrap();
        assert!(x >= 60.0 && y >= 40.0);
        assert_eq!(g.inner_size, DEFAULT_SIZE);
        assert_eq!((x, y), (60.0 + 362.0, 40.0 + 130.0));
    }

    #[test]
    fn the_window_always_fits_when_the_screen_is_big_enough_for_the_minimum() {
        for width in (900..=2600).step_by(37).map(|v| v as f32) {
            for height in (660..=1500).step_by(23).map(|v| v as f32) {
                let g = initial_geometry(area(10.0, 20.0, width + FRAME[0], height));
                let [x, y] = g.position.unwrap();
                let (w, h) = (g.inner_size[0] + FRAME[0], g.inner_size[1] + FRAME[1]);
                assert!(g.inner_size[0] >= MIN_SIZE[0] && g.inner_size[1] >= MIN_SIZE[1]);
                assert!(g.inner_size[0] <= DEFAULT_SIZE[0] && g.inner_size[1] <= DEFAULT_SIZE[1]);
                assert!(x >= 10.0 && y >= 20.0, "{width}x{height}");
                assert!(x + w <= 10.0 + width + FRAME[0] + 0.5, "{width}x{height}: rộng");
                assert!(y + h <= 20.0 + height + 0.5, "{width}x{height}: cao");
            }
        }
    }
}
