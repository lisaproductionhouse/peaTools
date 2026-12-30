//! Timecode và fps của file media: đọc từ file sidecar XML của camera Sony (`C0001M01.XML`), không có thì đọc metadata
//! `NonRealTimeMeta` nhúng trong chính file video ([`super::sony_meta`]).
//!
//! Tương ứng `_decode_sony_bcd`, `parse_timecode_from_sidecar`, `find_sidecar_xmls_for_media`,
//! `parse_fps_from_sidecar`, `resolve_timecode_for_path` và `resolve_media_meta` của `PeaTools.py`.
//!
//! # Nguồn timecode và fps (theo yêu cầu của chủ dự án)
//!
//! Thứ tự ưu tiên: **file sidecar XML → metadata nhúng trong file video → mặc định** (`01:00:00:00` cho timecode,
//! "0" cho fps). Hai nhánh của bản Python không có trong bản Rust, theo yêu cầu "bỏ `ffprobe` ngoài và KLV phức tạp, đọc
//! thẳng metadata từ file video như `ToolsPage.tsx`":
//!
//! - nhánh **KLV** (`extract_timecode_from_mp4_sony_klv`, quét cả file MP4 tìm 4 byte `00 08 10 02`);
//! - nhánh **`ffprobe`** (`ffprobe_timecode` và `ffprobe_fps`, chạy chương trình ngoài cho mỗi file).
//!
//! Cả hai nhánh timecode của Python vốn chưa bao giờ chạy được (chúng gọi `_normalize_tc`, hàm không được định nghĩa ở
//! đâu trong `PeaTools.py`: `NameError` bị `except Exception` nuốt nên luôn trả `None`), nên với timecode thì Python thực
//! tế là "sidecar hoặc mặc định". Riêng fps thì `ffprobe_fps` của Python chạy được; giờ file video không có sidecar cũng
//! không có metadata nhúng (điện thoại, máy quay khác hãng...) có fps "0" và nguồn "unknown", đúng như bản web.
//!
//! Nhãn nguồn gửi kèm lên server: `"sidecar"` và `"default"` như Python, `"skip"` cho file không phải video, và
//! `"sony_metadata_extractor"` ([`SRC_SONY_META`]) cho giá trị đọc từ metadata nhúng (nhãn của `ToolsPage.tsx`; nhãn
//! `"sony_klv"` và `"ffprobe"` chưa từng được gửi đi vì hai nhánh đó chưa bao giờ chạy được).

use std::{
    cell::OnceCell,
    collections::HashSet,
    path::{Path, PathBuf},
};

use roxmltree::{Document, Node, ParsingOptions};

use super::sony_meta;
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
    format_timecode(pair(3), pair(2), pair(1), pair(0))
}

/// `HH:MM:SS:FF` từ bốn số, `None` nếu một số vượt giới hạn (giờ < 100, phút và giây < 60, khung < 100): giới hạn của
/// `_decode_sony_bcd`, dùng chung cho mọi nguồn timecode.
fn format_timecode(hh: u32, mm: u32, ss: u32, ff: u32) -> Option<String> {
    (hh < 100 && mm < 60 && ss < 60 && ff < 100).then(|| format!("{hh:02}:{mm:02}:{ss:02}:{ff:02}"))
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
pub(super) fn first_number(text: &str) -> Option<f64> {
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
// Thông tin của một file media
// ---------------------------------------------------------------------------------------------------------------

/// Timecode, fps và nguồn của chúng cho một file media (một mục của `timecode_map` gửi lên server).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaMeta {
    /// `HH:MM:SS:FF`; rỗng với file không phải video.
    pub tc: String,
    /// fps đã định dạng ("25", "29.97", "0" nếu không biết).
    pub fps: String,
    /// "sidecar", [`SRC_SONY_META`], "default" hoặc "skip" (không phải video).
    pub src_tc: &'static str,
    /// "sidecar", [`SRC_SONY_META`] hoặc "unknown".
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

/// Nhãn nguồn của giá trị đọc từ metadata `NonRealTimeMeta` nhúng trong file video (nhãn của `ToolsPage.tsx`).
pub const SRC_SONY_META: &str = "sony_metadata_extractor";
/// Nhãn nguồn của giá trị đọc từ file sidecar XML.
pub const SRC_SIDECAR: &str = "sidecar";
/// Nhãn nguồn của timecode mặc định (không đọc được từ đâu cả).
pub const SRC_DEFAULT: &str = "default";
/// Nhãn nguồn của fps không biết (không sidecar, không metadata nhúng).
pub const SRC_UNKNOWN: &str = "unknown";
/// Nhãn nguồn của file không phải video (không có timecode).
pub const SRC_SKIP: &str = "skip";

/// [`MediaMeta`] của một file media kèm kết quả đọc metadata nhúng, để giải thích vì sao có giá trị đó.
#[derive(Clone, Debug, PartialEq)]
pub struct Resolved {
    /// Mục của `timecode_map` gửi lên server.
    pub meta: MediaMeta,
    /// Kết quả đọc metadata nhúng trong file; `None` nếu không phải đọc (file không phải video, hoặc sidecar đã trả lời
    /// đủ cả timecode lẫn fps).
    pub embedded: Option<sony_meta::Embedded>,
}

#[cfg(test)]
/// `resolve_media_meta(media_path)`: timecode và fps của một file media.
///
/// Timecode (`resolve_timecode_for_path`): file không phải video thì rỗng và nguồn "skip"; ngược lại lấy từ sidecar XML
/// đầu tiên có timecode, rồi từ metadata nhúng trong file ([`sony_meta::inspect`]), rồi mặc định. fps lấy từ sidecar đầu
/// tiên có kết quả (kể cả 0: Python chỉ coi là "không có" khi không sidecar nào trả lời), rồi từ metadata nhúng của file
/// video. Hai giá trị được tìm riêng nên có thể đến từ hai nguồn khác nhau. File được đọc nhiều nhất một lần, và chỉ khi
/// sidecar không trả lời đủ.
pub fn resolve_media_meta(media_path: &str) -> MediaMeta {
    resolve_media(media_path).meta
}

/// [`resolve_media_meta`] kèm kết quả đọc metadata nhúng (dùng cho log của ứng dụng, không gửi lên server).
pub fn resolve_media(media_path: &str) -> Resolved {
    let sidecars = find_sidecar_xmls(media_path);
    let is_video = !media_path.is_empty() && is_video_ext(media_path);

    let cell = OnceCell::new();
    let embedded = || cell.get_or_init(|| sony_meta::inspect(Path::new(media_path)));
    let from_file = || match embedded() {
        sony_meta::Embedded::Found(found) => Some(found.clone()),
        sony_meta::Embedded::NoMetadata | sony_meta::Embedded::Unreadable(_) => None,
    };

    let (tc, src_tc) = if !is_video {
        (String::new(), SRC_SKIP)
    } else if let Some(tc) = sidecars.iter().find_map(|sidecar| parse_timecode_file(sidecar)) {
        (tc, SRC_SIDECAR)
    } else if let Some(tc) = from_file().and_then(|found| found.tc) {
        (tc, SRC_SONY_META)
    } else {
        (DEFAULT_TIMECODE.to_string(), SRC_DEFAULT)
    };

    let mut fps = None;
    for sidecar in &sidecars {
        fps = parse_fps_file(sidecar);
        if truthy(fps) {
            break;
        }
    }
    let (fps, src_fps) = match fps {
        Some(_) => (fps, SRC_SIDECAR),
        None => match is_video.then(|| from_file().and_then(|found| found.fps)).flatten() {
            Some(embedded_fps) => (Some(embedded_fps), SRC_SONY_META),
            None => (None, SRC_UNKNOWN),
        },
    };
    let meta = MediaMeta { tc, fps: format_fps(fps), src_tc, src_fps };
    Resolved { meta, embedded: cell.into_inner() }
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

    /// Tài liệu `NonRealTimeMeta` như camera Sony ghi vào file MP4: timecode bắt đầu 12:30:59:24, bảng LTC ở `tc_fps`
    /// và định dạng `format_fps`.
    fn embedded_doc(tc_fps: &str, format_fps: &str) -> Vec<u8> {
        format!(
            r#"<NonRealTimeMeta xmlns="urn:schemas-professionalDisc:nonRealTimeMeta:ver.2.00"><LtcChangeTable tcFps="{tc_fps}"><LtcChange frameCount="0" value="24593012" status="increment"/></LtcChangeTable><VideoFormat><VideoFrame formatFps="{format_fps}"/></VideoFormat></NonRealTimeMeta>"#
        )
        .into_bytes()
    }

    /// File video giả: dữ liệu nhị phân rồi tài liệu nhúng ở cuối (nơi camera Sony ghi).
    fn video_with(dir: &Path, name: &str, doc: &[u8]) -> PathBuf {
        let mut bytes = vec![0xA7; 4000];
        bytes.extend_from_slice(doc);
        let path = dir.join(name);
        fs::write(&path, bytes).unwrap();
        path
    }

    fn meta(tc: &str, fps: &str, src_tc: &'static str, src_fps: &'static str) -> MediaMeta {
        MediaMeta { tc: tc.to_string(), fps: fps.to_string(), src_tc, src_fps }
    }

    #[test]
    fn media_meta_uses_the_sidecar_for_timecode_and_fps() {
        let dir = tempfile::tempdir().unwrap();
        let media = write(dir.path(), "C0001.MP4", "x");
        write(dir.path(), "C0001M01.XML", &sony_xml("initial", "00000100", "00000200", "30"));
        assert_eq!(resolve_media_meta(&text_of(&media)), meta("00:02:00:00", "25", "sidecar", "sidecar"));
    }

    #[test]
    fn a_sidecar_beats_the_metadata_inside_the_video() {
        let dir = tempfile::tempdir().unwrap();
        // Video có metadata nhúng khác hẳn (12:30:59:24, 50 fps): sidecar vẫn được ưu tiên cho cả hai giá trị.
        let media = video_with(dir.path(), "C0001.MP4", &embedded_doc("50", "50p"));
        write(dir.path(), "C0001M01.XML", &sony_xml("initial", "00000100", "00000200", "30"));
        assert_eq!(resolve_media_meta(&text_of(&media)), meta("00:02:00:00", "25", "sidecar", "sidecar"));
        // Sidecar ở dạng `{tên}.xml` cũng vậy.
        let other = video_with(dir.path(), "B0001.MP4", &embedded_doc("50", "50p"));
        write(dir.path(), "B0001.xml", &sony_xml("initial", "00000300", "00000400", "24"));
        assert_eq!(resolve_media_meta(&text_of(&other)), meta("00:04:00:00", "25", "sidecar", "sidecar"));
    }

    #[test]
    fn without_a_sidecar_the_metadata_inside_the_video_is_read() {
        let dir = tempfile::tempdir().unwrap();
        // `tcFps` đứng trước `formatFps` (như bản web): 29.97 ghi là 30 trong bảng LTC.
        let media = video_with(dir.path(), "C0001.MP4", &embedded_doc("30", "29.97p"));
        assert_eq!(resolve_media_meta(&text_of(&media)), meta("12:30:59:24", "30", SRC_SONY_META, SRC_SONY_META));
        // Không có `tcFps` thì `formatFps` (làm tròn 3 chữ số, bỏ số 0 thừa).
        let no_table = br#"<NonRealTimeMeta><LtcChangeTable><LtcChange value="24593012" status="increment"/></LtcChangeTable><VideoFrame formatFps="29.97p"/></NonRealTimeMeta>"#;
        let media = video_with(dir.path(), "C0002.MP4", no_table);
        assert_eq!(resolve_media_meta(&text_of(&media)), meta("12:30:59:24", "29.97", SRC_SONY_META, SRC_SONY_META));
        // Mọi đuôi video đều được đọc, không phân biệt hoa thường.
        for name in ["a.mov", "a.MXF", "a.m4v", "a.Mkv", "a.mts"] {
            let media = video_with(dir.path(), name, &embedded_doc("25", "25p"));
            let expected = meta("12:30:59:24", "25", SRC_SONY_META, SRC_SONY_META);
            assert_eq!(resolve_media_meta(&text_of(&media)), expected, "{name}");
        }
        assert_eq!(SRC_SONY_META, "sony_metadata_extractor");
    }

    #[test]
    fn each_value_falls_back_on_its_own() {
        let dir = tempfile::tempdir().unwrap();
        let embedded = embedded_doc("30", "29.97p");
        // Sidecar có timecode (00:02:00:00) nhưng không có fps: fps lấy từ metadata nhúng.
        let media = video_with(dir.path(), "A.MP4", &embedded);
        let no_fps = r#"<R><LtcChangeTable><LtcChange value="00000200" status="increment"/></LtcChangeTable></R>"#;
        write(dir.path(), "A.xml", no_fps);
        assert_eq!(resolve_media_meta(&text_of(&media)), meta("00:02:00:00", "30", "sidecar", SRC_SONY_META));
        // Sidecar có fps nhưng không có timecode: timecode lấy từ metadata nhúng.
        let media = video_with(dir.path(), "B.MP4", &embedded);
        write(dir.path(), "B.xml", r#"<R><VideoFrame formatFps="50p"/></R>"#);
        assert_eq!(resolve_media_meta(&text_of(&media)), meta("12:30:59:24", "50", SRC_SONY_META, "sidecar"));
        // Sidecar hỏng hoặc rỗng không có gì: như không có sidecar.
        let media = video_with(dir.path(), "C.MP4", &embedded);
        write(dir.path(), "C.xml", "không phải xml");
        assert_eq!(resolve_media_meta(&text_of(&media)), meta("12:30:59:24", "30", SRC_SONY_META, SRC_SONY_META));
        // Metadata nhúng chỉ có fps: timecode mặc định; chỉ có timecode: fps không biết.
        let only_fps = br#"<NonRealTimeMeta><VideoFrame formatFps="25p"/></NonRealTimeMeta>"#;
        let media = video_with(dir.path(), "D.MP4", only_fps);
        assert_eq!(resolve_media_meta(&text_of(&media)), meta(DEFAULT_TIMECODE, "25", "default", SRC_SONY_META));
        let only_tc = br#"<NonRealTimeMeta><LtcChange value="24593012" status="increment"/></NonRealTimeMeta>"#;
        let media = video_with(dir.path(), "E.MP4", only_tc);
        assert_eq!(resolve_media_meta(&text_of(&media)), meta("12:30:59:24", "0", SRC_SONY_META, "unknown"));
    }

    #[test]
    fn without_a_sidecar_or_metadata_the_defaults_are_sent() {
        let dir = tempfile::tempdir().unwrap();
        let expected = meta(DEFAULT_TIMECODE, "0", "default", "unknown");
        // File không có metadata của Sony (điện thoại, máy quay khác): không có `ffprobe` nên cũng không biết fps.
        let media = write(dir.path(), "clip.mov", "x");
        assert_eq!(resolve_media_meta(&text_of(&media)), expected);
        let media = video_with(dir.path(), "plain.mp4", b"khong co tai lieu nao");
        assert_eq!(resolve_media_meta(&text_of(&media)), expected);
        // File mất (đường dẫn gốc của project có thể không còn trên máy này) và file rỗng.
        assert_eq!(resolve_media_meta(&text_of(&dir.path().join("mat.mp4"))), expected);
        assert_eq!(resolve_media_meta(&text_of(&write(dir.path(), "empty.mp4", ""))), expected);
        // Một thư mục mang tên `.mp4` không đọc được như file.
        fs::create_dir(dir.path().join("folder.mp4")).unwrap();
        assert_eq!(resolve_media_meta(&text_of(&dir.path().join("folder.mp4"))), expected);
        // Đường dẫn rỗng.
        assert_eq!(resolve_media_meta(""), meta("", "0", "skip", "unknown"));
    }

    #[test]
    fn audio_and_other_files_get_no_timecode_and_are_not_searched_for_metadata() {
        let dir = tempfile::tempdir().unwrap();
        // Dù tài liệu có nằm trong file, file không phải video không bao giờ được đọc để lấy timecode hay fps.
        let audio = video_with(dir.path(), "voice.wav", &embedded_doc("25", "25p"));
        assert_eq!(resolve_media_meta(&text_of(&audio)), meta("", "0", "skip", "unknown"));
        let other = video_with(dir.path(), "notes.txt", &embedded_doc("25", "25p"));
        assert_eq!(resolve_media_meta(&text_of(&other)), meta("", "0", "skip", "unknown"));
        // fps vẫn tìm ở sidecar (như Python, việc tìm fps không phân biệt loại file).
        write(dir.path(), "voice.xml", r#"<R><VideoFrame formatFps="48p"/></R>"#);
        assert_eq!(resolve_media_meta(&text_of(&audio)), meta("", "48", "skip", "sidecar"));
    }

    #[test]
    fn a_sidecar_with_a_zero_fps_counts_as_a_sidecar_answer() {
        // Python: `fps = 0.0` không phải None nên fps của file không được tìm tiếp; chuỗi fps là "0", nguồn là "sidecar".
        // Sidecar này không có timecode nên timecode vẫn lấy từ metadata nhúng.
        let dir = tempfile::tempdir().unwrap();
        let media = video_with(dir.path(), "clip.mp4", &embedded_doc("25", "25p"));
        write(dir.path(), "clip.xml", r#"<R><LtcChangeTable tcFps="0"/></R>"#);
        assert_eq!(resolve_media_meta(&text_of(&media)), meta("12:30:59:24", "0", SRC_SONY_META, "sidecar"));
    }

    fn from_file(tc: &str, fps: f64) -> Option<sony_meta::Embedded> {
        Some(sony_meta::Embedded::Found(sony_meta::SonyMeta { tc: Some(tc.to_string()), fps: Some(fps) }))
    }

    #[test]
    fn resolve_media_tells_whether_and_how_the_file_itself_was_read() {
        let dir = tempfile::tempdir().unwrap();
        let known = |media: &Path| resolve_media(&text_of(media));
        // Sidecar có cả timecode lẫn fps: file video không phải đọc.
        let media = video_with(dir.path(), "A.MP4", &embedded_doc("50", "50p"));
        write(dir.path(), "A.xml", &sony_xml("initial", "00000100", "00000200", "30"));
        let resolved = known(&media);
        assert_eq!(resolved.meta, meta("00:02:00:00", "25", "sidecar", "sidecar"));
        assert_eq!(resolved.embedded, None);
        // File không phải video: không đọc, dù sidecar không có gì.
        let audio = video_with(dir.path(), "voice.wav", &embedded_doc("25", "25p"));
        assert_eq!(known(&audio).embedded, None);
        // Sidecar thiếu fps: file được đọc để lấy fps.
        let media = video_with(dir.path(), "B.MP4", &embedded_doc("30", "29.97p"));
        let no_fps = r#"<R><LtcChangeTable><LtcChange value="00000200" status="increment"/></LtcChangeTable></R>"#;
        write(dir.path(), "B.xml", no_fps);
        let resolved = known(&media);
        assert_eq!(resolved.meta, meta("00:02:00:00", "30", "sidecar", SRC_SONY_META));
        assert_eq!(resolved.embedded, from_file("12:30:59:24", 30.0));
        // Không sidecar: giá trị lấy từ file.
        let media = video_with(dir.path(), "C.MP4", &embedded_doc("25", "25p"));
        let resolved = known(&media);
        assert_eq!(resolved.meta, meta("12:30:59:24", "25", SRC_SONY_META, SRC_SONY_META));
        assert_eq!(resolved.embedded, from_file("12:30:59:24", 25.0));
        // Không có gì: mặc định, kèm lý do.
        let plain = video_with(dir.path(), "D.MP4", b"khong co tai lieu nao");
        let resolved = known(&plain);
        assert_eq!(resolved.meta, meta(DEFAULT_TIMECODE, "0", SRC_DEFAULT, SRC_UNKNOWN));
        assert_eq!(resolved.embedded, Some(sony_meta::Embedded::NoMetadata));
        let resolved = known(&dir.path().join("mat.mp4"));
        assert_eq!(resolved.meta, meta(DEFAULT_TIMECODE, "0", SRC_DEFAULT, SRC_UNKNOWN));
        assert!(matches!(resolved.embedded, Some(sony_meta::Embedded::Unreadable(why)) if !why.is_empty()));
        // `resolve_media_meta` chỉ là phần giá trị gửi lên server.
        assert_eq!(resolve_media_meta(&text_of(&media)), known(&media).meta);
    }

    #[test]
    fn the_source_labels_are_the_words_sent_to_the_server() {
        assert_eq!(
            [SRC_SIDECAR, SRC_SONY_META, SRC_DEFAULT, SRC_UNKNOWN, SRC_SKIP],
            ["sidecar", "sony_metadata_extractor", "default", "unknown", "skip"]
        );
    }

    /// Đoạn clip thật của Sony ILCE-7C (C6410.MP4, timecode đầu 04:37:55:10 ở 25 fps) và file sidecar `C6410M01.XML` của nó;
    /// xem `sony_meta` về cách đoạn clip được cắt từ file gốc.
    const REAL_CLIP: &[u8] = include_bytes!("../../../tests/data/ilce7c_trimmed.mp4");
    const REAL_SIDECAR: &str = include_str!("../../../tests/data/C6410M01.XML");

    #[test]
    fn a_real_a7c_clip_gives_the_same_values_with_and_without_its_sidecar() {
        let dir = tempfile::tempdir().unwrap();
        let (with, alone) = (dir.path().join("with"), dir.path().join("alone"));
        fs::create_dir(&with).unwrap();
        fs::create_dir(&alone).unwrap();
        fs::write(with.join("C6410.MP4"), REAL_CLIP).unwrap();
        fs::write(with.join("C6410M01.XML"), REAL_SIDECAR).unwrap();
        fs::write(alone.join("C6410.MP4"), REAL_CLIP).unwrap();

        let with_sidecar = resolve_media(&text_of(&with.join("C6410.MP4")));
        assert_eq!(with_sidecar.meta, meta("04:37:55:10", "25", SRC_SIDECAR, SRC_SIDECAR));
        assert_eq!(with_sidecar.embedded, None);
        // Đứng một mình: cùng timecode và fps, chỉ khác nhãn nguồn.
        let alone = resolve_media(&text_of(&alone.join("C6410.MP4")));
        assert_eq!(alone.meta, meta("04:37:55:10", "25", SRC_SONY_META, SRC_SONY_META));
        assert_eq!(alone.embedded, from_file("04:37:55:10", 25.0));
        assert_eq!((&alone.meta.tc, &alone.meta.fps), (&with_sidecar.meta.tc, &with_sidecar.meta.fps));
        // Cả hai nguồn của clip thật cho cùng một timecode (bộ đọc sidecar và bộ đọc metadata nhúng).
        assert_eq!(parse_timecode_text(REAL_SIDECAR).as_deref(), Some("04:37:55:10"));
    }
}
