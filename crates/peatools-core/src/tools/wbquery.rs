//! Yêu cầu White Balance RÚT GỌN gửi `c1_to_xmp.php` (tab C1 → XMP Mix khi có tick White Balance).
//!
//! Server chỉ được hỏi đúng một việc: đổi vector `WhiteBalance` của từng file `.cos` thành Temperature/Tint (bảng quy đổi
//! nằm ở server). Mọi thông số khác đều tính ngay trên máy (`c1sync::convert`) và app chỉ đọc lại Temperature/Tint trong
//! XMP mà server trả về (`c1sync::process_with_server_wb`). Vì vậy yêu cầu không cần mang cả file `.cos` (vài KB mỗi file)
//! lẫn cả XMP mẫu (hàng chục KB), và phản hồi cũng không cần nhân bản cả XMP mẫu cho từng file:
//!
//! - mỗi `.cos` được rút còn đúng mục `WhiteBalance` mà server sẽ dùng ([`slim_cos`]);
//! - XMP mẫu được rút còn hai thuộc tính `crs:Temperature` và `crs:Tint` ([`slim_template`]);
//! - chỉ bật ô White Balance, các ô tick và ô bù trừ khác để trung tính ([`request_json`]).
//!
//! `c1_to_xmp.php` giữ nguyên, không cần sửa gì để nhận yêu cầu này: server đọc `.cos` bằng XPath `.//DL/E`, `.//AL/E`,
//! `.//SL/E` (lớp sau ghi đè lớp trước) và thay giá trị bằng biểu thức chính quy trên văn bản XMP, nên bản rút gọn cho ra
//! đúng Temperature/Tint như bản đầy đủ. Lô cỡ nghìn file từng làm thân request vượt `post_max_size` (mặc định 8 MB) của
//! PHP; khi đó PHP bỏ cả `$_POST` và server chỉ báo "Không nhận được dữ liệu batch_json". Với yêu cầu rút gọn, thân
//! request chỉ còn khoảng 200 byte mỗi file.
//!
//! Nguyên tắc an toàn: gặp bất cứ file `.cos` nào mà ở máy không chắc tái hiện đúng cách server đọc (không phải XML, có
//! DTD, khai báo bảng mã khác UTF-8...), file đó được gửi NGUYÊN VĂN để server xử lý như trước.

use roxmltree::{Document, Node};

use super::{
    convert::{BatchItem, C1Checks, C1Mode, C1Offsets, batch_json},
    preset::{self, PresetError},
};
use crate::pycompat;

/// Thân request (đã mã hoá form) lớn nhất mà app chịu gửi. Thấp hơn `post_max_size` mặc định 8 MB của PHP: vượt mức đó
/// PHP bỏ cả `$_POST` nên chuyến gửi vô ích, vì vậy app từ chối ngay trên máy, trước khi gửi và trước khi bị tính phí.
pub const MAX_BODY_BYTES: usize = 7 * 1024 * 1024;

/// Tên trường form của `Service::convert_c1_batch`.
const FIELD: &str = "batch_json";

/// Các lớp của `.cos` theo thứ tự server đọc (`c1x_parse_cos`): lớp sau ghi đè lớp trước nếu trùng khoá.
const LAYERS: [&str; 3] = ["DL", "AL", "SL"];

/// Mục thay thế khi `.cos` có thông số nhưng không có White Balance: server vẫn thấy một thông số nên trả "thành công" và
/// giữ nguyên XMP mẫu, đúng như với file gốc.
const PLACEHOLDER_ENTRY: &str = r#"<DL><E K="x" V="0"/></DL>"#;

/// Phần đầu và đuôi của XMP mẫu rút gọn (khai báo namespace `crs` để đọc lại bằng `preset::parse_xmp`).
const TEMPLATE_HEAD: &str = concat!(
    r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">"#,
    r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">"#,
    r#"<rdf:Description rdf:about="" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/""#,
);
const TEMPLATE_TAIL: &str = "/></rdf:RDF></x:xmpmeta>";

/// Lý do không dựng được yêu cầu: chưa gửi gì lên server nên chưa bị tính phí.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RequestError {
    /// XMP mẫu không ghi được White Balance (không phải XML, thiếu `Description`, thiếu `crs:Temperature`/`crs:Tint`):
    /// nếu cứ gửi, server tính phí rồi mọi file đều lỗi ở bước ghi.
    Template(PresetError),
    /// Thân request (`bytes`) vượt giới hạn (`limit`).
    TooLarge { bytes: usize, limit: usize },
}

/// Giá trị `batch_json` của yêu cầu White Balance rút gọn cho cả lô `items`, hoặc lý do từ chối.
///
/// `limit` là cỡ tối đa của thân request đã mã hoá form (xem [`MAX_BODY_BYTES`]). Chỉ `temp` và `tint` của `offsets` có
/// nghĩa với server; `items` vẫn là file `.cos` đầy đủ (phần còn lại của lô được tính ở máy từ chính chúng).
pub fn request_json(
    offsets: &C1Offsets,
    items: &[BatchItem],
    template: &str,
    limit: usize,
) -> Result<String, RequestError> {
    let template = slim_template(template).map_err(RequestError::Template)?;
    let slim_items: Vec<BatchItem> = items
        .iter()
        .map(|item| BatchItem { filename: item.filename.clone(), cos_data: slim_cos(&item.cos_data) })
        .collect();
    let checks =
        C1Checks { exposure: false, brightness: false, wb: true, shadows: false, saturation: false, rotation: false };
    let offsets =
        C1Offsets { exposure: 0.0, brightness: 0, temp: offsets.temp, tint: offsets.tint, shadows: 0, saturation: 0 };
    let json = batch_json(C1Mode::C1ToLr, &checks, &offsets, &slim_items, Some(&template));
    let bytes = pycompat::form_urlencode_len(&[(FIELD, &json)]);
    if bytes > limit {
        return Err(RequestError::TooLarge { bytes, limit });
    }
    Ok(json)
}

/// XMP mẫu rút gọn: chỉ còn `crs:Temperature` và `crs:Tint` chép từ phần tử `Description` đầu tiên của mẫu thật (chính
/// phần tử mà `preset::update_xmp` sẽ ghi vào). Lỗi nếu mẫu không ghi được White Balance, xem [`RequestError::Template`].
pub fn slim_template(template: &str) -> Result<String, PresetError> {
    let (temperature, tint) = preset::white_balance_attributes(template)?;
    let mut out = String::from(TEMPLATE_HEAD);
    out.push_str(" crs:Temperature=\"");
    push_attr_escaped(&mut out, &temperature);
    out.push_str("\" crs:Tint=\"");
    push_attr_escaped(&mut out, &tint);
    out.push('"');
    out.push_str(TEMPLATE_TAIL);
    Ok(out)
}

/// `.cos` rút gọn: chỉ giữ giá trị `WhiteBalance` mà server sẽ dùng cho file này, tức mục cuối cùng theo thứ tự
/// `DL` → `AL` → `SL` (mỗi lớp theo thứ tự trong file), đúng quy tắc `c1x_parse_cos` của server. Hai chi tiết còn lại của
/// server được giữ nguyên để lời báo từng file không đổi:
///
/// - `.cos` không có thông số nào (không mục `E` có `K` nào dưới `DL`/`AL`/`SL`): server báo "không đọc được thông số nào";
/// - có thông số nhưng không có White Balance: server trả "thành công" và để nguyên XMP mẫu.
///
/// File mà ở máy không chắc đọc giống server (không phải XML, có DTD, khai báo bảng mã khác UTF-8) được trả về NGUYÊN VĂN.
pub fn slim_cos(cos: &str) -> String {
    try_slim_cos(cos).unwrap_or_else(|| cos.to_string())
}

fn try_slim_cos(cos: &str) -> Option<String> {
    if !encoding_is_utf8_or_absent(cos) {
        return None;
    }
    // Mặc định roxmltree từ chối DTD; file rỗng hay không phải XML cũng ra lỗi ở đây.
    let doc = Document::parse(cos).ok()?;
    let root = doc.root_element();

    // `.//DL/E`: phần tử `E` (không namespace) là con của phần tử `DL`/`AL`/`SL` (không namespace) nằm DƯỚI phần tử gốc.
    let mut any_key = false;
    let mut white_balance: [Option<&str>; LAYERS.len()] = [None; LAYERS.len()];
    for entry in root.descendants().filter(|node| is_unqualified(*node, "E")) {
        let Some(layer) = entry.parent().filter(|parent| *parent != root).and_then(layer_of) else {
            continue;
        };
        let key = entry.attribute("K").unwrap_or("");
        if key.is_empty() {
            continue;
        }
        any_key = true;
        if key == "WhiteBalance" {
            white_balance[layer] = Some(entry.attribute("V").unwrap_or(""));
        }
    }

    let mut out = String::from("<IMG><VAR>");
    match white_balance.into_iter().rev().flatten().next() {
        Some(value) => {
            out.push_str(r#"<DL><E K="WhiteBalance" V=""#);
            push_attr_escaped(&mut out, value);
            out.push_str(r#""/></DL>"#);
        }
        None if any_key => out.push_str(PLACEHOLDER_ENTRY),
        None => {}
    }
    out.push_str("</VAR></IMG>");
    Some(out)
}

/// Phần tử không thuộc namespace nào và có tên `name` (tên không tiền tố trong XPath chỉ khớp phần tử như vậy).
fn is_unqualified(node: Node<'_, '_>, name: &str) -> bool {
    node.is_element() && node.tag_name().name() == name && node.tag_name().namespace().is_none()
}

/// Chỉ số trong [`LAYERS`] nếu `node` là phần tử `DL`/`AL`/`SL`.
fn layer_of(node: Node<'_, '_>) -> Option<usize> {
    LAYERS.iter().position(|layer| is_unqualified(node, layer))
}

/// File không khai báo bảng mã, hoặc khai báo UTF-8, thì máy và server đọc cùng một chuỗi byte như nhau. Khai báo khác
/// (UTF-16, ISO-8859-1...) làm libxml của server có thể đọc khác roxmltree, nên file đó được gửi nguyên văn.
fn encoding_is_utf8_or_absent(text: &str) -> bool {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let Some(rest) = text.strip_prefix("<?xml") else { return true };
    // `<?xml-stylesheet ...?>` không phải khai báo XML.
    if !rest.starts_with(|c: char| c.is_ascii_whitespace()) {
        return true;
    }
    let declaration = rest.split_once("?>").map_or(rest, |(declaration, _)| declaration);
    let Some((_, after)) = declaration.split_once("encoding") else { return true };
    // `encoding = "tên"` hoặc `encoding='tên'`; viết lạ hơn nữa thì coi như không chắc và gửi nguyên văn.
    let name = after
        .trim_start()
        .strip_prefix('=')
        .and_then(|value| value.trim_start().strip_prefix(['"', '\'']))
        .and_then(|value| value.split(['"', '\'']).next());
    name.is_some_and(|name| name.eq_ignore_ascii_case("utf-8") || name.eq_ignore_ascii_case("utf8"))
}

/// Ghi `value` vào giữa hai dấu nháy kép của một thuộc tính XML sao cho đọc lại ra đúng `value` (kể cả xuống dòng và tab,
/// vốn bị chuẩn hoá thành dấu cách nếu không viết dưới dạng tham chiếu ký tự).
fn push_attr_escaped(out: &mut String, value: &str) {
    for c in value.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' => out.push_str("&#9;"),
            '\n' => out.push_str("&#10;"),
            '\r' => out.push_str("&#13;"),
            c => out.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use serde_json::Value;

    use super::*;

    const XMP: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about=""
    xmlns:tiff="http://ns.adobe.com/tiff/1.0/"
    xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"
   tiff:Orientation="1"
   crs:WhiteBalance="As Shot"
   crs:Temperature="5500"
   crs:Tint="+0"
   crs:Exposure2012="+0.50"
   crs:Shadows2012="+10"
   crs:Saturation="-5">
  </rdf:Description>
 </rdf:RDF>
</x:xmpmeta>
"#;

    fn cos(layers: &str) -> String {
        format!(
            "<?xml version=\"1.0\"?>\n<IMG>\n<E K=\"Camera_Model\" V=\"ILCE-7C\" />\n<VAR Engine=\"1300\">{layers}</VAR>\n</IMG>\n"
        )
    }

    fn entry(key: &str, value: &str) -> String {
        format!(r#"<E K="{key}" V="{value}" />"#)
    }

    /// Bản chép từng chữ của `c1x_parse_cos` bên PHP: ba lần quét `.//DL/E`, `.//AL/E`, `.//SL/E` rồi gộp, lớp sau ghi
    /// đè lớp trước. `None` là không đọc được XML (server báo "không đọc được thông số nào").
    fn server_reads(cos: &str) -> Option<BTreeMap<String, String>> {
        let doc = Document::parse(cos).ok()?;
        let root = doc.root_element();
        let mut data = BTreeMap::new();
        for section in LAYERS {
            for node in root.descendants().filter(|n| is_unqualified(*n, "E")) {
                let parent = node.parent().unwrap();
                if parent == root || !is_unqualified(parent, section) {
                    continue;
                }
                let key = node.attribute("K").unwrap_or("");
                if !key.is_empty() {
                    data.insert(key.to_string(), node.attribute("V").unwrap_or("").to_string());
                }
            }
        }
        Some(data)
    }

    /// Điều server làm với một file mà kết quả WB phụ thuộc vào: có đọc được không, có thông số nào không, WB là gì.
    fn outcome(cos: &str) -> (bool, bool, Option<String>) {
        match server_reads(cos) {
            None => (false, false, None),
            Some(data) => (true, !data.is_empty(), data.get("WhiteBalance").cloned()),
        }
    }

    // ----- .cos --------------------------------------------------------------------------------------------------

    #[test]
    fn slim_cos_keeps_only_the_white_balance_the_server_would_use() {
        let full = cos(&format!(
            "<DL>{}{}{}</DL><AL>{}</AL>",
            entry("Exposure", "0.2"),
            entry("WhiteBalance", "2;1;1.5"),
            entry("Saturation", "5"),
            entry("Exposure", "-0.3"),
        ));
        let slim = slim_cos(&full);
        assert_eq!(slim, r#"<IMG><VAR><DL><E K="WhiteBalance" V="2;1;1.5"/></DL></VAR></IMG>"#);
        assert!(slim.len() * 2 < full.len(), "{} byte so với {}", slim.len(), full.len());
    }

    #[test]
    fn later_layers_and_later_entries_win_exactly_like_the_server() {
        let wb = |layers: &str| slim_cos(&cos(layers));
        let value = |slim: &str| server_reads(slim).unwrap().remove("WhiteBalance");
        let dl = format!("<DL>{}</DL>", entry("WhiteBalance", "1;1;1"));
        let al = format!("<AL>{}</AL>", entry("WhiteBalance", "2;1;1"));
        let sl = format!("<SL>{}</SL>", entry("WhiteBalance", "3;1;1"));
        assert_eq!(value(&wb(&dl)).as_deref(), Some("1;1;1"));
        assert_eq!(value(&wb(&format!("{dl}{al}"))).as_deref(), Some("2;1;1"), "AL ghi đè DL");
        assert_eq!(value(&wb(&format!("{dl}{al}{sl}"))).as_deref(), Some("3;1;1"), "SL ghi đè AL");
        assert_eq!(
            value(&wb(&format!("{sl}{al}{dl}"))).as_deref(),
            Some("3;1;1"),
            "thứ tự lớp là DL, AL, SL chứ không phải thứ tự trong file"
        );
        let twice = format!("<DL>{}{}</DL>", entry("WhiteBalance", "1;1;1"), entry("WhiteBalance", "9;1;9"));
        assert_eq!(value(&wb(&twice)).as_deref(), Some("9;1;9"), "trong một lớp, mục sau ghi đè mục trước");
        // `DL` lồng trong `DL`: `.//DL/E` trả mục theo thứ tự trong file (a, b, c) nên c thắng.
        let nested = format!(
            "<DL>{}<DL>{}</DL>{}</DL>",
            entry("WhiteBalance", "a"),
            entry("WhiteBalance", "b"),
            entry("WhiteBalance", "c")
        );
        assert_eq!(value(&wb(&nested)).as_deref(), Some("c"));
    }

    #[test]
    fn a_cos_without_white_balance_keeps_the_servers_two_answers() {
        // Có thông số khác nhưng không có WB: server vẫn "thành công" (giữ XMP mẫu) nên cần một mục thay thế.
        let slim = slim_cos(&cos(&format!("<DL>{}</DL>", entry("Exposure", "0.2"))));
        assert_eq!(slim, format!("<IMG><VAR>{PLACEHOLDER_ENTRY}</VAR></IMG>"));
        assert_eq!(outcome(&slim), (true, true, None));
        // Không có thông số nào (kể cả mục `E` nằm ngoài DL/AL/SL, hay `K` rỗng/thiếu): server báo lỗi, bản rút gọn cũng vậy.
        for layers in
            ["", "<DL></DL>", r#"<DL><E V="1"/><E K="" V="2"/></DL>"#, r#"<X><E K="WhiteBalance" V="1;1;1"/></X>"#]
        {
            let slim = slim_cos(&cos(layers));
            assert_eq!(slim, "<IMG><VAR></VAR></IMG>", "{layers}");
            assert_eq!(outcome(&slim), (true, false, None));
            assert_eq!(outcome(&cos(layers)), (true, false, None), "{layers}: file gốc cũng không có thông số nào");
        }
    }

    #[test]
    fn only_unqualified_entries_under_a_layer_below_the_root_count() {
        // Phần tử trong namespace không khớp tên không tiền tố của XPath.
        let namespaced = r#"<IMG xmlns="urn:x"><VAR><DL><E K="WhiteBalance" V="1;1;1"/></DL></VAR></IMG>"#;
        assert_eq!(slim_cos(namespaced), "<IMG><VAR></VAR></IMG>");
        assert_eq!(outcome(namespaced), (true, false, None));
        // `DL` là phần tử gốc thì không khớp `.//DL/E` (DL phải nằm dưới gốc).
        let root_is_layer = r#"<DL><E K="WhiteBalance" V="1;1;1"/></DL>"#;
        assert_eq!(slim_cos(root_is_layer), "<IMG><VAR></VAR></IMG>");
        assert_eq!(outcome(root_is_layer), (true, false, None));
        // Thuộc tính trong namespace không phải `K`/`V` của server.
        let attr_ns = r#"<IMG xmlns:q="urn:q"><VAR><DL><E q:K="WhiteBalance" K="Exposure" V="0"/></DL></VAR></IMG>"#;
        assert_eq!(outcome(&slim_cos(attr_ns)), outcome(attr_ns));
    }

    #[test]
    fn values_survive_the_round_trip_character_for_character() {
        for value in
            ["", " 2.0 ; 1 ; 1.5 ", "2;1;1.5;7", "abc;1;1.5", "a&amp;b &lt;x&gt; &quot;q&quot; 'đơn'", "Việt 😀 日本"]
        {
            let full = cos(&format!("<DL>{}</DL>", entry("WhiteBalance", value)));
            assert_eq!(outcome(&slim_cos(&full)), outcome(&full), "{value:?}");
        }
        // Xuống dòng/tab chỉ giữ được khi viết bằng tham chiếu ký tự; thuộc tính thiếu `V` coi như rỗng.
        let controls = cos(r#"<DL><E K="WhiteBalance" V="1;&#10;1;&#9;1&#13;"/></DL>"#);
        assert_eq!(outcome(&controls).2.as_deref(), Some("1;\n1;\t1\r"));
        assert_eq!(outcome(&slim_cos(&controls)), outcome(&controls));
        let no_value = cos(r#"<DL><E K="WhiteBalance"/></DL>"#);
        assert_eq!(outcome(&no_value).2.as_deref(), Some(""));
        assert_eq!(outcome(&slim_cos(&no_value)), outcome(&no_value));
    }

    #[test]
    fn a_cos_that_cannot_be_read_the_same_way_goes_to_the_server_untouched() {
        let valid = cos(&format!("<DL>{}</DL>", entry("WhiteBalance", "2;1;1.5")));
        for text in [
            "",
            "0",
            "   \n",
            "rác",
            "<IMG><VAR>",
            // DTD (roxmltree mặc định từ chối).
            &format!("<!DOCTYPE IMG [<!ENTITY e \"x\">]>{valid}"),
            // Bảng mã khai báo khác UTF-8.
            &valid.replace("<?xml version=\"1.0\"?>", "<?xml version=\"1.0\" encoding=\"UTF-16\"?>"),
            &valid.replace("<?xml version=\"1.0\"?>", "<?xml version='1.0' encoding='ISO-8859-1'?>"),
        ] {
            assert_eq!(slim_cos(text), text, "{text:?}");
        }
        // UTF-8 (mọi cách viết) hay không khai báo gì thì rút gọn bình thường.
        for declaration in [
            "<?xml version=\"1.0\"?>",
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>",
            "<?xml version=\"1.0\" encoding = 'utf-8' ?>",
            "<?xml version=\"1.0\" encoding=\"utf8\"?>",
            "\u{feff}<?xml version=\"1.0\"?>",
            "",
        ] {
            let text = valid.replace("<?xml version=\"1.0\"?>", declaration);
            assert_ne!(slim_cos(&text), text, "{declaration:?}");
            assert_eq!(outcome(&slim_cos(&text)).2.as_deref(), Some("2;1;1.5"), "{declaration:?}");
        }
    }

    #[test]
    fn slimming_is_idempotent() {
        let samples = [
            cos(&format!("<DL>{}{}</DL>", entry("WhiteBalance", "2;1;1.5"), entry("Exposure", "1"))),
            cos(&format!("<DL>{}</DL>", entry("Exposure", "1"))),
            cos(""),
            "rác".to_string(),
        ];
        for sample in samples {
            let once = slim_cos(&sample);
            assert_eq!(slim_cos(&once), once);
        }
    }

    /// Sinh ngẫu nhiên (có hạt giống cố định) các cây `.cos` kỳ quặc: tên lớp lẫn lộn, lồng nhau, namespace, mục trùng,
    /// thiếu `K`/`V`...; bản rút gọn phải cho server đúng ba câu trả lời như bản gốc.
    #[test]
    fn slim_cos_gives_the_server_the_same_three_answers_on_random_trees() {
        struct Lcg(u64);
        impl Lcg {
            fn next(&mut self, n: usize) -> usize {
                self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                ((self.0 >> 33) as usize) % n
            }
        }
        fn node(rng: &mut Lcg, depth: usize, out: &mut String) {
            const NAMES: [&str; 8] = ["DL", "AL", "SL", "DL", "VAR", "X", "E", "q:DL"];
            const KEYS: [&str; 6] = ["WhiteBalance", "WhiteBalance", "Exposure", "", "Shadow", "q:WhiteBalance"];
            const VALUES: [&str; 6] = ["1;1;1", "2.4;1;1.1", "", "a&amp;b", "9;9;9", "x y"];
            let name = NAMES[rng.next(NAMES.len())];
            out.push('<');
            out.push_str(name);
            if name == "E" || rng.next(3) == 0 {
                if rng.next(6) != 0 {
                    out.push_str(&format!(" K=\"{}\"", KEYS[rng.next(KEYS.len())]));
                }
                if rng.next(5) != 0 {
                    out.push_str(&format!(" V=\"{}\"", VALUES[rng.next(VALUES.len())]));
                }
            }
            out.push('>');
            if depth > 0 {
                for _ in 0..rng.next(4) {
                    node(rng, depth - 1, out);
                }
            }
            out.push_str(&format!("</{name}>"));
        }
        let mut rng = Lcg(0x5eed);
        let mut built = 0;
        for case in 0..600 {
            let mut body = String::new();
            for _ in 0..1 + rng.next(4) {
                node(&mut rng, 3, &mut body);
            }
            let root = ["IMG", "DL", "IMG xmlns=\"urn:x\""][rng.next(3)];
            let name = root.split(' ').next().unwrap();
            let text = format!("<{root} xmlns:q=\"urn:q\">{body}</{name}>");
            let slim = slim_cos(&text);
            assert_eq!(outcome(&slim), outcome(&text), "ca {case}: {text}\n=> {slim}");
            built += usize::from(slim != text);
        }
        assert!(built > 500, "hầu hết các ca phải được rút gọn thật ({built}/600)");
    }

    // ----- XMP mẫu -----------------------------------------------------------------------------------------------

    #[test]
    fn slim_template_keeps_the_two_attributes_the_server_rewrites() {
        let slim = slim_template(XMP).unwrap();
        assert!(slim.len() < 400 && slim.len() * 2 < XMP.len() + 200, "{} byte", slim.len());
        // Đọc lại bằng chính bộ đọc của app ra đúng cặp (Temperature, Tint) của mẫu.
        assert_eq!(preset::parse_xmp(&slim).unwrap().white_balance, preset::parse_xmp(XMP).unwrap().white_balance);
        // Các regex của server (`crs:Temperature="…"`, `crs:Tint="…"`) khớp đúng một chỗ mỗi thuộc tính.
        assert_eq!(slim.matches("crs:Temperature=\"5500\"").count(), 1);
        assert_eq!(slim.matches("crs:Tint=\"+0\"").count(), 1);
        assert!(!slim.contains("Exposure2012") && !slim.contains("WhiteBalance"), "{slim}");
    }

    #[test]
    fn slim_template_copies_odd_values_faithfully_and_rejects_templates_that_cannot_take_white_balance() {
        // Mẫu ghi chữ chứ không phải số, tiền tố khác `crs`: vẫn dùng được (server sẽ thay bằng số).
        let odd = XMP
            .replace("crs:Temperature=\"5500\"", "crs:Temperature=\"As Shot &amp; \\&quot;x&quot;\"")
            .replace("xmlns:crs=", "xmlns:cr=")
            .replace("crs:", "cr:");
        let slim = slim_template(&odd).unwrap();
        assert!(slim.contains("crs:Temperature=\"As Shot &amp; \\&quot;x&quot;\""), "{slim}");
        let doc = Document::parse(&slim).unwrap();
        let desc = doc.descendants().find(|n| n.tag_name().name() == "Description").unwrap();
        assert_eq!(
            desc.attribute(("http://ns.adobe.com/camera-raw-settings/1.0/", "Temperature")),
            Some("As Shot & \\\"x\"")
        );

        for (template, expected) in [
            (XMP.replace("   crs:Temperature=\"5500\"\n", ""), PresetError::MissingAttribute("crs:Temperature".into())),
            (XMP.replace("   crs:Tint=\"+0\"\n", ""), PresetError::MissingAttribute("crs:Tint".into())),
            (XMP.replace("rdf:Description", "rdf:Other"), PresetError::MissingElement("Description")),
        ] {
            assert_eq!(slim_template(&template), Err(expected));
        }
        assert!(matches!(slim_template("không phải xml"), Err(PresetError::Xml(_))));
        assert!(matches!(slim_template(""), Err(PresetError::Xml(_))));
    }

    // ----- cả yêu cầu --------------------------------------------------------------------------------------------

    fn item(name: &str, layers: &str) -> BatchItem {
        BatchItem { filename: name.into(), cos_data: cos(layers) }
    }

    fn offsets() -> C1Offsets {
        C1Offsets { exposure: 0.3, brightness: -4, temp: 150, tint: -7, shadows: 5, saturation: 9 }
    }

    #[test]
    fn the_request_has_the_protocol_keys_of_the_full_batch_but_only_what_white_balance_needs() {
        let items = [
            item("B.cos", &format!("<DL>{}{}</DL>", entry("Exposure", "0.1"), entry("WhiteBalance", "2;1;1.5"))),
            item("Ảnh đẹp.cos", &format!("<DL>{}</DL>", entry("WhiteBalance", "2.3;1;1.4"))),
        ];
        let json = request_json(&offsets(), &items, XMP, MAX_BODY_BYTES).unwrap();
        let sent: Value = serde_json::from_str(&json).unwrap();

        // Cùng bộ khoá, cùng thứ tự với yêu cầu đầy đủ.
        let checks = C1Checks::default();
        let full: Value =
            serde_json::from_str(&batch_json(C1Mode::C1ToLr, &checks, &offsets(), &items, Some(XMP))).unwrap();
        let keys = |v: &Value| v.as_object().unwrap().keys().cloned().collect::<Vec<_>>();
        assert_eq!(keys(&sent), keys(&full));

        assert_eq!(sent["mode"], "c1_to_lr");
        let flags: Vec<bool> = ["opt_exposure", "opt_brightness", "opt_wb", "opt_shadows", "opt_saturation"]
            .map(|k| sent[k].as_bool().unwrap())
            .into();
        assert_eq!(flags, [false, false, true, false, false]);
        let numbers: Vec<(&str, f64)> =
            ["exp_offset", "bri_offset", "temp_offset", "tint_offset", "sha_offset", "sat_offset"]
                .map(|k| (k, sent[k].as_f64().unwrap()))
                .into();
        assert_eq!(
            numbers,
            [
                ("exp_offset", 0.0),
                ("bri_offset", 0.0),
                ("temp_offset", 150.0),
                ("tint_offset", -7.0),
                ("sha_offset", 0.0),
                ("sat_offset", 0.0)
            ]
        );
        assert_eq!(sent["xmp_template"], slim_template(XMP).unwrap());
        let names: Vec<&str> =
            sent["items"].as_array().unwrap().iter().map(|i| i["filename"].as_str().unwrap()).collect();
        assert_eq!(names, ["B.cos", "Ảnh đẹp.cos"], "tên và thứ tự file giữ nguyên");
        assert_eq!(sent["items"][0]["cos_data"], r#"<IMG><VAR><DL><E K="WhiteBalance" V="2;1;1.5"/></DL></VAR></IMG>"#);
        assert!(json.len() < batch_json(C1Mode::C1ToLr, &checks, &offsets(), &items, Some(XMP)).len());
    }

    #[test]
    fn a_big_batch_stays_far_below_the_limit_the_full_payload_used_to_break() {
        // 1500 file `.cos` ~5 KB mỗi file: bản đầy đủ ~22 MB sau khi mã hoá, bản rút gọn chỉ còn vài trăm KB.
        let filler: String = (0..200).map(|i| entry(&format!("Param{i}"), "0.123456;0.5;0.25")).collect();
        let items: Vec<BatchItem> = (0..1500)
            .map(|i| {
                item(
                    &format!("IMG_{i:05}_ARW.cos"),
                    &format!("<DL>{filler}{}</DL>", entry("WhiteBalance", "2.1;1;1.4")),
                )
            })
            .collect();
        let full = batch_json(C1Mode::C1ToLr, &C1Checks::default(), &offsets(), &items, Some(XMP));
        let full_body = pycompat::form_urlencode_len(&[(FIELD, &full)]);
        assert!(full_body > MAX_BODY_BYTES * 2, "bản đầy đủ phải vượt giới hạn nhiều lần ({full_body})");

        let json = request_json(&offsets(), &items, XMP, MAX_BODY_BYTES).unwrap();
        let body = pycompat::form_urlencode_len(&[(FIELD, &json)]);
        assert!(body < 400 * 1024, "{body} byte");
        assert_eq!(body, pycompat::form_urlencode(&[(FIELD, &json)]).len());
    }

    #[test]
    fn a_request_over_the_limit_is_refused_with_its_exact_size() {
        let items = [item("A.cos", &format!("<DL>{}</DL>", entry("WhiteBalance", "2;1;1.5")))];
        let json = request_json(&offsets(), &items, XMP, usize::MAX).unwrap();
        let exact = pycompat::form_urlencode(&[(FIELD, &json)]).len();
        assert!(request_json(&offsets(), &items, XMP, exact).is_ok(), "đúng bằng giới hạn thì vẫn gửi");
        assert_eq!(
            request_json(&offsets(), &items, XMP, exact - 1),
            Err(RequestError::TooLarge { bytes: exact, limit: exact - 1 })
        );
        // File lạ (không rút gọn được) được gửi nguyên văn nên có thể làm vượt giới hạn.
        let garbage = BatchItem { filename: "X.cos".into(), cos_data: "rác ".repeat(MAX_BODY_BYTES / 4) };
        assert!(matches!(
            request_json(&offsets(), &[garbage], XMP, MAX_BODY_BYTES),
            Err(RequestError::TooLarge { limit: MAX_BODY_BYTES, .. })
        ));
    }

    #[test]
    fn a_template_that_cannot_take_white_balance_is_refused_before_anything_is_built() {
        let items = [item("A.cos", &format!("<DL>{}</DL>", entry("WhiteBalance", "2;1;1.5")))];
        let no_tint = XMP.replace("   crs:Tint=\"+0\"\n", "");
        assert_eq!(
            request_json(&offsets(), &items, &no_tint, MAX_BODY_BYTES),
            Err(RequestError::Template(PresetError::MissingAttribute("crs:Tint".into())))
        );
        assert!(matches!(
            request_json(&offsets(), &items, "", MAX_BODY_BYTES),
            Err(RequestError::Template(PresetError::Xml(_)))
        ));
    }
}
