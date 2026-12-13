//! Các mẫu regex của `PeaTools.py` (module `re`), gom một chỗ để các công cụ dùng chung.
//!
//! Crate `regex` hiểu `\d` và `\s` theo Unicode như `re` của Python với chuỗi `str`, và `$` chỉ khớp ở cuối chuỗi
//! (Python còn khớp trước dấu xuống dòng cuối, không có trong tên file).

use std::sync::LazyLock;

use regex::Regex;

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("mẫu regex cố định phải hợp lệ")
}

/// `dup_pattern`: hậu tố của file trùng ("_1", "-2", "(3)", " copy").
static DUP_SUFFIX: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)([_\-]\d+|\(\d+\)|\scopy)$"));
/// `[ms]\d+$`: hậu tố M01/S01 của sidecar máy quay (C1642M01.XML).
static CAM_SUFFIX: LazyLock<Regex> = LazyLock::new(|| re(r"[ms]\d+$"));
/// Hậu tố bị bỏ khi lấy tên gốc từ file khách gửi ("_12", "_edit", "_final", "_retouch", "_v2").
static CLIENT_SUFFIX: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)_(\d{1,2}|edit|final|retouch|v\d)$"));
/// Từ khoá trong file TXT: chuỗi chữ-số-gạch có chứa ít nhất một chữ số.
static TXT_TOKEN: LazyLock<Regex> = LazyLock::new(|| re(r"[a-zA-Z0-9_-]*\d+[a-zA-Z0-9_-]*"));
static DIGITS: LazyLock<Regex> = LazyLock::new(|| re(r"\d+"));
/// `re.split(r'[,\s]+', ...)`.
static EXT_SEPARATOR: LazyLock<Regex> = LazyLock::new(|| re(r"[,\s]+"));

/// `dup_pattern.search(stem)`: tên (không đuôi) có đuôi kiểu bản sao không?
pub fn has_dup_suffix(stem: &str) -> bool {
    DUP_SUFFIX.is_match(stem)
}

/// `dup_pattern.sub('', stem)`.
pub fn strip_dup_suffix(stem: &str) -> String {
    DUP_SUFFIX.replace(stem, "").into_owned()
}

/// `re.sub(r'[ms]\d+$', '', stem)`.
pub fn strip_camera_suffix(stem: &str) -> String {
    CAM_SUFFIX.replace(stem, "").into_owned()
}

/// `_extract_base_stem`: tên không đuôi, viết thường, bỏ hậu tố "_12", "_edit"...
pub fn extract_base_stem(fname: &str) -> String {
    let stem = super::pathutil::stem_lower(fname);
    CLIENT_SUFFIX.replace(&stem, "").into_owned()
}

/// `re.findall(r'[a-zA-Z0-9_-]*\d+[a-zA-Z0-9_-]*', text)`. Ký tự xuống dòng không nằm trong lớp ký tự nên tìm trên cả
/// văn bản cho kết quả y hệt tìm từng dòng sau `splitlines()`.
pub fn txt_tokens(text: &str) -> Vec<String> {
    TXT_TOKEN.find_iter(text).map(|m| m.as_str().to_string()).collect()
}

/// `re.findall(r'\d+', s)`.
pub fn digit_runs(s: &str) -> Vec<&str> {
    DIGITS.find_iter(s).map(|m| m.as_str()).collect()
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
        for stem in ["IMG_001_1", "IMG_001-2", "IMG_001 (3)", "IMG_001(3)", "IMG_001 copy", "IMG_001 COPY", "a_12"] {
            assert!(has_dup_suffix(stem), "{stem}");
        }
        for stem in ["IMG", "IMG_001_x", "IMG_001 (a)", "copy", "IMG_001 copy2", "IMG_1_2x", "IMG_001x"] {
            assert!(!has_dup_suffix(stem), "{stem}");
        }
        assert_eq!(strip_dup_suffix("IMG_001_1"), "IMG_001");
        assert_eq!(strip_dup_suffix("IMG_001 copy"), "IMG_001", "\\scopy gồm cả dấu cách đứng trước");
        assert_eq!(strip_dup_suffix("IMG_001(3)"), "IMG_001");
        // chỉ bỏ MỘT hậu tố, như `re.sub` với mẫu neo cuối chuỗi
        assert_eq!(strip_dup_suffix("a_1_2"), "a_1");
        assert_eq!(strip_dup_suffix("IMG"), "IMG");
        // "foo  copy" (2 dấu cách) chỉ mất một dấu cách + "copy"
        assert_eq!(strip_dup_suffix("foo  copy"), "foo ");
    }

    /// Hai hệ quả của mẫu `([_\-]\d+|\(\d+\)|\scopy)$` trong bản Python, được giữ nguyên (đã báo người dùng):
    /// - "(3)" không kèm dấu cách đứng trước nên "IMG_001 (3)" bỏ hậu tố thành "IMG_001 " (còn thừa một dấu cách);
    /// - số đứng sau dấu gạch dưới/gạch ngang cũng là hậu tố, nên tên máy ảnh "IMG_001", "DSC_0001" bị coi là có hậu tố.
    #[test]
    fn duplicate_pattern_quirks_of_the_original_are_kept() {
        assert_eq!(strip_dup_suffix("IMG_001 (3)"), "IMG_001 ");
        for stem in ["IMG_001", "DSC_0001", "A-1"] {
            assert!(has_dup_suffix(stem), "{stem}");
        }
        assert_eq!(strip_dup_suffix("IMG_001"), "IMG");
        assert_eq!(strip_dup_suffix("DSC_0001"), "DSC");
    }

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
    fn client_base_stem() {
        assert_eq!(extract_base_stem("DSC00034_12.JPG"), "dsc00034");
        assert_eq!(extract_base_stem("DSC00034_Edit.jpg"), "dsc00034");
        assert_eq!(extract_base_stem("DSC00034_FINAL.png"), "dsc00034");
        assert_eq!(extract_base_stem("DSC00034_retouch.png"), "dsc00034");
        assert_eq!(extract_base_stem("DSC00034_v2.png"), "dsc00034");
        assert_eq!(extract_base_stem("DSC00034.jpg"), "dsc00034");
        // 3 chữ số không phải hậu tố, và chỉ bỏ một lần
        assert_eq!(extract_base_stem("DSC00034_123.jpg"), "dsc00034_123");
        assert_eq!(extract_base_stem("x_edit_1.jpg"), "x_edit");
    }

    #[test]
    fn txt_tokens_find_names_with_digits() {
        let text = "Khách chọn: DSC00034, MNM-00035 và 36.\r\nabc\n_x9_ ok";
        assert_eq!(txt_tokens(text), ["DSC00034", "MNM-00035", "36", "_x9_"]);
        assert!(txt_tokens("không có số").is_empty());
        // token chứa chữ số Unicode vẫn được tính (như `\d` của Python)
        assert_eq!(txt_tokens("ab٣cd"), ["ab٣cd"]);
    }

    #[test]
    fn digit_runs_pick_all() {
        assert_eq!(digit_runs("dsc00034_12"), ["00034", "12"]);
        assert!(digit_runs("abc").is_empty());
    }

    #[test]
    fn custom_extensions() {
        assert_eq!(parse_custom_exts("jpg, .png  tif"), [".JPG", ".PNG", ".TIF"]);
        assert_eq!(parse_custom_exts("  "), Vec::<String>::new());
        assert_eq!(parse_custom_exts(",,.cr3,"), [".CR3"]);
        assert_eq!(parse_custom_exts(".mp4"), [".MP4"]);
    }
}
