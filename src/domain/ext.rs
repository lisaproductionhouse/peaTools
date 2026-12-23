//! Đuôi file: danh sách RAW có sẵn và cách đọc ô "Đuôi khác".

/// Các đuôi RAW phổ biến hiện thành nút chọn nhanh (chữ thường, không có dấu chấm); đuôi
/// khác nhập ở ô "đuôi khác".
pub const RAW_EXTENSIONS: [&str; 6] = ["arw", "cr2", "cr3", "nef", "raf", "dng"];

/// Toàn bộ đuôi RAW thường gặp (kể cả loại ít dùng) — làm đuôi mặc định khi quét dung lượng ảnh.
pub const ALL_RAW_EXTENSIONS: [&str; 10] = [
    "arw", "cr2", "cr3", "nef", "raf", "dng", "orf", "rw2", "pef", "srw",
];

/// `"jpg, .PNG; *.mp4  mov"` → `["jpg", "png", "mp4", "mov"]`.
/// Chấp nhận dấu phẩy / chấm phẩy / khoảng trắng, bỏ dấu chấm và `*` đầu, bỏ trùng, bỏ ký tự lạ.
pub fn parse_extensions(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for token in text.split(|c: char| c == ',' || c == ';' || c.is_whitespace()) {
        let ext = token
            .trim()
            .trim_start_matches('*')
            .trim_start_matches('.')
            .to_ascii_lowercase();
        let valid = !ext.is_empty() && ext.chars().all(|c| c.is_ascii_alphanumeric());
        if valid && !out.contains(&ext) {
            out.push(ext);
        }
    }
    out
}

/// Gộp các đuôi đã tích với đuôi tự nhập; giữ thứ tự, bỏ trùng.
pub fn merge_extensions(selected: &[&str], custom: &str) -> Vec<String> {
    let mut out: Vec<String> = selected
        .iter()
        .map(|ext| ext.to_ascii_lowercase())
        .collect();
    for ext in parse_extensions(custom) {
        if !out.contains(&ext) {
            out.push(ext);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_mixed_separators_dots_and_case() {
        assert_eq!(
            parse_extensions("jpg, .PNG; *.mp4  mov"),
            ["jpg", "png", "mp4", "mov"]
        );
    }

    #[test]
    fn ignores_duplicates_and_garbage() {
        assert_eq!(parse_extensions("jpg,JPG, ,.,a-b, x_y, ok"), ["jpg", "ok"]);
        assert!(parse_extensions("   ").is_empty());
    }

    #[test]
    fn merge_keeps_selected_first_and_deduplicates() {
        assert_eq!(
            merge_extensions(&["arw", "cr3"], "cr3, jpg"),
            ["arw", "cr3", "jpg"]
        );
        assert_eq!(merge_extensions(&[], "pdf"), ["pdf"]);
    }
}
