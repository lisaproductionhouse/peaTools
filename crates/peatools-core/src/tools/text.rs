//! Các mẫu regex của `PeaTools.py` (module `re`), gom một chỗ để các công cụ dùng chung.
//!
//! Crate `regex` hiểu `\d` và `\s` theo Unicode như `re` của Python với chuỗi `str`, và `$` chỉ khớp ở cuối chuỗi
//! (Python còn khớp trước dấu xuống dòng cuối, không có trong tên file).

use std::sync::LazyLock;

use regex::Regex;

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("mẫu regex cố định phải hợp lệ")
}

/// Hậu tố của bản sao: " (1)", " - Copy (2)", " copy 3", "_copy". Số sau `_` / `-` KHÔNG tính, để số máy ảnh
/// như `DSC_0001` giữ nguyên.
static DUP_SUFFIX: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?i)(?:\s*\(\d+\)|[\s_]*-\s*copy(?:\s*\(\d+\))?|[\s_]+copy(?:\s*\d+)?)$"));
/// `[ms]\d+$`: hậu tố M01/S01 của sidecar máy quay (C1642M01.XML).
static CAM_SUFFIX: LazyLock<Regex> = LazyLock::new(|| re(r"[ms]\d+$"));
/// `re.split(r'[,\s]+', ...)`.
static EXT_SEPARATOR: LazyLock<Regex> = LazyLock::new(|| re(r"[,\s]+"));

/// Tên (không đuôi) có hậu tố bản sao (hoặc dấu cách thừa ở cuối) không?
pub fn has_dup_suffix(stem: &str) -> bool {
    strip_dup_suffix(stem) != stem
}

/// Bỏ mọi hậu tố bản sao ở cuối (kể cả lặp: "IMG (1) - Copy" → "IMG") cùng dấu cách thừa. Bỏ hết thì giữ
/// nguyên tên.
pub fn strip_dup_suffix(stem: &str) -> String {
    let mut current = stem.trim_end();
    while let Some(found) = DUP_SUFFIX.find(current) {
        current = current[..found.start()].trim_end();
    }
    if current.is_empty() { stem.to_owned() } else { current.to_owned() }
}

/// `re.sub(r'[ms]\d+$', '', stem)`.
pub fn strip_camera_suffix(stem: &str) -> String {
    CAM_SUFFIX.replace(stem, "").into_owned()
}

/// Các đuôi file người dùng nhập tay ("jpg, .PNG tif"): `re.split(r'[,\s]+', raw.strip())`, bỏ phần rỗng, thêm dấu
/// chấm nếu thiếu và viết hoa. `raw` rỗng (sau `strip()`) thì không có đuôi nào.
pub fn parse_custom_exts(raw: &str) -> Vec<String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Vec::new();
    }
    EXT_SEPARATOR
        .split(raw)
        .filter(|part| !part.is_empty())
        .map(|part| if part.starts_with('.') { part.to_uppercase() } else { format!(".{part}").to_uppercase() })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duplicate_suffixes() {
        for (stem, clean) in [
            ("IMG (1)", "IMG"),
            ("IMG(3)", "IMG"),
            ("IMG - Copy", "IMG"),
            ("IMG - Copy (2)", "IMG"),
            ("IMG copy", "IMG"),
            ("IMG copy 2", "IMG"),
            ("IMG_copy", "IMG"),
            ("IMG_001 (1) - Copy", "IMG_001"),
        ] {
            assert!(has_dup_suffix(stem), "{stem}");
            assert_eq!(strip_dup_suffix(stem), clean, "{stem}");
        }
        // Số máy ảnh, tên có chữ "copy" ở giữa hay tên chỉ có "(1)" thì giữ nguyên.
        for stem in ["DSC_0001", "IMG-2", "A_1", "copy", "photocopy", "(1)", "IMG (a)"] {
            assert!(!has_dup_suffix(stem), "{stem}");
            assert_eq!(strip_dup_suffix(stem), stem);
        }
    }

    /// Hai hệ quả của mẫu `([_\-]\d+|\(\d+\)|\scopy)$` trong bản Python, được giữ nguyên (đã báo người dùng):
    /// - "(3)" không kèm dấu cách đứng trước nên "IMG_001 (3)" bỏ hậu tố thành "IMG_001 " (còn thừa một dấu cách);
    /// - số đứng sau dấu gạch dưới/gạch ngang cũng là hậu tố, nên tên máy ảnh "IMG_001", "DSC_0001" bị coi là có hậu tố.
    #[test]
    fn camera_suffix() {
        assert_eq!(strip_camera_suffix("c1642m01"), "c1642");
        assert_eq!(strip_camera_suffix("c1642s12"), "c1642");
        assert_eq!(strip_camera_suffix("c1642"), "c1642");
        assert_eq!(strip_camera_suffix("m01"), "");
        assert_eq!(strip_camera_suffix("c1642m"), "c1642m");
        assert_eq!(strip_camera_suffix("ms12"), "m");
    }

    #[test]
    fn custom_extensions() {
        assert_eq!(parse_custom_exts("jpg, .png  tif"), [".JPG", ".PNG", ".TIF"]);
        assert_eq!(parse_custom_exts("  "), Vec::<String>::new());
        assert_eq!(parse_custom_exts(",,.cr3,"), [".CR3"]);
        assert_eq!(parse_custom_exts(".mp4"), [".MP4"]);
    }
}
