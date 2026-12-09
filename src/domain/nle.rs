//! Dữ liệu cho màn hình NLE Convert.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NleFormat {
    CapCut,
    Fcp7Premiere,
}

impl NleFormat {
    /// Danh sách định dạng hiện có (dữ liệu mock — thêm vào đây khi bộ chuyển đổi thật hỗ trợ thêm).
    pub const ALL: [NleFormat; 2] = [NleFormat::CapCut, NleFormat::Fcp7Premiere];

    pub const fn label(self) -> &'static str {
        match self {
            NleFormat::CapCut => "CapCut",
            NleFormat::Fcp7Premiere => "FCP7/Premiere (XML)",
        }
    }

    pub fn index(self) -> usize {
        Self::ALL
            .iter()
            .position(|format| *format == self)
            .unwrap_or(0)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FrameFormat {
    #[default]
    Ndf,
    Df,
}

impl FrameFormat {
    pub const ALL: [FrameFormat; 2] = [FrameFormat::Ndf, FrameFormat::Df];

    pub const fn label(self) -> &'static str {
        match self {
            FrameFormat::Ndf => "NDF",
            FrameFormat::Df => "DF",
        }
    }

    pub fn index(self) -> usize {
        Self::ALL
            .iter()
            .position(|format| *format == self)
            .unwrap_or(0)
    }
}

/// Tốc độ khung hình hay gặp để chọn nhanh.
pub const COMMON_FPS: [&str; 8] = ["23.976", "24", "25", "29.97", "30", "50", "59.94", "60"];

/// Đọc FPS người dùng nhập: số trong khoảng 1–240 (chấp nhận cả dấu phẩy thập phân).
pub fn parse_fps(text: &str) -> Option<f64> {
    let value: f64 = text.trim().replace(',', ".").parse().ok()?;
    (value.is_finite() && (1.0..=240.0).contains(&value)).then_some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_common_and_fractional_rates() {
        assert_eq!(parse_fps("30"), Some(30.0));
        assert_eq!(parse_fps(" 29.97 "), Some(29.97));
        assert_eq!(parse_fps("23,976"), Some(23.976));
    }

    #[test]
    fn rejects_empty_text_and_out_of_range_rates() {
        for text in ["", "abc", "0", "0.5", "241", "-30"] {
            assert_eq!(parse_fps(text), None, "{text:?}");
        }
    }

    #[test]
    fn every_quick_pick_is_a_valid_rate() {
        assert!(COMMON_FPS.iter().all(|text| parse_fps(text).is_some()));
    }
}
