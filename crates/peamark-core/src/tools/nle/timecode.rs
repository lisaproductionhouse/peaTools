//! Timecode và fps của file media: đọc từ file sidecar XML của camera Sony (`C0001M01.XML`) hoặc hỏi `ffprobe`.
//!
//! Tương ứng `_decode_sony_bcd`, `parse_timecode_from_sidecar`, `find_sidecar_xmls_for_media`,
//! `parse_fps_from_sidecar`, `ffprobe_fps`, `resolve_timecode_for_path` và `resolve_media_meta` của `PeaTools.py`.
//!
//! # Nguồn timecode: hành vi THỰC TẾ của bản Python
//!
//! `resolve_timecode_for_path` thử lần lượt sidecar XML, đọc KLV trong file MP4 của Sony, rồi `ffprobe`. Nhưng hai
//! nhánh sau (`extract_timecode_from_mp4_sony_klv`, `ffprobe_timecode`) đều gọi `_normalize_tc`, một hàm KHÔNG được định
//! nghĩa ở đâu trong `PeaTools.py`. Lời gọi ném `NameError`, bị `except Exception` nuốt, nên hai nhánh đó luôn trả `None`.
//! Kết quả thực tế của bản Python là: timecode từ sidecar nếu có, không thì `01:00:00:00` ("default"). Bản Rust giữ
//! đúng kết quả đó và bỏ hẳn hai nhánh vô hiệu (kết quả giống hệt, chỉ khỏi đọc cả file video nhiều GB và khỏi mở
//! `ffprobe` vô ích cho mỗi file). `ffprobe` chỉ còn được dùng để lấy fps (`ffprobe_fps`), nhánh này chạy được.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use roxmltree::{Document, Node, ParsingOptions};
use serde_json::Value;

use crate::{
    pycompat,
    tools::{pathutil, pytext},
};

/// Timecode mặc định khi không đọc được từ file sidecar.
pub const DEFAULT_TIMECODE: &str = "01:00:00:00";

/// Đuôi file được coi là video (`is_video_ext`).
const VIDEO_EXTS: [&str; 12] =
    [".mp4", ".mov", ".mxf", ".mkv", ".avi", ".r3d", ".braw", ".m4v", ".mpg", ".mpeg", ".mts", ".m2ts"];

/// `is_video_ext`: đuôi (viết thường) nằm trong danh sách video.
pub fn is_video_ext(path: &str) -> bool {
    VIDEO_EXTS.contains(&pathutil::ext_lower(path).as_str())
}

/// `_decode_sony_bcd`: giá trị `value` của `<LtcChange>` (8 chữ số hex, thứ tự byte ngược) thành `HH:MM:SS:FF`.
///
/// Giữ nguyên phép tính của Python, kể cả khi có chữ số hex a-f: mỗi cặp là `chữ_số_đầu * 10 + chữ_số_sau`
/// (`0a` là 10, `ff` là 165 nên bị loại vì vượt giới hạn).
pub fn decode_sony_bcd(value: &str) -> Option<String> {
    if value.is_empty() {
        return None;
    }
    let lowered = value.trim().to_lowercase().replace("0x", "");
    let hex: Vec<u8> = lowered.bytes().filter(u8::is_ascii_hexdigit).collect();
    if hex.len() < 8 {
        return None;
    }
    let last8 = &hex[hex.len() - 8..];
    let nibble = |b: u8| (b as char).to_digit(16).unwrap_or(0);
    // Các byte đảo ngược: [b0 b1 b2 b3] -> b3 b2 b1 b0.
    let pair = |index: usize| nibble(last8[index * 2]) * 10 + nibble(last8[index * 2 + 1]);
    let (hh, mm, ss, ff) = (pair(3), pair(2), pair(1), pair(0));
    if hh < 100 && mm < 60 && ss < 60 && ff < 100 { Some(format!("{hh:02}:{mm:02}:{ss:02}:{ff:02}")) } else { None }
}

/// Phân tích XML như `ET.fromstring`: lỗi thì `None`. Cho phép DTD (Python cũng đọc được XML có `<!DOCTYPE>`); thư viện
/// vẫn chặn kiểu tấn công mở rộng thực thể.
pub(super) fn parse_xml(text: &str) -> Option<Document<'_>> {
    Document::parse_with_options(text, ParsingOptions { allow_dtd: true, ..ParsingOptions::default() }).ok()
}

/// Phần tử tên `name` thuộc đúng namespace `ns` (như đường dẫn `.//{ns}Tên` của ElementTree: phần tử gốc xác định
/// namespace, phần tử ở namespace khác hay không có namespace thì không khớp).
pub(super) fn is_named(node: Node<'_, '_>, ns: Option<&str>, name: &str) -> bool {
    node.is_element() && node.tag_name().name() == name && node.tag_name().namespace() == ns
}

/// Các phần tử cháu (không tính chính phần tử gốc) tên `name`, theo thứ tự trong tài liệu: `root.findall(".//{ns}name")`.
pub(super) fn descendants_named<'a, 'i>(
    root: Node<'a, 'i>,
    ns: Option<&'a str>,
    name: &'a str,
) -> impl Iterator<Item = Node<'a, 'i>> + 'a {
    root.descendants().skip(1).filter(move |node| is_named(*node, ns, name))
}

/// `parse_timecode_from_sidecar` trên nội dung đã đọc: timecode của `<LtcChange status="increment" value="...">` đầu tiên
/// giải mã được.
pub fn parse_timecode_text(text: &str) -> Option<String> {
    let doc = parse_xml(text)?;
    let root = doc.root_element();
    let ns = root.tag_name().namespace();
    for table in descendants_named(root, ns, "LtcChangeTable") {
        for change in table.children().filter(|node| is_named(*node, ns, "LtcChange")) {
            if change.attribute("status").unwrap_or("") != "increment" {
                continue;
            }
            let Some(value) = change.attribute("value").filter(|v| !v.is_empty()) else {
                continue;
            };
            if let Some(tc) = decode_sony_bcd(value) {
                return Some(tc);
            }
        }
    }
    None
}

/// `parse_timecode_from_sidecar(xml_path)`: đọc file (UTF-8, byte hỏng bị bỏ) rồi phân tích; mọi lỗi là `None`.
pub fn parse_timecode_file(path: &Path) -> Option<String> {
    parse_timecode_text(&pytext::read_text_ignore(path).ok()?)
}

/// Số đầu tiên trong chuỗi, theo mẫu `(\d+\.\d+|\d+)` của Python (chỉ chữ số ASCII).
fn first_number(text: &str) -> Option<f64> {
    let bytes = text.as_bytes();
    let start = bytes.iter().position(u8::is_ascii_digit)?;
    let mut end = start;
    while bytes.get(end).is_some_and(u8::is_ascii_digit) {
        end += 1;
    }
    if bytes.get(end) == Some(&b'.') {
        let mut frac_end = end + 1;
        while bytes.get(frac_end).is_some_and(u8::is_ascii_digit) {
            frac_end += 1;
        }
        // `\d+\.\d+` cần ít nhất một chữ số sau dấu chấm, nếu không thì chỉ lấy phần nguyên.
        if frac_end > end + 1 {
            end = frac_end;
        }
    }
    text[start..end].parse().ok()
}

/// `parse_fps_from_sidecar` trên nội dung đã đọc: `formatFps`/`captureFps` của `<VideoFrame>` đầu tiên có số, không có thì
/// `tcFps` của `<LtcChangeTable>` đầu tiên có thuộc tính này (giá trị không phải số là `None`, như `except: pass`).
pub fn parse_fps_text(text: &str) -> Option<f64> {
    let doc = parse_xml(text)?;
    let root = doc.root_element();
    let ns = root.tag_name().namespace();
    for frame in descendants_named(root, ns, "VideoFrame") {
        for key in ["formatFps", "captureFps"] {
            if let Some(value) = frame.attribute(key).filter(|v| !v.is_empty())
                && let Some(fps) = first_number(value)
            {
                return Some(fps);
            }
        }
    }
    for table in descendants_named(root, ns, "LtcChangeTable") {
        if let Some(value) = table.attribute("tcFps").filter(|v| !v.is_empty()) {
            return pycompat::py_float(value);
        }
    }
    None
}

/// `parse_fps_from_sidecar(xml_path)`.
pub fn parse_fps_file(path: &Path) -> Option<f64> {
    parse_fps_text(&pytext::read_text_ignore(path).ok()?)
}

// ---------------------------------------------------------------------------------------------------------------
// Tìm file sidecar
// ---------------------------------------------------------------------------------------------------------------

/// `glob.has_magic`: có ký tự đại diện `*`, `?`, `[` không.
fn has_magic(text: &str) -> bool {
    text.contains(['*', '?', '['])
}

/// Chữ thường một ký tự (so khớp không phân biệt hoa thường như `os.path.normcase` của Windows).
fn fold(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

/// Một lớp ký tự `[...]` của fnmatch đã đọc xong.
struct CharClass {
    /// `[!...]`: lớp đảo.
    negate: bool,
    /// Các đoạn ký tự `(từ, đến)` đã đổi sang chữ thường.
    ranges: Vec<(char, char)>,
    /// Vị trí ngay sau `]` trong mẫu.
    after: usize,
}

/// Đọc lớp ký tự `[...]` bắt đầu ở `pattern[start]` (ký tự đầu tiên sau `[`). `None` nếu không có `]` đóng (khi đó `[`
/// là ký tự thường, như `fnmatch.translate`).
fn parse_class(pattern: &[char], start: usize) -> Option<CharClass> {
    let n = pattern.len();
    let mut j = start;
    if j < n && pattern[j] == '!' {
        j += 1;
    }
    if j < n && pattern[j] == ']' {
        j += 1;
    }
    while j < n && pattern[j] != ']' {
        j += 1;
    }
    if j >= n {
        return None;
    }
    let mut stuff = &pattern[start..j];
    let negate = stuff.first() == Some(&'!');
    if negate {
        stuff = &stuff[1..];
    }
    let mut ranges = Vec::new();
    let mut k = 0;
    while k < stuff.len() {
        if k + 2 < stuff.len() && stuff[k + 1] == '-' {
            // Đoạn ngược (`z-a`) không chứa ký tự nào, như `fnmatch`.
            ranges.push((fold(stuff[k]), fold(stuff[k + 2])));
            k += 3;
        } else {
            ranges.push((fold(stuff[k]), fold(stuff[k])));
            k += 1;
        }
    }
    Some(CharClass { negate, ranges, after: j + 1 })
}

fn match_here(pattern: &[char], name: &[char]) -> bool {
    let Some((&p, rest)) = pattern.split_first() else {
        return name.is_empty();
    };
    match p {
        '*' => (0..=name.len()).any(|skip| match_here(rest, &name[skip..])),
        '?' => !name.is_empty() && match_here(rest, &name[1..]),
        '[' => match parse_class(pattern, 1) {
            Some(CharClass { negate, ranges, after }) => {
                let Some(&c) = name.first() else {
                    return false;
                };
                let c = fold(c);
                let inside = ranges.iter().any(|(lo, hi)| (*lo..=*hi).contains(&c));
                // `[!]` (lớp đảo rỗng) khớp mọi ký tự.
                inside != negate && match_here(&pattern[after..], &name[1..])
            }
            None => name.first().is_some_and(|c| fold(*c) == '[') && match_here(rest, &name[1..]),
        },
        literal => name.first().is_some_and(|c| fold(*c) == fold(literal)) && match_here(rest, &name[1..]),
    }
}

/// `fnmatch.fnmatch` kiểu Windows: không phân biệt hoa thường; hỗ trợ `*`, `?`, `[...]` và `[!...]`.
fn fnmatch(pattern: &str, name: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let name: Vec<char> = name.chars().collect();
    match_here(&pattern, &name)
}

/// `glob.glob(os.path.join(dirn, f"{base}M??.XML"))`: các file `{base}M01.XML`... trong `dirn`.
///
/// Giống Python, `*`, `?` và `[` trong tên thư mục là ký tự đại diện (không phải ký tự thường), nên thư mục kiểu
/// `Phim [2024]` không khớp với chính nó và không tìm thấy gì; còn `[...]` trong tên file được hiểu là lớp ký tự.
fn glob_sidecars(dirn: &str, base: &str) -> Vec<String> {
    if has_magic(dirn) {
        return Vec::new();
    }
    let pattern = format!("{base}M??.XML");
    let Ok(names) = pathutil::listdir(Path::new(dirn)) else {
        return Vec::new();
    };
    // `glob` bỏ qua tên bắt đầu bằng dấu chấm trừ khi mẫu cũng bắt đầu bằng dấu chấm.
    let hidden_ok = pattern.starts_with('.');
    names
        .into_iter()
        .filter(|name| (hidden_ok || !name.starts_with('.')) && fnmatch(&pattern, name))
        .map(|name| pathutil::join_py(dirn, &name))
        .collect()
}

/// `find_sidecar_xmls_for_media`: `{thư mục}/{tên}.xml`, `{file}.xml` và `{thư mục}/{tên}M??.XML` (không trùng, chỉ lấy
/// file có thật), theo thứ tự đó.
pub fn find_sidecar_xmls(media_path: &str) -> Vec<PathBuf> {
    if media_path.is_empty() {
        return Vec::new();
    }
    let (dir_part, name) = pathutil::split_nt(media_path);
    let base = pathutil::splitext(name).0;
    let dirn = if dir_part.is_empty() { "." } else { dir_part };
    let mut candidates = vec![pathutil::join_py(dirn, &format!("{base}.xml")), format!("{media_path}.xml")];
    candidates.extend(glob_sidecars(dirn, base));

    let mut seen = HashSet::new();
    let mut ordered = Vec::new();
    for candidate in candidates {
        let abs = pathutil::abspath(Path::new(&candidate));
        if !seen.contains(&abs) && abs.is_file() {
            seen.insert(abs.clone());
            ordered.push(abs);
        }
    }
    ordered
}

// ---------------------------------------------------------------------------------------------------------------
// ffprobe
// ---------------------------------------------------------------------------------------------------------------

/// Phần phân tích của `ffprobe_fps`: `avg_frame_rate` rồi `r_frame_rate` của luồng đầu tiên, dạng "25/1" hoặc "29.97".
/// Giá trị đầu tiên lớn hơn 0.1 được dùng; chuỗi không đọc được là lỗi (`None`, không thử khoá còn lại), "0/0" bị bỏ
/// qua và mẫu số 0 tính là 1.0, đúng như Python.
pub fn parse_ffprobe_fps(output: &str) -> Option<f64> {
    let data: Value = serde_json::from_str(output).ok()?;
    let stream = data.as_object()?.get("streams")?.as_array()?.first()?.as_object()?;
    for key in ["avg_frame_rate", "r_frame_rate"] {
        let Some(Value::String(rate)) = stream.get(key) else {
            continue;
        };
        if rate.is_empty() || rate == "0/0" {
            continue;
        }
        let fps = match rate.split_once('/') {
            Some((a, b)) => {
                let (a, b) = (pycompat::py_float(a)?, pycompat::py_float(b)?);
                if b != 0.0 { a / b } else { 1.0 }
            }
            None => pycompat::py_float(rate)?,
        };
        if fps > 0.1 {
            return Some(fps);
        }
    }
    None
}

/// `ffprobe_fps`: chạy `ffprobe` (phải nằm trong PATH hoặc cạnh ứng dụng). Không có `ffprobe`, mã thoát khác 0 hay đầu
/// ra (kể cả cảnh báo ở stderr, Python gộp stderr vào stdout) không phải JSON hợp lệ thì `None`.
pub fn ffprobe_fps(path: &str) -> Option<f64> {
    let mut command = Command::new("ffprobe");
    command
        .args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=avg_frame_rate,r_frame_rate"])
        .args(["-of", "json"])
        .arg(path)
        .stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let output = command.output().ok()?;
    if !output.status.success() {
        return None;
    }
    let mut text = pytext::decode_ignore(&output.stdout);
    text.push_str(&pytext::decode_ignore(&output.stderr));
    parse_ffprobe_fps(&text)
}

// ---------------------------------------------------------------------------------------------------------------
// Thông tin của một file media
// ---------------------------------------------------------------------------------------------------------------

/// Timecode, fps và nguồn của chúng cho một file media (một mục của `timecode_map` gửi lên server).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaMeta {
    /// `HH:MM:SS:FF`; rỗng với file không phải video.
    pub tc: String,
    /// fps đã định dạng ("25", "29.97", "0" nếu không biết).
    pub fps: String,
    /// "sidecar", "default" hoặc "skip" (không phải video).
    pub src_tc: &'static str,
    /// "sidecar", "ffprobe" hoặc "unknown".
    pub src_fps: &'static str,
}

/// `fps` đúng theo `if fps:` của Python (0.0 là sai, NaN là đúng).
fn truthy(fps: Option<f64>) -> bool {
    fps.is_some_and(|f| f != 0.0)
}

/// `f"{fps:.3f}".rstrip("0").rstrip(".") if fps else "0"`.
pub fn format_fps(fps: Option<f64>) -> String {
    let Some(f) = fps.filter(|f| *f != 0.0) else {
        return "0".to_string();
    };
    let text = if f.is_nan() {
        "nan".to_string()
    } else if f.is_infinite() {
        if f > 0.0 { "inf" } else { "-inf" }.to_string()
    } else {
        format!("{f:.3}")
    };
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// `resolve_media_meta` với bộ hỏi fps tuỳ chọn (kiểm thử không cần `ffprobe`).
pub fn resolve_media_meta_with(media_path: &str, probe: impl FnOnce(&str) -> Option<f64>) -> MediaMeta {
    let sidecars = find_sidecar_xmls(media_path);

    let (tc, src_tc) = if media_path.is_empty() || !is_video_ext(media_path) {
        (String::new(), "skip")
    } else {
        match sidecars.iter().find_map(|sidecar| parse_timecode_file(sidecar)) {
            Some(tc) => (tc, "sidecar"),
            None => (DEFAULT_TIMECODE.to_string(), "default"),
        }
    };

    let mut fps = None;
    for sidecar in &sidecars {
        fps = parse_fps_file(sidecar);
        if truthy(fps) {
            break;
        }
    }
    let (fps, src_fps) = match fps {
        // Python chỉ hỏi ffprobe khi không có sidecar nào cho kết quả (`fps is None`).
        None => {
            let probed = probe(media_path);
            (probed, if truthy(probed) { "ffprobe" } else { "unknown" })
        }
        Some(_) => (fps, "sidecar"),
    };
    MediaMeta { tc, fps: format_fps(fps), src_tc, src_fps }
}

/// `resolve_media_meta(media_path)`.
pub fn resolve_media_meta(media_path: &str) -> MediaMeta {
    resolve_media_meta_with(media_path, ffprobe_fps)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    /// Một file sidecar của camera Sony (rút gọn): hai dòng `LtcChange`, dòng đầu không phải "increment".
    fn sony_xml(first_status: &str, first_value: &str, second_value: &str, fps: &str) -> String {
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<NonRealTimeMeta xmlns="urn:schemas-professionalDisc:nonRealTimeMeta:ver.2.00" lastUpdate="2024-01-01T00:00:00+07:00">
  <Duration value="100"/>
  <LtcChangeTable tcFps="{fps}" halfStep="false">
    <LtcChange frameCount="0" value="{first_value}" status="{first_status}"/>
    <LtcChange frameCount="1" value="{second_value}" status="increment"/>
  </LtcChangeTable>
  <VideoFormat><VideoFrame videoCodec="AVC_3840_2160_HP@L51" captureFps="25p" formatFps="25p"/></VideoFormat>
</NonRealTimeMeta>"#
        )
    }

    #[test]
    fn bcd_decoding_matches_the_python_function() {
        // Kỳ vọng là kết quả CHẠY THẬT của `_decode_sony_bcd` trong `PeaTools.py` (Python 3.13), không phải suy đoán.
        let cases: [(&str, Option<&str>); 36] = [
            ("00000100", Some("00:01:00:00")),
            ("12345678", Some("78:56:34:12")),
            ("0x00000100", Some("00:01:00:00")),
            ("0X0000010A", Some("10:01:00:00")),
            (" 00 00 01 00 ", Some("00:01:00:00")),
            ("AB00000100CD", None),
            ("", None),
            ("1234567", None),
            ("zzzzzzzz", None),
            ("ffffffff", None),
            ("00000060", Some("60:00:00:00")),
            ("00006000", None),
            ("00600000", None),
            ("99999999", None),
            ("00000099", Some("99:00:00:00")),
            ("a0000000", None),
            ("0000000a", Some("10:00:00:00")),
            ("000000a0", None),
            ("00000a00", Some("00:10:00:00")),
            ("0a000000", Some("00:00:00:10")),
            ("00a00000", None),
            ("ffff00000100", Some("00:01:00:00")),
            ("00-00-01-00", Some("00:01:00:00")),
            ("0x0x0000010", None),
            ("00000100\n", Some("00:01:00:00")),
            ("0000 0100", Some("00:01:00:00")),
            ("00000100 extra", None),
            ("abcdef12", None),
            ("00000000", Some("00:00:00:00")),
            ("59595999", Some("99:59:59:59")),
            ("23595924", Some("24:59:59:23")),
            ("9a000000", None),
            ("0x", None),
            ("0x0000000", None),
            ("0x00000000", Some("00:00:00:00")),
            ("x00000100", Some("00:01:00:00")),
        ];
        for (input, expected) in cases {
            assert_eq!(decode_sony_bcd(input).as_deref(), expected, "{input:?}");
        }
    }

    #[test]
    fn bcd_keeps_only_the_last_eight_hex_digits() {
        // 12 chữ số hex: chỉ 8 chữ số cuối được dùng.
        assert_eq!(decode_sony_bcd("ffff00000100").as_deref(), Some("00:01:00:00"));
        // Ký tự không phải hex bị bỏ trước khi đếm.
        assert_eq!(decode_sony_bcd("00-00-01-00").as_deref(), Some("00:01:00:00"));
    }

    #[test]
    fn timecode_comes_from_the_first_increment_row_that_decodes() {
        let text = sony_xml("initial", "00000100", "00000200", "25");
        assert_eq!(parse_timecode_text(&text).as_deref(), Some("00:02:00:00"));
        // Dòng "increment" không giải mã được thì thử dòng kế tiếp.
        let text = sony_xml("increment", "bad", "00000100", "25");
        assert_eq!(parse_timecode_text(&text).as_deref(), Some("00:01:00:00"));
        // Không có dòng nào dùng được.
        let text = sony_xml("initial", "00000100", "zz", "25");
        assert_eq!(parse_timecode_text(&text), None);
        assert_eq!(parse_timecode_text("không phải xml"), None);
        assert_eq!(parse_timecode_text(""), None);
    }

    #[test]
    fn xml_names_must_share_the_namespace_of_the_root() {
        // Gốc không có namespace: chỉ phần tử không có namespace khớp.
        let plain = r#"<Root><LtcChangeTable><LtcChange status="increment" value="00000100"/></LtcChangeTable></Root>"#;
        assert_eq!(parse_timecode_text(plain).as_deref(), Some("00:01:00:00"));
        // Phần tử con ở namespace khác gốc thì không khớp.
        let mixed = r#"<Root xmlns:x="urn:x"><x:LtcChangeTable><x:LtcChange status="increment" value="00000100"/></x:LtcChangeTable></Root>"#;
        assert_eq!(parse_timecode_text(mixed), None);
        // Phần tử gốc không tính là "cháu" của chính nó.
        let root_only = r#"<LtcChangeTable><LtcChange status="increment" value="00000100"/></LtcChangeTable>"#;
        assert_eq!(parse_timecode_text(root_only), None);
        // Có DOCTYPE và BOM vẫn đọc được.
        let doctype = "\u{feff}<?xml version=\"1.0\"?><!DOCTYPE Root><Root><LtcChangeTable><LtcChange status=\"increment\" value=\"00000100\"/></LtcChangeTable></Root>";
        assert_eq!(parse_timecode_text(doctype).as_deref(), Some("00:01:00:00"));
    }

    #[test]
    fn fps_prefers_video_frame_then_ltc_table() {
        let text = sony_xml("initial", "00000100", "00000200", "30");
        assert_eq!(parse_fps_text(&text), Some(25.0), "formatFps của <VideoFrame> được ưu tiên");

        let only_ltc = r#"<R><LtcChangeTable tcFps="29.97"/></R>"#;
        assert_eq!(parse_fps_text(only_ltc), Some(29.97));
        // `tcFps` không phải số: Python bắt `ValueError` và trả None (không thử bảng khác).
        let bad = r#"<R><LtcChangeTable tcFps="30p"/><LtcChangeTable tcFps="25"/></R>"#;
        assert_eq!(parse_fps_text(bad), None);
        // `formatFps` không có số thì dùng `captureFps` của cùng phần tử.
        let capture = r#"<R><VideoFrame formatFps="p" captureFps="59.94p"/></R>"#;
        assert_eq!(parse_fps_text(capture), Some(59.94));
        let none = r#"<R><VideoFrame formatFps="p"/><LtcChangeTable/></R>"#;
        assert_eq!(parse_fps_text(none), None);
        assert_eq!(parse_fps_text("<<"), None);
    }

    #[test]
    fn first_number_follows_the_python_regex() {
        for (text, expected) in [
            ("59.94p", Some(59.94)),
            ("50i", Some(50.0)),
            ("23.976p", Some(23.976)),
            ("p30", Some(30.0)),
            ("30.", Some(30.0)),
            ("1.5.3", Some(1.5)),
            (".5", Some(5.0)),
            ("p", None),
            ("", None),
        ] {
            assert_eq!(first_number(text), expected, "{text:?}");
        }
    }

    #[test]
    fn video_extensions_are_case_insensitive() {
        for path in ["a.MP4", "C:\\x\\y.Mov", "/x/y.mxf", "z.m2ts", "z.braw"] {
            assert!(is_video_ext(path), "{path}");
        }
        for path in ["a.wav", "a.jpg", "a", "a.mp4.txt", ".mp4", ""] {
            assert!(!is_video_ext(path), "{path}");
        }
    }

    #[test]
    fn fps_text_is_formatted_like_python() {
        for (fps, expected) in [
            (Some(25.0), "25"),
            (Some(29.97), "29.97"),
            (Some(23.976), "23.976"),
            (Some(59.94005994), "59.94"),
            (Some(100.0), "100"),
            (Some(0.0004), "0"),
            (Some(-25.0), "-25"),
            (Some(0.0), "0"),
            (None, "0"),
            (Some(f64::NAN), "nan"),
            (Some(f64::INFINITY), "inf"),
            (Some(24000.0 / 1001.0), "23.976"),
        ] {
            assert_eq!(format_fps(fps), expected, "{fps:?}");
        }
    }

    #[test]
    fn ffprobe_output_is_parsed_like_python() {
        let json =
            |avg: &str, r: &str| format!(r#"{{"streams": [{{"avg_frame_rate": "{avg}", "r_frame_rate": "{r}"}}]}}"#);
        assert_eq!(parse_ffprobe_fps(&json("25/1", "25/1")), Some(25.0));
        assert_eq!(
            parse_ffprobe_fps(&json("30000/1001", "30/1")).map(|f| format_fps(Some(f))).as_deref(),
            Some("29.97")
        );
        // "0/0" bị bỏ qua, dùng `r_frame_rate`.
        assert_eq!(parse_ffprobe_fps(&json("0/0", "24/1")), Some(24.0));
        // Không lớn hơn 0.1 thì thử khoá còn lại, rồi hết.
        assert_eq!(parse_ffprobe_fps(&json("0/1", "50/1")), Some(50.0));
        assert_eq!(parse_ffprobe_fps(&json("0/1", "0/1")), None);
        // Mẫu số 0 tính là 1.0 (quirk của Python).
        assert_eq!(parse_ffprobe_fps(&json("25/0", "25/1")), Some(1.0));
        // Không phải số: lỗi, không thử khoá còn lại.
        assert_eq!(parse_ffprobe_fps(&json("abc/1", "25/1")), None);
        assert_eq!(parse_ffprobe_fps(&json("1/2/3", "25/1")), None);
        // Giá trị không có dấu "/".
        assert_eq!(parse_ffprobe_fps(&json("25", "0/0")), Some(25.0));
        // Không có luồng, hoặc JSON hỏng / có chữ thừa (stderr bị gộp vào).
        assert_eq!(parse_ffprobe_fps(r#"{"streams": []}"#), None);
        assert_eq!(parse_ffprobe_fps("{}"), None);
        assert_eq!(parse_ffprobe_fps(r#"{"streams": [{}]}"#), None);
        assert_eq!(parse_ffprobe_fps(r#"{"streams": [1]}"#), None);
        assert_eq!(parse_ffprobe_fps(&format!("{}\nwarning", json("25/1", "25/1"))), None);
        assert_eq!(parse_ffprobe_fps(""), None);
        assert_eq!(parse_ffprobe_fps("[]"), None);
        // Giá trị không phải chuỗi bị bỏ qua.
        assert_eq!(parse_ffprobe_fps(r#"{"streams": [{"avg_frame_rate": 25, "r_frame_rate": "30/1"}]}"#), Some(30.0));
    }

    #[test]
    fn fnmatch_follows_python_on_windows() {
        for (pattern, name, expected) in [
            ("C0001M??.XML", "C0001M01.XML", true),
            ("C0001M??.XML", "c0001m01.xml", true),
            ("C0001M??.XML", "C0001M1.XML", false),
            ("C0001M??.XML", "C0001M011.XML", false),
            ("C0001M??.XML", "C0002M01.XML", false),
            ("Clip[1]M??.XML", "Clip1M01.XML", true),
            ("Clip[1]M??.XML", "Clip[1]M01.XML", false),
            ("Clip[!1]M??.XML", "Clip2M01.XML", true),
            ("Clip[!1]M??.XML", "Clip1M01.XML", false),
            ("Clip[a-c]M??.XML", "ClipbM01.XML", true),
            ("Clip[a-c]M??.XML", "ClipdM01.XML", false),
            ("Clip[1M??.XML", "Clip[1M01.XML", true),
            ("a*bM??.XML", "aXYZbM01.XML", true),
            ("a*bM??.XML", "abM01.XML", true),
            ("a*bM??.XML", "aXYZcM01.XML", false),
        ] {
            assert_eq!(fnmatch(pattern, name), expected, "{pattern} vs {name}");
        }
    }

    fn write(dir: &Path, name: &str, text: &str) -> PathBuf {
        let path = dir.join(name);
        fs::write(&path, text).unwrap();
        path
    }

    fn text_of(path: &Path) -> String {
        path.to_string_lossy().into_owned()
    }

    #[test]
    fn sidecars_are_found_in_python_order_without_duplicates() {
        let dir = tempfile::tempdir().unwrap();
        let media = write(dir.path(), "C0001.MP4", "x");
        let plain = write(dir.path(), "C0001.xml", "<a/>");
        let double = write(dir.path(), "C0001.MP4.xml", "<a/>");
        let sony = write(dir.path(), "C0001M01.XML", "<a/>");
        let sony_lower = write(dir.path(), "c0001m02.xml", "<a/>");
        write(dir.path(), "C0001M1.XML", "<a/>"); // sai độ dài: không khớp `M??`
        write(dir.path(), "C0002M01.XML", "<a/>"); // của clip khác
        fs::create_dir(dir.path().join("C0001M03.XML")).unwrap(); // thư mục trùng tên: bị loại vì không phải file

        let found = find_sidecar_xmls(&text_of(&media));
        // Hai file đầu theo thứ tự ứng viên của Python, rồi các file khớp mẫu (thứ tự của hệ thống file, nên so sánh tập).
        assert_eq!(found[..2], [plain, double]);
        let mut rest: Vec<_> = found[2..].to_vec();
        rest.sort();
        let mut expected = vec![sony, sony_lower];
        expected.sort();
        assert_eq!(rest, expected);
        assert_eq!(found.len(), 4);

        assert!(find_sidecar_xmls("").is_empty());
        assert!(find_sidecar_xmls(&text_of(&dir.path().join("khong_co.mp4"))).is_empty());
    }

    #[test]
    fn a_directory_with_wildcard_characters_finds_no_sony_sidecar_but_keeps_the_plain_ones() {
        // Python: `glob` coi `[2024]` là lớp ký tự nên không khớp thư mục thật; hai ứng viên `.xml` vẫn dùng được.
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("Phim [2024]");
        fs::create_dir(&folder).unwrap();
        let media = write(&folder, "C0001.MP4", "x");
        write(&folder, "C0001M01.XML", "<a/>");
        assert!(find_sidecar_xmls(&text_of(&media)).is_empty());
        let plain = write(&folder, "C0001.xml", "<a/>");
        assert_eq!(find_sidecar_xmls(&text_of(&media)), [plain]);
    }

    #[test]
    fn media_meta_uses_the_sidecar_for_timecode_and_fps() {
        let dir = tempfile::tempdir().unwrap();
        let media = write(dir.path(), "C0001.MP4", "x");
        write(dir.path(), "C0001M01.XML", &sony_xml("initial", "00000100", "00000200", "30"));
        let meta = resolve_media_meta_with(&text_of(&media), |_| panic!("đã có fps từ sidecar, không hỏi ffprobe"));
        assert_eq!(
            meta,
            MediaMeta { tc: "00:02:00:00".into(), fps: "25".into(), src_tc: "sidecar", src_fps: "sidecar" }
        );
    }

    #[test]
    fn media_meta_without_sidecar_defaults_the_timecode_and_asks_ffprobe_for_fps() {
        let dir = tempfile::tempdir().unwrap();
        let media = write(dir.path(), "clip.mov", "x");
        let probed = resolve_media_meta_with(&text_of(&media), |path| {
            assert_eq!(path, text_of(&media));
            Some(29.97)
        });
        assert_eq!(
            probed,
            MediaMeta { tc: "01:00:00:00".into(), fps: "29.97".into(), src_tc: "default", src_fps: "ffprobe" }
        );
        let unknown = resolve_media_meta_with(&text_of(&media), |_| None);
        assert_eq!(
            unknown,
            MediaMeta { tc: "01:00:00:00".into(), fps: "0".into(), src_tc: "default", src_fps: "unknown" }
        );
    }

    #[test]
    fn audio_and_other_files_get_no_timecode_but_still_get_an_fps_lookup() {
        let dir = tempfile::tempdir().unwrap();
        let audio = write(dir.path(), "voice.wav", "x");
        let meta = resolve_media_meta_with(&text_of(&audio), |_| None);
        assert_eq!(meta, MediaMeta { tc: String::new(), fps: "0".into(), src_tc: "skip", src_fps: "unknown" });
        // Một file không có trên đĩa vẫn cho kết quả (đường dẫn gốc của project có thể không còn trên máy này).
        let missing = resolve_media_meta_with(&text_of(&dir.path().join("mat.mp4")), |_| None);
        assert_eq!(missing.src_tc, "default");
        assert_eq!(missing.tc, DEFAULT_TIMECODE);
    }

    #[test]
    fn a_sidecar_with_a_zero_fps_counts_as_a_sidecar_answer() {
        // Python: `fps = 0.0` không phải None nên KHÔNG hỏi ffprobe; chuỗi fps là "0" và nguồn là "sidecar".
        let dir = tempfile::tempdir().unwrap();
        let media = write(dir.path(), "clip.mp4", "x");
        write(dir.path(), "clip.xml", r#"<R><LtcChangeTable tcFps="0"/></R>"#);
        let meta = resolve_media_meta_with(&text_of(&media), |_| panic!("không được hỏi ffprobe"));
        assert_eq!((meta.fps.as_str(), meta.src_fps), ("0", "sidecar"));
        assert_eq!(meta.tc, DEFAULT_TIMECODE, "sidecar này không có timecode");
    }

    #[test]
    fn ffprobe_reads_a_real_video_when_it_is_installed() {
        // Chỉ chạy khi máy có `ffmpeg` và `ffprobe` (bỏ qua nếu không có).
        let dir = tempfile::tempdir().unwrap();
        let video = dir.path().join("test.mp4");
        let made = Command::new("ffmpeg")
            .args(["-v", "error", "-f", "lavfi", "-i", "testsrc=size=64x48:rate=25:duration=1", "-pix_fmt", "yuv420p"])
            .arg(&video)
            .stdin(Stdio::null())
            .status();
        if !made.is_ok_and(|status| status.success()) || Command::new("ffprobe").arg("-version").output().is_err() {
            eprintln!("bỏ qua: không có ffmpeg/ffprobe");
            return;
        }
        assert_eq!(ffprobe_fps(&text_of(&video)), Some(25.0));
        assert_eq!(ffprobe_fps(&text_of(&dir.path().join("khong_co.mp4"))), None);
        let junk = write(dir.path(), "junk.mp4", "không phải video");
        assert_eq!(ffprobe_fps(&text_of(&junk)), None);
        let meta = resolve_media_meta(&text_of(&video));
        assert_eq!((meta.fps.as_str(), meta.src_fps, meta.src_tc), ("25", "ffprobe", "default"));
    }
}
