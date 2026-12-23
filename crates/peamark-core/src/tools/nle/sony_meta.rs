//! Metadata `NonRealTimeMeta` của camera Sony đọc thẳng từ file video: không cần file sidecar, `ffprobe` hay phần mềm
//! ngoài nào.
//!
//! Camera Sony ghi cùng một tài liệu XML `NonRealTimeMeta` ở hai nơi: file sidecar `C0001M01.XML` cạnh clip, và bên trong
//! chính file MP4 (bảng `LtcChangeTable` giữ timecode bắt đầu, `VideoFrame` giữ fps...). File sidecar vẫn được ưu tiên
//! ([`super::timecode::resolve_media_meta`]); module này là nguồn kế tiếp, cho clip đã bị tách khỏi sidecar.
//!
//! Đây là bản Rust của `extractMeta` trong `ToolsPage.tsx` (công cụ NLE Convert trên web), theo yêu cầu của chủ dự án
//! thay cho hai nhánh `ffprobe` và KLV của `PeaTools.py` (xem "Quyết định đã chốt" trong ghi chú Project):
//!
//! 1. Đọc [`TAIL_BYTES`] byte cuối của file, nếu có chuỗi `NonRealTimeMeta` thì phân tích đoạn đó.
//! 2. Không thấy thì duyệt các hộp (box) MP4 từ đầu file, đi vào `moov`, `trak`, `mdia`, `minf`, `stbl`, `udta`, `meta`,
//!    và phân tích hộp `uuid` đầu tiên (tối đa [`UUID_BYTES`] byte) có chuỗi đó.
//!
//! Khác `ToolsPage.tsx` ở những chỗ chỉ làm tìm được nhiều hơn chứ không đổi kết quả ở nơi bản web tìm được: bước 2 không
//! bị giới hạn ở 50 MiB đầu của file (trình duyệt đọc từng khúc rất chậm, còn ở đây nhảy qua hộp lớn chỉ tốn một lần
//! `seek`, nên hộp `moov` nằm sau một `mdat` nhiều GB vẫn tới được), hộp `meta` kiểu ISO (có 4 byte phiên bản/cờ ở đầu)
//! được đi vào đúng chỗ, và tài liệu chỉ có chuỗi đánh dấu nhưng không có giá trị nào thì không chặn việc tìm tiếp.
//! Ngoài ra tên hộp MP4 phải trùng đủ 4 ký tự (bản web dùng `includes` trên một chuỗi nên nhận cả đoạn con của nó), tên
//! thẻ phải khớp trọn và phân biệt hoa thường (bản web không phân biệt khi tìm `LtcChangeTable`, `VideoFrame`), và giá
//! trị không hợp lệ (timecode ngoài giới hạn BCD, fps không phải số) bị bỏ qua thay vì gửi đi.
//!
//! Phần giải thích giá trị cũng theo `ToolsPage.tsx`, không dùng bộ đọc XML: tìm thẻ và thuộc tính trên văn bản thô nên
//! không cần biết tài liệu bắt đầu và kết thúc ở đâu giữa dữ liệu nhị phân. Timecode là
//! `<LtcChange status="increment" value="...">` đầu tiên giải mã được; fps là `tcFps` của `<LtcChangeTable>`, không có
//! thì `formatFps` của `<VideoFrame>` (**ngược** thứ tự ưu tiên của bộ đọc sidecar của `PeaTools.py`, nơi `formatFps`
//! đứng trước: bản web đưa `tcFps` lên đầu nên giữ nguyên như vậy).

use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    path::Path,
};

use super::timecode::{decode_sony_bcd, first_number};

/// Chuỗi có trong mọi tài liệu `NonRealTimeMeta` (tên phần tử gốc).
const MARKER: &str = "NonRealTimeMeta";

/// Số byte cuối của file được đọc trước tiên (`TAIL_BYTES` của `ToolsPage.tsx`).
pub const TAIL_BYTES: u64 = 2 * 1024 * 1024;

/// Số byte tối đa lấy từ một hộp `uuid` (`1024 * 1024` trong `walkUuid`); 16 byte đầu là mã UUID của hộp.
pub const UUID_BYTES: u64 = 1024 * 1024;

/// Số hộp tối đa được duyệt qua (`iter++ < 2000` trong `walkUuid`): file không phải MP4 không làm vòng lặp chạy dài.
pub const MAX_BOXES: usize = 2000;

/// Các hộp chỉ chứa hộp con: duyệt đi vào trong thay vì nhảy qua (`meta` có xử lý riêng).
const CONTAINERS: [&[u8; 4]; 6] = [b"moov", b"trak", b"mdia", b"minf", b"stbl", b"udta"];

/// Điều đọc được từ metadata nhúng trong file video.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SonyMeta {
    /// Timecode bắt đầu `HH:MM:SS:FF` ([`start_timecode`]).
    pub tc: Option<String>,
    /// fps ([`frame_rate`]).
    pub fps: Option<f64>,
}

impl SonyMeta {
    /// Không có giá trị nào.
    fn is_empty(&self) -> bool {
        self.tc.is_none() && self.fps.is_none()
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Phân tích văn bản (`parseXMLMeta`)
// ---------------------------------------------------------------------------------------------------------------

/// Phần thân (sau tên, trước dấu `>` đầu tiên) của mọi thẻ `<name ...>` trong `text`, theo thứ tự xuất hiện. Chỉ khớp
/// đúng tên: ký tự đứng sau tên phải là khoảng trắng, `/` hoặc `>`, nên `LtcChange` không khớp `<LtcChangeTable>`.
fn tags<'a>(text: &'a str, name: &'a str) -> impl Iterator<Item = &'a str> + 'a {
    let mut from = 0;
    std::iter::from_fn(move || {
        while let Some(found) = text[from..].find('<') {
            let start = from + found + 1;
            from = start;
            let Some(after) = text[start..].strip_prefix(name) else {
                continue;
            };
            if !after.starts_with(|c: char| c.is_whitespace() || c == '/' || c == '>') {
                continue;
            }
            let end = after.find('>').unwrap_or(after.len());
            from = start + name.len() + end;
            return Some(&after[..end]);
        }
        None
    })
}

/// Giá trị không rỗng của thuộc tính `name="..."` (hoặc `name='...'`) trong phần thân của một thẻ. Tên thuộc tính phải
/// đứng sau khoảng trắng (`\sname=` của `ToolsPage.tsx`), nên `xname="1"` không phải `name`.
fn attribute<'a>(body: &'a str, name: &str) -> Option<&'a str> {
    let mut from = 0;
    while let Some(found) = body[from..].find(name) {
        let at = from + found;
        from = at + name.len();
        if !body[..at].ends_with(char::is_whitespace) {
            continue;
        }
        let Some(rest) = body[from..].strip_prefix('=') else {
            continue;
        };
        let Some(quote) = rest.chars().next().filter(|c| matches!(c, '"' | '\'')) else {
            continue;
        };
        let value = &rest[1..];
        match value.find(quote) {
            Some(end) if end > 0 => return Some(&value[..end]),
            _ => continue,
        }
    }
    None
}

/// Timecode bắt đầu: `value` của `<LtcChange status="increment">` đầu tiên giải mã được bằng
/// [`decode_sony_bcd`] (8 chữ số hex, thứ tự byte ngược).
pub fn start_timecode(text: &str) -> Option<String> {
    tags(text, "LtcChange")
        .filter(|tag| attribute(tag, "status") == Some("increment"))
        .find_map(|tag| attribute(tag, "value").and_then(decode_sony_bcd))
}

/// fps: `tcFps` của `<LtcChangeTable>` đầu tiên có số, không có thì `formatFps` ("29.97p", "25p"...) của `<VideoFrame>`
/// đầu tiên có số. `captureFps` không dùng (bản web cũng không).
pub fn frame_rate(text: &str) -> Option<f64> {
    tags(text, "LtcChangeTable")
        .find_map(|tag| attribute(tag, "tcFps").and_then(first_number))
        .or_else(|| tags(text, "VideoFrame").find_map(|tag| attribute(tag, "formatFps").and_then(first_number)))
}

/// Timecode và fps trong một đoạn văn bản (có thể lẫn dữ liệu nhị phân đã đổi thành ký tự thay thế).
pub fn parse(text: &str) -> SonyMeta {
    SonyMeta { tc: start_timecode(text), fps: frame_rate(text) }
}

// ---------------------------------------------------------------------------------------------------------------
// Đọc từ file (`extractMeta`, `walkUuid`)
// ---------------------------------------------------------------------------------------------------------------

/// Đọc tối đa `len` byte từ vị trí `offset`; ít hơn nếu file ngắn hơn. Lỗi đọc là `None`.
fn read_at(file: &mut File, offset: u64, len: u64) -> Option<Vec<u8>> {
    file.seek(SeekFrom::Start(offset)).ok()?;
    let mut bytes = Vec::new();
    Read::take(file, len).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

/// `read_at` đòi đủ `N` byte.
fn read_exact_at<const N: usize>(file: &mut File, offset: u64) -> Option<[u8; N]> {
    read_at(file, offset, N as u64)?.try_into().ok()
}

/// Phân tích `bytes` nếu có chuỗi đánh dấu (dữ liệu hỏng UTF-8 được thay bằng ký tự thay thế, không làm hỏng việc tìm).
fn parse_bytes(bytes: &[u8]) -> Option<SonyMeta> {
    let text = String::from_utf8_lossy(bytes);
    if !text.contains(MARKER) {
        return None;
    }
    Some(parse(&text)).filter(|meta| !meta.is_empty())
}

/// Duyệt các hộp MP4 từ đầu file, trả về giá trị của hộp `uuid` đầu tiên có tài liệu `NonRealTimeMeta` (`walkUuid`).
fn walk_boxes(file: &mut File, size: u64) -> Option<SonyMeta> {
    let mut offset: u64 = 0;
    for _ in 0..MAX_BOXES {
        let header = read_exact_at::<8>(file, offset)?;
        let mut length = u64::from(u32::from_be_bytes([header[0], header[1], header[2], header[3]]));
        let kind = [header[4], header[5], header[6], header[7]];
        let mut header_len = 8;
        match length {
            // Kích thước 64 bit nằm ngay sau tên hộp.
            1 => {
                length = u64::from_be_bytes(read_exact_at::<8>(file, offset + 8)?);
                header_len = 16;
            }
            // Hộp kéo dài tới hết file.
            0 => length = size.saturating_sub(offset),
            _ => {}
        }
        if length < header_len {
            return None;
        }
        let next = offset.saturating_add(length);
        if &kind == b"uuid" {
            let payload = read_at(file, offset + header_len, (length - header_len).min(UUID_BYTES))?;
            if let Some(meta) = parse_bytes(&payload) {
                return Some(meta);
            }
            offset = next;
        } else if CONTAINERS.contains(&&kind) {
            offset += header_len;
        } else if &kind == b"meta" {
            offset += header_len;
            // `meta` của ISO là hộp đầy đủ: 4 byte phiên bản/cờ (số 0) đứng trước các hộp con; `meta` của QuickTime thì
            // không, và hộp con đầu tiên không bao giờ có kích thước 0.
            if read_exact_at::<4>(file, offset) == Some([0; 4]) {
                offset += 4;
            }
        } else {
            offset = next;
        }
    }
    None
}

/// Mở file và biết kích thước của nó.
fn open(path: &Path) -> io::Result<(File, u64)> {
    let file = File::open(path)?;
    let size = file.metadata()?.len();
    Ok((file, size))
}

/// Kết quả đọc metadata nhúng của một file, kèm lý do khi không có giá trị nào (để báo cho người dùng biết vì sao một clip
/// phải dùng timecode mặc định thay vì lẳng lặng bỏ qua).
#[derive(Clone, Debug, PartialEq)]
pub enum Embedded {
    /// Có tài liệu `NonRealTimeMeta` với ít nhất một giá trị.
    Found(SonyMeta),
    /// Đọc được file nhưng không có tài liệu `NonRealTimeMeta` (clip không phải của Sony, hoặc đã bị xuất lại), hoặc tài
    /// liệu không có giá trị nào.
    NoMetadata,
    /// Không mở được file hoặc không biết được kích thước của nó: lời của hệ điều hành (hết quyền, file đang bị khoá, đường
    /// dẫn sai...). Các lỗi đọc giữa chừng không tách riêng: chúng cũng cho kết quả `NoMetadata`.
    Unreadable(String),
}

/// `extractMeta(file)` kèm lý do: timecode và fps trong metadata nhúng của file video.
pub fn inspect(path: &Path) -> Embedded {
    let (mut file, size) = match open(path) {
        Ok(opened) => opened,
        Err(e) => return Embedded::Unreadable(e.to_string()),
    };
    match read_at(&mut file, size.saturating_sub(TAIL_BYTES), TAIL_BYTES)
        .and_then(|tail| parse_bytes(&tail))
        .or_else(|| walk_boxes(&mut file, size))
    {
        Some(meta) => Embedded::Found(meta),
        None => Embedded::NoMetadata,
    }
}

/// `extractMeta(file)`: timecode và fps trong metadata nhúng của file video; file không đọc được hay không có tài liệu
/// `NonRealTimeMeta` (hoặc tài liệu không có giá trị nào) thì không có gì.
pub fn read(path: &Path) -> SonyMeta {
    match inspect(path) {
        Embedded::Found(meta) => meta,
        Embedded::NoMetadata | Embedded::Unreadable(_) => SonyMeta::default(),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    /// Tài liệu như camera Sony ghi (rút gọn): timecode bắt đầu 00:01:00:00, bảng LTC ở 25 fps, định dạng 25p.
    fn nrt(tc_fps: &str, format_fps: &str) -> String {
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <NonRealTimeMeta xmlns=\"urn:schemas-professionalDisc:nonRealTimeMeta:ver.2.00\" lastUpdate=\"2022-05-01T10:20:30+09:00\">\n\
             <Duration value=\"250\"/>\n\
             <LtcChangeTable tcFps=\"{tc_fps}\" halfStep=\"false\">\n\
             <LtcChange frameCount=\"0\" value=\"00000100\" status=\"increment\"/>\n\
             <LtcChange frameCount=\"249\" value=\"24590100\" status=\"end\"/>\n\
             </LtcChangeTable>\n\
             <VideoFormat><VideoFrame videoCodec=\"AVC_3840_2160_HP@L51\" captureFps=\"{format_fps}\" formatFps=\"{format_fps}\"/></VideoFormat>\n\
             </NonRealTimeMeta>"
        )
    }

    fn found(tc: &str, fps: f64) -> SonyMeta {
        SonyMeta { tc: Some(tc.to_string()), fps: Some(fps) }
    }

    // ----- phân tích văn bản -------------------------------------------------------------------------------------

    #[test]
    fn a_sony_document_gives_its_timecode_and_frame_rate() {
        assert_eq!(parse(&nrt("25", "25p")), found("00:01:00:00", 25.0));
        assert_eq!(parse(""), SonyMeta::default());
        assert_eq!(parse("không có thẻ nào"), SonyMeta::default());
    }

    #[test]
    fn the_timecode_is_the_first_increment_row_that_decodes() {
        let rows = |body: &str| format!("<LtcChangeTable tcFps=\"25\">{body}</LtcChangeTable>");
        let tc = |body: &str| start_timecode(&rows(body));
        // Chỉ dòng `increment` tính; thứ tự byte ngược: 24 59 30 12 là 12:30:59:24.
        assert_eq!(tc(r#"<LtcChange value="24593012" status="increment"/>"#).as_deref(), Some("12:30:59:24"));
        assert_eq!(tc(r#"<LtcChange value="24593012" status="end"/>"#), None);
        assert_eq!(tc(r#"<LtcChange value="24593012"/>"#), None);
        assert_eq!(tc(r#"<LtcChange status="increment"/>"#), None);
        // Thứ tự thuộc tính không quan trọng; nháy đơn cũng được.
        assert_eq!(
            tc(r#"<LtcChange status='increment' frameCount='0' value='00000100'/>"#).as_deref(),
            Some("00:01:00:00")
        );
        // Dòng không giải mã được (ngắn, ngoài giới hạn) bị bỏ qua, dòng hợp lệ đầu tiên sau đó thắng.
        let skipped = tc(concat!(
            r#"<LtcChange value="0000" status="increment"/>"#,
            r#"<LtcChange value="00006000" status="increment"/>"#,
            r#"<LtcChange value="00000100" status="increment"/>"#,
            r#"<LtcChange value="00000200" status="increment"/>"#,
        ));
        assert_eq!(skipped.as_deref(), Some("00:01:00:00"));
        // Dòng `end` đứng trước không chặn dòng `increment`.
        let after_end = tc(concat!(
            r#"<LtcChange value="00000900" status="end"/>"#,
            r#"<LtcChange value="00000100" status="increment"/>"#,
        ));
        assert_eq!(after_end.as_deref(), Some("00:01:00:00"));
        assert_eq!(tc(""), None);
    }

    #[test]
    fn the_ltc_table_itself_is_not_a_row() {
        // `<LtcChange` là tiền tố của `<LtcChangeTable`: thẻ bảng không được coi là một dòng.
        let text = r#"<LtcChangeTable status="increment" value="00000100" tcFps="25"></LtcChangeTable>"#;
        assert_eq!(start_timecode(text), None);
        assert_eq!(frame_rate(text), Some(25.0));
        // Thẻ tên dài hơn không khớp tên ngắn, và ngược lại.
        assert_eq!(tags("<VideoFrames a='1'><VideoFrame b='2'/>", "VideoFrame").collect::<Vec<_>>(), [" b='2'/"]);
    }

    #[test]
    fn the_frame_rate_prefers_the_ltc_table_like_the_web_tool() {
        // `tcFps` đứng trước `formatFps`, kể cả khi hai số khác nhau (29.97 ghi là 30 trong bảng LTC).
        assert_eq!(frame_rate(&nrt("30", "29.97p")), Some(30.0));
        assert_eq!(frame_rate(&nrt("24", "23.98p")), Some(24.0));
        // Không có bảng LTC (hoặc không có `tcFps`) thì dùng `formatFps`.
        let format_only = r#"<VideoFormat><VideoFrame formatFps="29.97p"/></VideoFormat>"#;
        assert_eq!(frame_rate(format_only), Some(29.97));
        let table_without_fps = r#"<LtcChangeTable halfStep="false"/><VideoFrame formatFps="59.94p"/>"#;
        assert_eq!(frame_rate(table_without_fps), Some(59.94));
        // `tcFps` không phải số: coi như không có, rơi về `formatFps`.
        let broken = r#"<LtcChangeTable tcFps="abc"/><VideoFrame formatFps="50p"/>"#;
        assert_eq!(frame_rate(broken), Some(50.0));
        // Thẻ đầu tiên không có thuộc tính thì thẻ sau được thử.
        assert_eq!(frame_rate(r#"<VideoFrame a="1"/><VideoFrame formatFps="25p"/>"#), Some(25.0));
        // `captureFps` không dùng.
        assert_eq!(frame_rate(r#"<VideoFrame captureFps="50p"/>"#), None);
        assert_eq!(frame_rate(""), None);
    }

    #[test]
    fn the_frame_rate_text_keeps_only_the_number() {
        for (text, expected) in [
            ("25p", 25.0),
            ("29.97p", 29.97),
            ("23.98p", 23.98),
            ("59.94p", 59.94),
            ("119.88p", 119.88),
            ("25", 25.0),
            ("60i", 60.0),
        ] {
            assert_eq!(frame_rate(&format!(r#"<VideoFrame formatFps="{text}"/>"#)), Some(expected), "{text}");
        }
        assert_eq!(frame_rate(r#"<VideoFrame formatFps="p"/>"#), None);
    }

    #[test]
    fn attributes_follow_the_scanner_rules() {
        assert_eq!(attribute(r#" a="1" b="2""#, "b"), Some("2"));
        assert_eq!(attribute(r#" a="1" b='2'"#, "b"), Some("2"));
        assert_eq!(attribute(r#" a="1""#, "b"), None);
        // Tên phải đứng sau khoảng trắng và theo ngay bởi `=` rồi dấu nháy.
        assert_eq!(attribute(r#" xb="1""#, "b"), None);
        assert_eq!(attribute(r#" b = "1""#, "b"), None);
        assert_eq!(attribute(r#" b=1"#, "b"), None);
        assert_eq!(attribute(r#"b="1""#, "b"), None);
        assert_eq!(attribute("\tb=\"1\"", "b"), Some("1"));
        // Giá trị rỗng hoặc thiếu dấu nháy đóng không dùng được; lần xuất hiện sau được thử tiếp.
        assert_eq!(attribute(r#" b="""#, "b"), None);
        assert_eq!(attribute(r#" b="1"#, "b"), None);
        assert_eq!(attribute(r#" b="" b="2""#, "b"), Some("2"));
        assert_eq!(attribute(r#" xb="1" b="2""#, "b"), Some("2"));
        // `b=1` nằm trong giá trị của thuộc tính khác nhưng không có dấu nháy nên cũng không khớp.
        assert_eq!(attribute(r#" a=" b=1""#, "b"), None);
    }

    #[test]
    fn tags_are_found_between_binary_noise() {
        let mut text = String::from("\u{FFFD}\u{FFFD}< <LtcChange x \u{FFFD}<<>>");
        text.push_str(&nrt("25", "25p"));
        text.push_str("\u{FFFD}<LtcChangeTable");
        assert_eq!(parse(&text), found("00:01:00:00", 25.0));
        // Thẻ không đóng ở cuối văn bản vẫn có phần thân đến hết.
        assert_eq!(tags("<A b=\"1\"", "A").collect::<Vec<_>>(), [" b=\"1\""]);
        assert_eq!(tags("<A", "A").count(), 0, "sau tên phải có khoảng trắng, `/` hoặc `>`");
        assert_eq!(tags("<A>", "A").collect::<Vec<_>>(), [""]);
    }

    // ----- đọc từ file -------------------------------------------------------------------------------------------

    /// Một hộp MP4: kích thước 32 bit, tên, rồi nội dung.
    fn mp4_box(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
        let mut bytes = ((payload.len() + 8) as u32).to_be_bytes().to_vec();
        bytes.extend_from_slice(kind);
        bytes.extend_from_slice(payload);
        bytes
    }

    /// Hộp `uuid` như Sony ghi: 16 byte mã rồi văn bản XML.
    fn uuid_box(xml: &str) -> Vec<u8> {
        let mut payload = vec![0x5A; 16];
        payload.extend_from_slice(xml.as_bytes());
        mp4_box(b"uuid", &payload)
    }

    fn ftyp() -> Vec<u8> {
        mp4_box(b"ftyp", b"XAVC\0\0\0\0XAVCmp42")
    }

    fn mdat(len: usize) -> Vec<u8> {
        mp4_box(b"mdat", &vec![0xA7; len])
    }

    fn file_of(parts: &[Vec<u8>]) -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("C0001.MP4");
        fs::write(&path, parts.concat()).unwrap();
        (dir, path)
    }

    #[test]
    fn the_document_at_the_end_of_the_file_is_read() {
        let (_dir, path) = file_of(&[ftyp(), mdat(1000), nrt("25", "25p").into_bytes()]);
        assert_eq!(read(&path), found("00:01:00:00", 25.0));
        // Dữ liệu thừa sau tài liệu, và tài liệu nằm trong một hộp `uuid` ở cuối.
        let (_dir, path) = file_of(&[ftyp(), mdat(1000), uuid_box(&nrt("30", "29.97p")), vec![0; 300]]);
        assert_eq!(read(&path), found("00:01:00:00", 30.0));
    }

    #[test]
    fn only_the_last_two_mebibytes_are_searched_before_the_boxes_are_walked() {
        let tail = usize::try_from(TAIL_BYTES).unwrap();
        // Tài liệu nằm trước phần đuôi và không nằm trong hộp nào: không ai tìm thấy.
        let (_dir, path) = file_of(&[nrt("25", "25p").into_bytes(), vec![0xFF; tail + 1000]]);
        assert_eq!(read(&path), SonyMeta::default());
        // Cũng là tài liệu trần nhưng nằm trọn trong phần đuôi.
        let (_dir, path) = file_of(&[vec![0xFF; tail + 1000], nrt("25", "25p").into_bytes()]);
        assert_eq!(read(&path), found("00:01:00:00", 25.0));
        // Ranh giới chính xác: đoạn ngắn này chỉ có giá trị nếu thẻ `<VideoFrame` còn nguyên, nên nó nằm trong phần đuôi
        // khi bắt đầu đúng ở byte thứ `TAIL_BYTES` tính từ cuối file, và mất khi lệch một byte.
        let doc = br#"<VideoFrame formatFps="25p"/><NonRealTimeMeta/>"#.to_vec();
        let exact = [vec![0xFF; 5000], doc.clone(), vec![0xFF; tail - doc.len()]];
        let (_dir, path) = file_of(&exact);
        assert_eq!(read(&path), SonyMeta { tc: None, fps: Some(25.0) });
        let one_more = [vec![0xFF; 5000], doc.clone(), vec![0xFF; tail - doc.len() + 1]];
        let (_dir, path) = file_of(&one_more);
        assert_eq!(read(&path), SonyMeta::default());
    }

    #[test]
    fn a_uuid_box_before_a_large_mdat_is_found_by_walking_the_boxes() {
        let tail = usize::try_from(TAIL_BYTES).unwrap();
        // `moov` nằm trước `mdat` (kiểu faststart), trong `udta`, và phần đuôi chỉ toàn dữ liệu video.
        let udta = mp4_box(b"udta", &uuid_box(&nrt("25", "25p")));
        let (_dir, path) = file_of(&[ftyp(), mp4_box(b"moov", &udta), mdat(tail + 5000)]);
        assert_eq!(read(&path), found("00:01:00:00", 25.0));
        // Hộp `uuid` ở ngay mức trên cùng.
        let (_dir, path) = file_of(&[ftyp(), uuid_box(&nrt("25", "25p")), mdat(tail + 5000)]);
        assert_eq!(read(&path), found("00:01:00:00", 25.0));
    }

    #[test]
    fn the_walk_reaches_a_moov_box_after_a_huge_mdat_and_goes_down_every_container() {
        let tail = usize::try_from(TAIL_BYTES).unwrap();
        // `moov` sau `mdat`, tài liệu nằm đầu `moov` còn phần sau là khoảng trống lớn hơn phần đuôi: chỉ đi qua các hộp mới
        // thấy được. Tài liệu nằm sâu trong `trak/mdia/minf/stbl` để đi qua cả sáu loại hộp chứa.
        let deep = [b"trak", b"mdia", b"minf", b"stbl"]
            .iter()
            .rev()
            .fold(uuid_box(&nrt("25", "25p")), |inner, kind| mp4_box(kind, &inner));
        let moov = mp4_box(b"moov", &[deep, mp4_box(b"free", &vec![0; tail + 100])].concat());
        let (_dir, path) = file_of(&[ftyp(), mdat(5000), moov]);
        assert_eq!(read(&path), found("00:01:00:00", 25.0));
    }

    #[test]
    fn boxes_that_are_not_containers_are_skipped_whole() {
        // Hộp lạ chứa đúng chuỗi của một hộp con `uuid` giả: không được đi vào bên trong.
        let decoy = mp4_box(b"free", &uuid_box(&nrt("99", "99p")));
        let tail = usize::try_from(TAIL_BYTES).unwrap();
        let (_dir, path) = file_of(&[ftyp(), decoy, uuid_box(&nrt("25", "25p")), mdat(tail + 10)]);
        assert_eq!(read(&path), found("00:01:00:00", 25.0));
    }

    #[test]
    fn an_iso_meta_box_is_entered_after_its_four_version_bytes() {
        let tail = usize::try_from(TAIL_BYTES).unwrap();
        let hdlr = mp4_box(b"hdlr", &[0x11; 24]);
        // `meta` của ISO: 4 byte phiên bản/cờ rồi hộp con `hdlr`, rồi hộp `uuid` cần tìm nằm trong `meta`.
        let iso_meta = mp4_box(b"meta", &[vec![0; 4], hdlr.clone(), uuid_box(&nrt("25", "25p"))].concat());
        let udta = mp4_box(b"udta", &iso_meta);
        let (_dir, path) = file_of(&[ftyp(), mp4_box(b"moov", &udta), mdat(tail + 10)]);
        assert_eq!(read(&path), found("00:01:00:00", 25.0));
        // Hộp `uuid` đứng sau `meta` (anh em của `meta`) cũng tìm thấy.
        let empty_meta = mp4_box(b"meta", &[vec![0; 4], hdlr].concat());
        let udta = mp4_box(b"udta", &[empty_meta, uuid_box(&nrt("30", "29.97p"))].concat());
        let (_dir, path) = file_of(&[ftyp(), mp4_box(b"moov", &udta), mdat(tail + 10)]);
        assert_eq!(read(&path), found("00:01:00:00", 30.0));
    }

    #[test]
    fn a_quicktime_meta_box_has_no_version_bytes() {
        let tail = usize::try_from(TAIL_BYTES).unwrap();
        // `meta` của QuickTime không có 4 byte đó: hộp con đi liền sau tên (kích thước của `hdlr` khác 0).
        let hdlr = mp4_box(b"hdlr", &[0x11; 24]);
        let qt_meta = mp4_box(b"meta", &[hdlr.clone(), uuid_box(&nrt("24", "24p"))].concat());
        let (_dir, path) = file_of(&[ftyp(), mp4_box(b"moov", &mp4_box(b"udta", &qt_meta)), mdat(tail + 10)]);
        assert_eq!(read(&path), found("00:01:00:00", 24.0));
        let empty_qt_meta = mp4_box(b"meta", &hdlr);
        let udta = mp4_box(b"udta", &[empty_qt_meta, uuid_box(&nrt("50", "50p"))].concat());
        let (_dir, path) = file_of(&[ftyp(), mp4_box(b"moov", &udta), mdat(tail + 10)]);
        assert_eq!(read(&path), found("00:01:00:00", 50.0));
    }

    #[test]
    fn large_size_boxes_are_stepped_over() {
        let tail = usize::try_from(TAIL_BYTES).unwrap();
        // Hộp kích thước 64 bit: kích thước 1, tên, rồi 8 byte kích thước thật (gồm cả 16 byte đầu hộp).
        let payload = vec![0x33; 400];
        let mut large = 1u32.to_be_bytes().to_vec();
        large.extend_from_slice(b"free");
        large.extend_from_slice(&(payload.len() as u64 + 16).to_be_bytes());
        large.extend_from_slice(&payload);
        let (_dir, path) = file_of(&[ftyp(), large, uuid_box(&nrt("25", "25p")), mdat(tail + 10)]);
        assert_eq!(read(&path), found("00:01:00:00", 25.0));
        // Hộp chứa cũng có thể dùng kích thước 64 bit: các hộp con bắt đầu sau 16 byte đầu hộp, không phải 8.
        let inner = mp4_box(b"udta", &uuid_box(&nrt("30", "29.97p")));
        let mut large_moov = 1u32.to_be_bytes().to_vec();
        large_moov.extend_from_slice(b"moov");
        large_moov.extend_from_slice(&(inner.len() as u64 + 16).to_be_bytes());
        large_moov.extend_from_slice(&inner);
        let (_dir, path) = file_of(&[ftyp(), large_moov, mdat(tail + 10)]);
        assert_eq!(read(&path), found("00:01:00:00", 30.0));
    }

    #[test]
    fn a_box_that_runs_to_the_end_of_the_file_ends_the_walk() {
        let tail = usize::try_from(TAIL_BYTES).unwrap();
        // `mdat` kích thước 0 là hộp kéo dài tới hết file: không còn gì để đọc sau nó (tài liệu bên trong thì phần đuôi
        // cũng không thấy vì nằm trước phần đuôi).
        let mut open_mdat = 0u32.to_be_bytes().to_vec();
        open_mdat.extend_from_slice(b"mdat");
        open_mdat.extend_from_slice(&uuid_box(&nrt("25", "25p")));
        open_mdat.extend_from_slice(&vec![0x44; tail + 10]);
        let (_dir, path) = file_of(&[ftyp(), open_mdat]);
        assert_eq!(read(&path), SonyMeta::default());
    }

    #[test]
    fn a_document_without_values_does_not_stop_the_search() {
        let tail = usize::try_from(TAIL_BYTES).unwrap();
        let empty = "<NonRealTimeMeta xmlns=\"urn:x\"><Duration value=\"1\"/></NonRealTimeMeta>";
        // Hộp `uuid` đầu có chuỗi đánh dấu nhưng không có giá trị: hộp sau vẫn được đọc.
        let (_dir, path) = file_of(&[ftyp(), uuid_box(empty), uuid_box(&nrt("25", "25p")), mdat(tail + 10)]);
        assert_eq!(read(&path), found("00:01:00:00", 25.0));
        // Phần đuôi có chuỗi đánh dấu nhưng không có giá trị: vẫn duyệt hộp để tìm tài liệu đầy đủ ở trước.
        let udta = mp4_box(b"udta", &uuid_box(&nrt("30", "29.97p")));
        let (_dir, path) = file_of(&[ftyp(), mp4_box(b"moov", &udta), mdat(tail + 10), empty.as_bytes().to_vec()]);
        assert_eq!(read(&path), found("00:01:00:00", 30.0));
        // Chỉ có tài liệu rỗng thì không có gì.
        let (_dir, path) = file_of(&[ftyp(), uuid_box(empty), mdat(100)]);
        assert_eq!(read(&path), SonyMeta::default());
    }

    #[test]
    fn text_without_the_marker_is_not_a_document() {
        // Có thẻ nhưng không có chuỗi `NonRealTimeMeta`: không phải tài liệu của Sony, ở cuối file lẫn trong hộp `uuid`.
        let loose = br#"<LtcChange value="24593012" status="increment"/><VideoFrame formatFps="25p"/>"#.to_vec();
        let (_dir, path) = file_of(&[ftyp(), mdat(100), loose.clone()]);
        assert_eq!(read(&path), SonyMeta::default());
        let tail = usize::try_from(TAIL_BYTES).unwrap();
        let (_dir, path) = file_of(&[ftyp(), mp4_box(b"uuid", &loose), mdat(tail + 10)]);
        assert_eq!(read(&path), SonyMeta::default());
    }

    #[test]
    fn the_end_of_the_file_is_searched_before_the_boxes() {
        let tail = usize::try_from(TAIL_BYTES).unwrap();
        // Hai tài liệu khác nhau: một trong hộp `uuid` ở đầu file, một nằm ở cuối file. Giống bản web, cuối file thắng.
        let layout = [ftyp(), uuid_box(&nrt("30", "29.97p")), mdat(tail + 10), nrt("24", "24p").into_bytes()];
        let (_dir, path) = file_of(&layout);
        assert_eq!(read(&path), found("00:01:00:00", 24.0));
    }

    #[test]
    fn the_limits_are_the_ones_of_the_web_tool() {
        // `TAIL_BYTES = 2 * 1024 * 1024`, `cap = Math.min(sz - hLen, 1024 * 1024)` và `iter++ < 2000` trong `ToolsPage.tsx`.
        assert_eq!(TAIL_BYTES, 2 * 1024 * 1024);
        assert_eq!(UUID_BYTES, 1024 * 1024);
        assert_eq!(MAX_BOXES, 2000);
    }

    #[test]
    fn a_normal_number_of_boxes_never_hits_the_bound() {
        let tail = usize::try_from(TAIL_BYTES).unwrap();
        // Một file MP4 thật có vài chục hộp; một nghìn hộp trước tài liệu vẫn tìm thấy.
        let many = vec![mp4_box(b"free", &[0; 4]); 1000].concat();
        let (_dir, path) = file_of(&[ftyp(), many, uuid_box(&nrt("25", "25p")), mdat(tail + 10)]);
        assert_eq!(read(&path), found("00:01:00:00", 25.0));
    }

    #[test]
    fn a_partial_result_is_kept_when_only_one_value_exists() {
        let only_fps = "<NonRealTimeMeta><VideoFrame formatFps=\"50p\"/></NonRealTimeMeta>";
        let (_dir, path) = file_of(&[ftyp(), mdat(100), only_fps.as_bytes().to_vec()]);
        assert_eq!(read(&path), SonyMeta { tc: None, fps: Some(50.0) });
        let only_tc = "<NonRealTimeMeta><LtcChange value=\"00000100\" status=\"increment\"/></NonRealTimeMeta>";
        let (_dir, path) = file_of(&[ftyp(), mdat(100), only_tc.as_bytes().to_vec()]);
        assert_eq!(read(&path), SonyMeta { tc: Some("00:01:00:00".to_string()), fps: None });
    }

    #[test]
    fn unreadable_and_broken_files_give_nothing() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(read(&dir.path().join("khong_co.mp4")), SonyMeta::default());
        assert_eq!(read(dir.path()), SonyMeta::default(), "thư mục không đọc như file");
        let empty = dir.path().join("empty.mp4");
        fs::write(&empty, b"").unwrap();
        assert_eq!(read(&empty), SonyMeta::default());
        // Đầu hộp bị cắt, kích thước nhỏ hơn đầu hộp, kích thước vượt quá file.
        for bytes in [
            vec![0, 0, 0],
            vec![0, 0, 0, 5, b'u', b'u', b'i', b'd'],
            vec![0xFF, 0xFF, 0xFF, 0xF0, b'm', b'd', b'a', b't', 1, 2, 3],
            vec![0, 0, 0, 1, b'f', b'r', b'e', b'e', 0, 0],
        ] {
            let path = dir.path().join("broken.mp4");
            fs::write(&path, &bytes).unwrap();
            assert_eq!(read(&path), SonyMeta::default(), "{bytes:?}");
        }
        // Kích thước 64 bit nhỏ hơn đầu hộp.
        let mut small_large = 1u32.to_be_bytes().to_vec();
        small_large.extend_from_slice(b"free");
        small_large.extend_from_slice(&3u64.to_be_bytes());
        let path = dir.path().join("small.mp4");
        fs::write(&path, &small_large).unwrap();
        assert_eq!(read(&path), SonyMeta::default());
    }

    #[test]
    fn only_the_first_uuid_bytes_of_a_box_are_searched() {
        let tail = usize::try_from(TAIL_BYTES).unwrap();
        let limit = usize::try_from(UUID_BYTES).unwrap();
        // Tài liệu nằm sau `UUID_BYTES` byte đầu của hộp `uuid`: không thấy. Hộp này lớn hơn phần đuôi nên phần đuôi cũng
        // không chứa nó, mà `mdat` theo sau thì rất lớn.
        let xml = nrt("25", "25p");
        let mut inside = vec![0x5A; limit + 1000];
        inside.extend_from_slice(xml.as_bytes());
        inside.extend_from_slice(&vec![0x5A; tail + 1000]);
        let (_dir, path) = file_of(&[ftyp(), mp4_box(b"uuid", &inside), mdat(tail + 10)]);
        assert_eq!(read(&path), SonyMeta::default());
        // Cùng tài liệu nhưng nằm trong `UUID_BYTES` byte đầu thì thấy.
        let mut inside = vec![0x5A; limit - xml.len() - 100];
        inside.extend_from_slice(xml.as_bytes());
        inside.extend_from_slice(&vec![0x5A; tail + 1000]);
        let (_dir, path) = file_of(&[ftyp(), mp4_box(b"uuid", &inside), mdat(tail + 10)]);
        assert_eq!(read(&path), found("00:01:00:00", 25.0));
    }

    #[test]
    fn the_walk_is_bounded_by_the_number_of_boxes() {
        let tail = usize::try_from(TAIL_BYTES).unwrap();
        let frees = |count: usize| vec![mp4_box(b"free", &[]); count].concat();
        let layout = |count: usize| [ftyp(), frees(count), uuid_box(&nrt("25", "25p")), mdat(tail + 10)];
        // `ftyp` là hộp thứ nhất, nên còn chỗ cho MAX_BOXES - 2 hộp `free` trước hộp `uuid`.
        let (_dir, path) = file_of(&layout(MAX_BOXES - 2));
        assert_eq!(read(&path), found("00:01:00:00", 25.0));
        let (_dir, path) = file_of(&layout(MAX_BOXES - 1));
        assert_eq!(read(&path), SonyMeta::default());
    }

    // ----- file thật và lý do không có giá trị ----------------------------------------------------------------------

    /// Đoạn clip thật của Sony ILCE-7C (C6410.MP4: 3840x2160 25p, 1 giây, timecode đầu 04:37:55:10): đủ các hộp của file
    /// gốc (`ftyp`, `uuid`, `mdat` kích thước 64 bit, `moov` ba track, rồi hộp `meta` kiểu ISO với `hdlr` "nrtm" và hộp
    /// `xml ` ở cuối file); chỉ phần dữ liệu video của `mdat` bị cắt còn 16 byte.
    const REAL_CLIP: &[u8] = include_bytes!("../../../tests/data/ilce7c_trimmed.mp4");

    /// Chỗ `mdat` của [`REAL_CLIP`]: hai hộp đứng trước nó (`ftyp` 28 byte, `uuid` 148 byte) rồi hộp 32 byte; phần còn lại
    /// là `moov` và `meta`.
    const REAL_CLIP_BEFORE_MDAT: usize = 28 + 148;
    const REAL_CLIP_AFTER_MDAT: usize = REAL_CLIP_BEFORE_MDAT + 32;

    #[test]
    fn a_real_a7c_clip_gives_its_timecode_and_frame_rate() {
        let (_dir, path) = file_of(&[REAL_CLIP.to_vec()]);
        assert_eq!(read(&path), found("04:37:55:10", 25.0));
        assert_eq!(inspect(&path), Embedded::Found(found("04:37:55:10", 25.0)));
    }

    #[test]
    fn a_real_a7c_clip_with_a_large_mdat_is_read_from_its_tail() {
        // Cùng các hộp như file gốc dài 8 MB (`mdat` lớn hơn phần đuôi 2 MiB, kích thước 64 bit): tài liệu nằm trong hộp
        // `meta` ở cuối file nên phần đuôi có nó, còn `mdat` thì không cần đọc.
        let tail = usize::try_from(TAIL_BYTES).unwrap();
        let payload = 3 * tail;
        let mut mdat = 1u32.to_be_bytes().to_vec();
        mdat.extend_from_slice(b"mdat");
        mdat.extend_from_slice(&((payload + 16) as u64).to_be_bytes());
        mdat.extend_from_slice(&vec![0xA7; payload]);
        let before = REAL_CLIP[..REAL_CLIP_BEFORE_MDAT].to_vec();
        let after = REAL_CLIP[REAL_CLIP_AFTER_MDAT..].to_vec();
        let (_dir, path) = file_of(&[before, mdat, after]);
        assert_eq!(read(&path), found("04:37:55:10", 25.0));
    }

    #[test]
    fn inspect_says_why_nothing_was_found() {
        let dir = tempfile::tempdir().unwrap();
        // Không mở được file: lời của hệ điều hành.
        match inspect(&dir.path().join("khong_co.mp4")) {
            Embedded::Unreadable(why) => assert!(!why.is_empty()),
            other => panic!("{other:?}"),
        }
        // Đọc được nhưng không có tài liệu (clip không phải của Sony), và file rỗng.
        let (_dir, path) = file_of(&[ftyp(), mdat(1000)]);
        assert_eq!(inspect(&path), Embedded::NoMetadata);
        let (_dir, path) = file_of(&[]);
        assert_eq!(inspect(&path), Embedded::NoMetadata);
        // Có chuỗi đánh dấu nhưng không có giá trị nào: cũng là không có metadata.
        let (_dir, path) = file_of(&[ftyp(), mdat(100), b"<NonRealTimeMeta/>".to_vec()]);
        assert_eq!(inspect(&path), Embedded::NoMetadata);
        // Có tài liệu, nằm ở cuối file hoặc phải duyệt hộp mới thấy.
        let (_dir, path) = file_of(&[ftyp(), mdat(100), nrt("25", "25p").into_bytes()]);
        assert_eq!(inspect(&path), Embedded::Found(found("00:01:00:00", 25.0)));
        let tail = usize::try_from(TAIL_BYTES).unwrap();
        let udta = mp4_box(b"udta", &uuid_box(&nrt("30", "29.97p")));
        let (_dir, path) = file_of(&[ftyp(), mp4_box(b"moov", &udta), mdat(tail + 5000)]);
        assert_eq!(inspect(&path), Embedded::Found(found("00:01:00:00", 30.0)));
    }

    #[test]
    fn files_that_are_not_mp4_give_nothing() {
        let dir = tempfile::tempdir().unwrap();
        // MXF, AVI, MKV... không phải hộp MP4: các "kích thước" lớn đưa vị trí ra ngoài file ngay, vòng lặp dừng sớm.
        for head in [
            vec![0x06, 0x0E, 0x2B, 0x34, 0x02, 0x05, 0x01, 0x01, 0, 0, 0, 0],
            b"RIFF\x24\x00\x00\x00AVI LIST".to_vec(),
            vec![0x1A, 0x45, 0xDF, 0xA3, 0x9F, 0x42, 0x86, 0x81, 1],
        ] {
            let path = dir.path().join("other.bin");
            fs::write(&path, [head, vec![0x11; 5000]].concat()).unwrap();
            assert_eq!(read(&path), SonyMeta::default());
        }
    }
}
