//! Biểu tượng của ứng dụng: `assets/PeaTools.ico` nhúng thẳng vào chương trình, dùng cho cửa sổ và khay hệ thống.
//!
//! Biểu tượng của chính file `.exe` (Explorer, thanh tác vụ, Alt+Tab) do `build.rs` nhúng thành tài nguyên Windows
//! từ cùng file `.ico` này; module này chỉ lo phần vẽ lúc chạy (`egui::IconData`, `tray_icon::Icon`).

use image::{ImageFormat, imageops::FilterType};

/// File biểu tượng nhiều cỡ (16, 24, 32, 48, 64, 128, 256 px; mỗi khung hình là một ảnh PNG).
const ICO: &[u8] = include_bytes!("../../assets/PeaTools.ico");

const PNG_SIGNATURE: [u8; 8] = *b"\x89PNG\r\n\x1a\n";

/// Các khung hình PNG của file `.ico`: (cạnh ảnh, dữ liệu PNG), theo thứ tự trong file. Khung hình kiểu BMP (không có
/// trong file hiện tại) bị bỏ qua.
fn frames() -> Vec<(u32, &'static [u8])> {
    let u16_at = |at: usize| ICO.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as usize);
    let u32_at = |at: usize| ICO.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    let mut frames = Vec::new();
    for index in 0..u16_at(4).unwrap_or(0) {
        let entry = 6 + 16 * index;
        let (Some(&width), Some(len), Some(offset)) = (ICO.get(entry), u32_at(entry + 8), u32_at(entry + 12)) else {
            break;
        };
        let Some(data) = ICO.get(offset..offset.saturating_add(len)) else { continue };
        if data.starts_with(&PNG_SIGNATURE) {
            // Cột rộng trong thư mục ICO chỉ có một byte: 0 nghĩa là 256.
            frames.push((if width == 0 { 256 } else { u32::from(width) }, data));
        }
    }
    frames
}

/// `size`×`size` điểm ảnh RGBA (alpha không nhân trước), như `egui::IconData` và `tray_icon::Icon` yêu cầu.
///
/// Lấy khung hình nhỏ nhất không nhỏ hơn `size` (thu nhỏ đẹp hơn phóng to), hoặc khung lớn nhất nếu không có; chỉ co giãn
/// khi không có khung đúng cỡ. Các cỡ dùng thật (32, 64) đều có sẵn nên không bị co giãn.
pub fn rgba(size: u32) -> Vec<u8> {
    let frames = frames();
    let frame = frames
        .iter()
        .filter(|(side, _)| *side >= size)
        .min_by_key(|(side, _)| *side)
        .or_else(|| frames.iter().max_by_key(|(side, _)| *side));
    let decoded = frame.and_then(|(_, png)| image::load_from_memory_with_format(png, ImageFormat::Png).ok());
    let Some(image) = decoded else {
        return vec![0; (size * size * 4) as usize]; // file nhúng hỏng (đã có test): ảnh trong suốt còn hơn là dừng chương trình
    };
    let image = image.into_rgba8();
    if image.width() == size && image.height() == size {
        return image.into_raw();
    }
    image::imageops::resize(&image, size, size, FilterType::Lanczos3).into_raw()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(buf: &[u8], size: u32, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * size + x) * 4) as usize;
        [buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]
    }

    #[test]
    fn the_embedded_ico_has_every_size_windows_asks_for() {
        let sides: Vec<u32> = frames().iter().map(|(side, _)| *side).collect();
        assert_eq!(sides, [16, 24, 32, 48, 64, 128, 256]);
    }

    #[test]
    fn exact_sizes_are_the_frames_themselves() {
        for (side, png) in frames() {
            let expected = image::load_from_memory_with_format(png, ImageFormat::Png).unwrap().into_rgba8().into_raw();
            assert_eq!(rgba(side), expected, "cỡ {side} phải đúng khung hình gốc, không co giãn");
        }
    }

    #[test]
    fn other_sizes_are_scaled_from_the_nearest_larger_frame() {
        for size in [20, 40, 96, 512] {
            let buf = rgba(size);
            assert_eq!(buf.len(), (size * size * 4) as usize, "cỡ {size}");
            assert!(buf.chunks_exact(4).any(|px| px[3] > 0), "cỡ {size} không được trong suốt hoàn toàn");
        }
    }

    #[test]
    fn the_icon_is_drawn_not_blank() {
        let buf = rgba(32);
        let opaque = buf.chunks_exact(4).filter(|px| px[3] == 255).count();
        assert!(opaque > 32 * 32 / 4, "biểu tượng phải có nhiều điểm đặc: {opaque}/1024");
        // Có nhiều hơn một màu (không phải một khối phẳng).
        let first = pixel(&buf, 32, 16, 16);
        assert!(buf.chunks_exact(4).any(|px| px[3] == 255 && px[..3] != first[..3]));
    }
}
