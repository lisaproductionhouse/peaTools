//! Lõi đọc/sửa file sidecar của tab C1 → XMP: `.xmp` (Adobe/Lightroom) và `.cos` (Capture One).
//!
//! Port từ `preset_core.rs` của peaSuite, bỏ phần quy đổi White Balance vector ↔ Kelvin/Tint (C1 → LR lấy White
//! Balance từ server, còn `.cos` không bao giờ bị sửa White Balance) và thêm các bản sửa lỗi đã kiểm chứng: kẹp giá trị
//! về khoảng hợp lệ ngay lúc ghi, không ghi `+-0` / `-0`, không ghi số lẻ thừa kiểu `0.30000000000000004`, và không
//! ghi lại đoạn nào mà giá trị không đổi.
//!
//! Chiến lược sửa file là "phẫu thuật": `roxmltree` cho biết khoảng byte CHÍNH XÁC của giá trị từng thuộc tính trong
//! văn bản gốc, rồi chỉ thay đúng các đoạn đó. Không dựng lại cây XML để ghi ra, nên thứ tự thuộc tính, khoảng trắng,
//! chú thích, dấu xuống dòng, phần đệm của gói XMP... của file gốc được giữ nguyên 100%.
//!
//! - `.xmp`: thuộc tính `crs:*` và `tiff:Orientation` của phần tử `Description`.
//! - `.cos`: các mục `<E K="..." V="..."/>` trong `<IMG><VAR><DL>` (giá trị MẶC ĐỊNH của lược đồ, luôn liệt kê đủ mọi
//!   thông số) và `<IMG><VAR><AL>` (giá trị ĐANG ÁP DỤNG cho layer nền, chỉ có thông số nào đã bị đổi khỏi mặc định).
//!   ĐỌC ưu tiên `AL`, `DL` chỉ là dự phòng khi `AL` không có khoá đó; GHI vào đúng khối đang chứa giá trị (không có ở
//!   `AL` thì ghi vào `DL`), nếu không giá trị mới sẽ bị `AL` cũ "đè ngầm" khi Capture One đọc lại file.
//!
//!   Bằng chứng (từ file `.cos` thật, ghi trong peaSuite): hai ảnh cùng có `<DL><E K="Exposure" V="0"/></DL>`, nhưng ảnh
//!   đã tăng phơi sáng +0.4 EV có THÊM `<AL><E K="Exposure" V="0.4"/></AL>` còn ảnh kia không có khoá `Exposure` ở `AL`.
//!   Chỉ đọc `DL` sẽ trả về cùng một phơi sáng cho cả hai ảnh.

use std::{fmt, ops::Range};

use roxmltree::{Document, Node};

const CRS_NS: &str = "http://ns.adobe.com/camera-raw-settings/1.0/";
const TIFF_NS: &str = "http://ns.adobe.com/tiff/1.0/";

// ---------------------------------------------------------------------------------------------------------------
// Khoảng giá trị hợp lệ
// ---------------------------------------------------------------------------------------------------------------

/// Khoảng giá trị mà phần mềm đích chấp nhận cho một thông số.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub min: f64,
    pub max: f64,
}

impl Bounds {
    pub const fn new(min: f64, max: f64) -> Self {
        Bounds { min, max }
    }

    /// Kẹp `value` vào khoảng này.
    pub fn clamp(self, value: f64) -> f64 {
        value.max(self.min).min(self.max)
    }
}

/// `crs:Exposure2012` của Lightroom/ACR: −5 … +5 EV.
pub const ADOBE_EXPOSURE: Bounds = Bounds::new(-5.0, 5.0);
/// `crs:Temperature` của Lightroom/ACR: 2000 … 50000 K.
pub const ADOBE_TEMPERATURE: Bounds = Bounds::new(2000.0, 50000.0);
/// `crs:Tint` của Lightroom/ACR: −150 … +150.
pub const ADOBE_TINT: Bounds = Bounds::new(-150.0, 150.0);
/// `Exposure` của Capture One: −4 … +4 EV (thanh trượt của C1; hẹp hơn Lightroom nên kẹp chặt hơn cho an toàn).
pub const CAPTURE_ONE_EXPOSURE: Bounds = Bounds::new(-4.0, 4.0);
/// Saturation, Shadows và Brightness của cả hai phần mềm: −100 … +100.
pub const SLIDER_100: Bounds = Bounds::new(-100.0, 100.0);

// ---------------------------------------------------------------------------------------------------------------
// Kiểu dữ liệu
// ---------------------------------------------------------------------------------------------------------------

/// Hướng xoay ảnh. Capture One lưu số độ xoay theo chiều kim đồng hồ (0/90/180/270), XMP/EXIF lưu bằng mã
/// `Orientation` (1/6/3/8). Bốn mã lật gương (2/4/5/7) không có tương đương bên Capture One nên bị từ chối.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rotation {
    None,
    Cw90,
    Cw180,
    Cw270,
}

impl Rotation {
    /// `<E K="Rotation" V="...">` của Capture One (độ theo chiều kim đồng hồ). Chỉ nhận bội số của 90 độ.
    pub fn from_cos_degrees(degrees: f64) -> Option<Self> {
        // Làm tròn rồi đưa về [0, 360): 360 là 0, −90 là 270.
        let rounded = (degrees.round() as i64).rem_euclid(360);
        match rounded {
            0 => Some(Self::None),
            90 => Some(Self::Cw90),
            180 => Some(Self::Cw180),
            270 => Some(Self::Cw270),
            _ => None,
        }
    }

    pub fn to_cos_degrees(self) -> f64 {
        match self {
            Self::None => 0.0,
            Self::Cw90 => 90.0,
            Self::Cw180 => 180.0,
            Self::Cw270 => 270.0,
        }
    }

    /// `tiff:Orientation` của XMP/EXIF; các mã lật gương trả về `None`.
    pub fn from_exif_orientation(code: u32) -> Option<Self> {
        match code {
            1 => Some(Self::None),
            6 => Some(Self::Cw90),
            3 => Some(Self::Cw180),
            8 => Some(Self::Cw270),
            _ => None,
        }
    }

    pub fn to_exif_orientation(self) -> u32 {
        match self {
            Self::None => 1,
            Self::Cw90 => 6,
            Self::Cw180 => 3,
            Self::Cw270 => 8,
        }
    }
}

/// Cặp (nhiệt độ màu Kelvin, tint) theo thang của Adobe/Lightroom (`crs:Temperature`, `crs:Tint`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WhiteBalance {
    pub temperature: f64,
    pub tint: f64,
}

/// Các thông số mà tab C1 → XMP đọc và ghi. `None` là "không đụng tới thông số này".
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Params {
    pub exposure: Option<f64>,
    pub saturation: Option<f64>,
    pub brightness: Option<f64>,
    pub shadows: Option<f64>,
    /// Chỉ có ở `.xmp`. `.cos` lưu White Balance dạng vector RGB nên `parse_cos` luôn trả `None` và `update_cos` bỏ qua
    /// trường này.
    pub white_balance: Option<WhiteBalance>,
    pub rotation: Option<Rotation>,
}

/// Lỗi đọc/sửa file sidecar. Chỉ mang dữ liệu; giao diện tự đổi sang chữ theo ngôn ngữ đang chọn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PresetError {
    /// Không phải XML hợp lệ (thông báo của `roxmltree`).
    Xml(String),
    /// Thiếu phần tử cấu trúc (`Description`, `VAR`, `DL`).
    MissingElement(&'static str),
    /// Thiếu thuộc tính hoặc mục bắt buộc (`crs:Saturation`, `ShadowRecovery`, `WhiteBalance/V`...).
    MissingAttribute(String),
}

impl fmt::Display for PresetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PresetError::Xml(message) => write!(f, "invalid XML: {message}"),
            PresetError::MissingElement(name) => write!(f, "missing <{name}> element"),
            PresetError::MissingAttribute(name) => write!(f, "missing required attribute \"{name}\""),
        }
    }
}

impl std::error::Error for PresetError {}

fn parse_document(content: &str) -> Result<Document<'_>, PresetError> {
    Document::parse(content).map_err(|e| PresetError::Xml(e.to_string()))
}

// ---------------------------------------------------------------------------------------------------------------
// Số: đọc, so sánh, định dạng
// ---------------------------------------------------------------------------------------------------------------

/// Số thực hữu hạn trong văn bản (chuỗi như `NaN` hay `inf` mà Rust vẫn đọc được bị coi là không hợp lệ).
fn parse_number(raw: &str) -> Option<f64> {
    raw.trim().parse::<f64>().ok().filter(|value| value.is_finite())
}

fn round_to(value: f64, decimals: usize) -> f64 {
    let scale = 10f64.powi(decimals as i32);
    (value * scale).round() / scale
}

/// Văn bản hiện có đã biểu diễn đúng số mới (ở độ chính xác sẽ ghi) chưa? Rồi thì không ghi lại, để file giữ nguyên
/// từng ký tự (ví dụ `+0.5` mà số mới vẫn là 0.5 thì không bị viết lại thành `+0.50`).
fn same_number(existing: &str, new: f64, decimals: usize) -> bool {
    parse_number(existing).is_some_and(|old| round_to(old, decimals) == round_to(new, decimals))
}

/// Số có dấu kiểu Lightroom: `+0.50`, `-1.25`, còn 0 thì không dấu (`0.00`, `0`) như chính Lightroom ghi. Làm tròn trước
/// khi xét dấu nên số âm rất nhỏ không thành `-0`, và `-0.0` không thành `+-0`.
fn format_xmp_number(value: f64, decimals: usize) -> String {
    let rounded = round_to(value, decimals);
    if rounded == 0.0 {
        format!("{:.decimals$}", 0.0)
    } else if rounded > 0.0 {
        format!("+{rounded:.decimals$}")
    } else {
        format!("{rounded:.decimals$}")
    }
}

/// Số trong `.cos`: làm tròn 6 chữ số thập phân (đủ giữ độ chính xác của file gốc, loại sai số dấu phẩy động như
/// `0.30000000000000004`) rồi in dạng ngắn nhất, không có dấu `+` và không có `-0`.
fn format_cos_number(value: f64) -> String {
    let rounded = round_to(value, COS_DECIMALS);
    if rounded == 0.0 { "0".to_string() } else { format!("{rounded}") }
}

const COS_DECIMALS: usize = 6;

// ---------------------------------------------------------------------------------------------------------------
// XMP
// ---------------------------------------------------------------------------------------------------------------

fn xmp_description<'a>(doc: &'a Document<'a>) -> Result<Node<'a, 'a>, PresetError> {
    doc.descendants()
        .find(|n| n.is_element() && n.tag_name().name() == "Description")
        .ok_or(PresetError::MissingElement("Description"))
}

fn read_xmp_number(desc: Node<'_, '_>, local_name: &str) -> Option<f64> {
    desc.attribute_node((CRS_NS, local_name)).and_then(|attr| parse_number(attr.value()))
}

fn orientation_code(desc: Node<'_, '_>) -> Option<u32> {
    let rounded = parse_number(desc.attribute_node((TIFF_NS, "Orientation"))?.value())?.round();
    // Chỉ mã EXIF hợp lệ 1-8: vừa tránh ép số âm/quá lớn vô nghĩa, vừa an toàn để cắt phần thập phân đã làm tròn.
    (1.0..=8.0).contains(&rounded).then_some(rounded as u32)
}

/// Đọc các thông số đang có trong một file `.xmp`. Thông số nào không có (ví dụ `Brightness` ở Process Version 2012+)
/// là `None` chứ không phải lỗi.
pub fn parse_xmp(content: &str) -> Result<Params, PresetError> {
    let doc = parse_document(content)?;
    let desc = xmp_description(&doc)?;
    let white_balance = match (read_xmp_number(desc, "Temperature"), read_xmp_number(desc, "Tint")) {
        (Some(temperature), Some(tint)) => Some(WhiteBalance { temperature, tint }),
        _ => None,
    };
    Ok(Params {
        exposure: read_xmp_number(desc, "Exposure2012"),
        saturation: read_xmp_number(desc, "Saturation"),
        brightness: read_xmp_number(desc, "Brightness"),
        shadows: read_xmp_number(desc, "Shadows2012"),
        white_balance,
        rotation: orientation_code(desc).and_then(Rotation::from_exif_orientation),
    })
}

/// Giá trị CHỮ (chưa đổi sang số) của `crs:Temperature` và `crs:Tint` trong một file `.xmp`, theo thứ tự đó.
///
/// Cùng điều kiện với `update_xmp` khi ghi White Balance: phần tử `Description` đầu tiên phải có cả hai thuộc tính (trong
/// namespace `crs`, bất kể file đặt tiền tố nào), nếu không mọi file ghi từ mẫu này đều lỗi. Chỉ cần có mặt, chưa cần là số
/// (mẫu ghi `As Shot` vẫn dùng được, vì giá trị được thay bằng số của server).
pub fn white_balance_attributes(content: &str) -> Result<(String, String), PresetError> {
    let doc = parse_document(content)?;
    let desc = xmp_description(&doc)?;
    let temperature = required_xmp_attr(desc, "crs", CRS_NS, "Temperature")?.value().to_string();
    let tint = required_xmp_attr(desc, "crs", CRS_NS, "Tint")?.value().to_string();
    Ok((temperature, tint))
}

/// Ghi các thông số `Some` của `params` vào bản sao của `original`, trả về nội dung MỚI. Mọi giá trị được kẹp về khoảng
/// hợp lệ của Lightroom trước khi ghi.
///
/// Thuộc tính tương ứng phải có sẵn trong file gốc, nếu không là lỗi (Lightroom luôn ghi chúng kể cả ở giá trị mặc
/// định, nên thiếu gần như luôn là file sai định dạng). NGOẠI LỆ là `Brightness`: thanh trượt này đã bị bỏ từ Process
/// Version 2012, nhiều file hiện đại không còn thuộc tính đó, nên thiếu thì chỉ bỏ qua đúng thông số này.
pub fn update_xmp(original: &str, params: &Params) -> Result<String, PresetError> {
    let doc = parse_document(original)?;
    let desc = xmp_description(&doc)?;
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();

    if let Some(value) = params.exposure {
        push_xmp_number(desc, "Exposure2012", 2, ADOBE_EXPOSURE.clamp(value), true, &mut edits)?;
    }
    if let Some(value) = params.saturation {
        push_xmp_number(desc, "Saturation", 0, SLIDER_100.clamp(value), true, &mut edits)?;
    }
    if let Some(value) = params.brightness {
        push_xmp_number(desc, "Brightness", 0, SLIDER_100.clamp(value), false, &mut edits)?;
    }
    if let Some(value) = params.shadows {
        push_xmp_number(desc, "Shadows2012", 0, SLIDER_100.clamp(value), true, &mut edits)?;
    }
    if let Some(wb) = params.white_balance {
        // Temperature không có dấu cộng (như Lightroom ghi), Tint có dấu.
        let temperature = ADOBE_TEMPERATURE.clamp(wb.temperature);
        let attr = required_xmp_attr(desc, "crs", CRS_NS, "Temperature")?;
        if !same_number(attr.value(), temperature, 0) {
            edits.push((attr.range_value(), format!("{:.0}", round_to(temperature, 0))));
        }
        push_xmp_number(desc, "Tint", 0, ADOBE_TINT.clamp(wb.tint), true, &mut edits)?;
    }
    if let Some(rotation) = params.rotation {
        let attr = required_xmp_attr(desc, "tiff", TIFF_NS, "Orientation")?;
        let code = rotation.to_exif_orientation();
        if !same_number(attr.value(), f64::from(code), 0) {
            edits.push((attr.range_value(), code.to_string()));
        }
    }

    Ok(apply_edits(original, edits))
}

fn required_xmp_attr<'a, 'input>(
    desc: Node<'a, 'input>,
    prefix: &str,
    namespace: &str,
    local_name: &str,
) -> Result<roxmltree::Attribute<'a, 'input>, PresetError> {
    desc.attribute_node((namespace, local_name))
        .ok_or_else(|| PresetError::MissingAttribute(format!("{prefix}:{local_name}")))
}

/// Thuộc tính số `crs:{local_name}`: đẩy một bản sửa vào `edits` nếu giá trị thật sự đổi.
fn push_xmp_number(
    desc: Node<'_, '_>,
    local_name: &str,
    decimals: usize,
    value: f64,
    required: bool,
    edits: &mut Vec<(Range<usize>, String)>,
) -> Result<(), PresetError> {
    match desc.attribute_node((CRS_NS, local_name)) {
        Some(attr) => {
            if !same_number(attr.value(), value, decimals) {
                edits.push((attr.range_value(), format_xmp_number(value, decimals)));
            }
            Ok(())
        }
        None if required => Err(PresetError::MissingAttribute(format!("crs:{local_name}"))),
        None => Ok(()),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// COS
// ---------------------------------------------------------------------------------------------------------------

fn find_child<'a, 'input>(node: Node<'a, 'input>, tag: &str) -> Option<Node<'a, 'input>> {
    node.children().find(|child| child.is_element() && child.tag_name().name() == tag)
}

/// `(DL, AL)` của biến thể đầu tiên: xem tài liệu đầu file về hai khối này.
fn cos_layers<'a>(doc: &'a Document<'a>) -> Result<(Node<'a, 'a>, Option<Node<'a, 'a>>), PresetError> {
    let var = find_child(doc.root_element(), "VAR").ok_or(PresetError::MissingElement("VAR"))?;
    let dl = find_child(var, "DL").ok_or(PresetError::MissingElement("DL"))?;
    Ok((dl, find_child(var, "AL")))
}

fn find_cos_entry<'a, 'input>(block: Node<'a, 'input>, key: &str) -> Option<Node<'a, 'input>> {
    block.children().find(|c| c.is_element() && c.tag_name().name() == "E" && c.attribute("K") == Some(key))
}

/// Mục `<E K="key">`: ở `AL` nếu có, không thì ở `DL`.
fn find_layered<'a, 'input>(dl: Node<'a, 'input>, al: Option<Node<'a, 'input>>, key: &str) -> Option<Node<'a, 'input>> {
    al.and_then(|al| find_cos_entry(al, key)).or_else(|| find_cos_entry(dl, key))
}

fn read_cos_number(dl: Node<'_, '_>, al: Option<Node<'_, '_>>, key: &str) -> Option<f64> {
    find_layered(dl, al, key).and_then(|entry| entry.attribute("V")).and_then(parse_number)
}

/// Đọc các thông số ĐANG THỰC SỰ ÁP DỤNG cho layer nền của file `.cos` (`AL` trước, `DL` sau). `white_balance` luôn là
/// `None`: `.cos` lưu White Balance dạng vector RGB, không phải Kelvin/Tint.
pub fn parse_cos(content: &str) -> Result<Params, PresetError> {
    let doc = parse_document(content)?;
    let (dl, al) = cos_layers(&doc)?;
    Ok(Params {
        exposure: read_cos_number(dl, al, "Exposure"),
        saturation: read_cos_number(dl, al, "Saturation"),
        brightness: read_cos_number(dl, al, "Brightness"),
        // "ShadowRecovery" (một số) tương ứng Shadows2012 của Lightroom; "Shadow" (4 số "r;g;b;master") là công cụ cân
        // bằng màu vùng tối, không có tương đương 1-1 bên Lightroom.
        shadows: read_cos_number(dl, al, "ShadowRecovery"),
        white_balance: None,
        rotation: read_cos_number(dl, al, "Rotation").and_then(Rotation::from_cos_degrees),
    })
}

/// Ghi các thông số `Some` của `params` vào bản sao của `original`, trả về nội dung MỚI. Mọi giá trị được kẹp về khoảng
/// hợp lệ của Capture One trước khi ghi; `white_balance` bị bỏ qua (xem `Params`).
///
/// Cùng nguyên tắc lỗi như `update_xmp`: mục tương ứng phải có sẵn, trừ `Brightness` (nhiều file `.cos` không có khoá
/// này). Giá trị được ghi vào đúng khối đang chứa nó (`AL` nếu có ở đó, không thì `DL`).
pub fn update_cos(original: &str, params: &Params) -> Result<String, PresetError> {
    let doc = parse_document(original)?;
    let (dl, al) = cos_layers(&doc)?;
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();

    if let Some(value) = params.exposure {
        push_cos_number(dl, al, "Exposure", CAPTURE_ONE_EXPOSURE.clamp(value), true, &mut edits)?;
    }
    if let Some(value) = params.saturation {
        push_cos_number(dl, al, "Saturation", SLIDER_100.clamp(value), true, &mut edits)?;
    }
    if let Some(value) = params.brightness {
        push_cos_number(dl, al, "Brightness", SLIDER_100.clamp(value), false, &mut edits)?;
    }
    if let Some(value) = params.shadows {
        push_cos_number(dl, al, "ShadowRecovery", SLIDER_100.clamp(value), true, &mut edits)?;
    }
    if let Some(rotation) = params.rotation {
        push_cos_number(dl, al, "Rotation", rotation.to_cos_degrees(), true, &mut edits)?;
    }

    Ok(apply_edits(original, edits))
}

fn push_cos_number(
    dl: Node<'_, '_>,
    al: Option<Node<'_, '_>>,
    key: &str,
    value: f64,
    required: bool,
    edits: &mut Vec<(Range<usize>, String)>,
) -> Result<(), PresetError> {
    let Some(entry) = find_layered(dl, al, key) else {
        return if required { Err(PresetError::MissingAttribute(key.to_string())) } else { Ok(()) };
    };
    let attr = entry.attribute_node("V").ok_or_else(|| PresetError::MissingAttribute(format!("{key}/V")))?;
    if !same_number(attr.value(), value, COS_DECIMALS) {
        edits.push((attr.range_value(), format_cos_number(value)));
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------------
// Áp các đoạn sửa vào văn bản gốc
// ---------------------------------------------------------------------------------------------------------------

/// Sửa từ cuối văn bản lùi về đầu: thay một đoạn ở cuối không làm lệch vị trí (lấy từ văn bản GỐC) của các đoạn còn lại.
fn apply_edits(original: &str, mut edits: Vec<(Range<usize>, String)>) -> String {
    edits.sort_by_key(|(range, _)| std::cmp::Reverse(range.start));
    let mut result = original.to_string();
    for (range, new_value) in edits {
        result.replace_range(range, &new_value);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    /// File `.xmp` tối giản nhưng đủ cấu trúc thật (namespace, vị trí thuộc tính).
    const SAMPLE_XMP: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about=""
    xmlns:tiff="http://ns.adobe.com/tiff/1.0/"
    xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"
   tiff:Orientation="1"
   crs:WhiteBalance="Custom"
   crs:Temperature="5500"
   crs:Tint="+0"
   crs:Exposure2012="+0.50"
   crs:Shadows2012="+10"
   crs:Saturation="-5">
   <crs:ToneCurvePV2012>
    <rdf:Seq>
     <rdf:li>0, 0</rdf:li>
    </rdf:Seq>
   </crs:ToneCurvePV2012>
  </rdf:Description>
 </rdf:RDF>
</x:xmpmeta>
"#;

    /// `AL` ghi đè `Exposure` (−0.3) và `WhiteBalance`; mọi thứ khác chỉ có ở `DL`.
    const SAMPLE_COS: &str = r#"<?xml version="1.0"?>
<IMG>
	<E K="Camera_Model" V="ILCE-7C" />
	<VAR Engine="1300">
		<DL>
			<E K="Brightness" V="0" />
			<E K="Exposure" V="0.2" />
			<E K="Rotation" V="90" />
			<E K="Saturation" V="5" />
			<E K="Shadow" V="0;0;0;0" />
			<E K="ShadowRecovery" V="15" />
			<E K="WhiteBalance" V="2;1;1.5" />
		</DL>
		<AL>
			<E K="Exposure" V="-0.3" />
			<E K="WhiteBalance" V="2.1;1;1.4" />
		</AL>
	</VAR>
</IMG>
"#;

    const XMP_BARE: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about="" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" crs:Exposure2012="+0.00">
  </rdf:Description>
 </rdf:RDF>
</x:xmpmeta>
"#;

    fn exposure(value: f64) -> Params {
        Params { exposure: Some(value), ..Params::default() }
    }

    // ----- đọc ----------------------------------------------------------------------------------------------------

    #[test]
    fn parse_xmp_reads_known_values() {
        let params = parse_xmp(SAMPLE_XMP).unwrap();
        assert_eq!(params.exposure, Some(0.5));
        assert_eq!(params.saturation, Some(-5.0));
        assert_eq!(params.brightness, None, "không có trong file thì là None, không phải lỗi");
        assert_eq!(params.shadows, Some(10.0));
        assert_eq!(params.white_balance, Some(WhiteBalance { temperature: 5500.0, tint: 0.0 }));
        assert_eq!(params.rotation, Some(Rotation::None));
    }

    #[test]
    fn white_balance_attributes_returns_the_raw_text_and_demands_both_attributes() {
        assert_eq!(white_balance_attributes(SAMPLE_XMP), Ok(("5500".to_string(), "+0".to_string())));
        // Chỉ cần có mặt, không cần là số; tiền tố của namespace không quan trọng.
        let odd = SAMPLE_XMP
            .replace("crs:Temperature=\"5500\"", "crs:Temperature=\"As Shot\"")
            .replace("xmlns:crs=", "xmlns:cr=")
            .replace("crs:", "cr:");
        assert_eq!(white_balance_attributes(&odd), Ok(("As Shot".to_string(), "+0".to_string())));
        // Giống `update_xmp` khi ghi White Balance: thiếu thuộc tính nào thì báo đúng thuộc tính đó (Temperature trước).
        let no_temperature = SAMPLE_XMP.replace("   crs:Temperature=\"5500\"\n", "");
        let no_tint = SAMPLE_XMP.replace("   crs:Tint=\"+0\"\n", "");
        let wb = Params { white_balance: Some(WhiteBalance { temperature: 5000.0, tint: 1.0 }), ..Params::default() };
        for (xmp, missing) in [(&no_temperature, "crs:Temperature"), (&no_tint, "crs:Tint")] {
            let expected = Err(PresetError::MissingAttribute(missing.to_string()));
            assert_eq!(white_balance_attributes(xmp), expected);
            assert_eq!(update_xmp(xmp, &wb).map(drop), expected.map(drop), "cùng lỗi với update_xmp");
        }
        assert!(matches!(white_balance_attributes("không phải xml"), Err(PresetError::Xml(_))));
        assert_eq!(white_balance_attributes("<a/>"), Err(PresetError::MissingElement("Description")));
    }

    #[test]
    fn parse_cos_prefers_al_over_dl() {
        let params = parse_cos(SAMPLE_COS).unwrap();
        assert_eq!(params.exposure, Some(-0.3), "Exposure phải lấy ở AL (-0.3), không phải DL (0.2)");
        // Chỉ có ở DL thì vẫn đọc được từ DL: AL là ưu tiên khi CÓ, không phải nguồn duy nhất.
        assert_eq!(params.saturation, Some(5.0));
        assert_eq!(params.brightness, Some(0.0));
        assert_eq!(params.shadows, Some(15.0), "lấy từ ShadowRecovery, không phải Shadow");
        assert_eq!(params.rotation, Some(Rotation::Cw90));
        assert_eq!(params.white_balance, None, ".cos lưu White Balance dạng vector, không đọc ở đây");
    }

    #[test]
    fn two_photos_with_the_same_dl_but_different_al_read_differently() {
        // Tái hiện lỗi thật của bản chỉ đọc DL: hai ảnh cùng baseline `Exposure=0` ở DL nhưng ảnh thứ hai có thêm
        // `Exposure=0.4` ở AL phải cho kết quả khác nhau.
        let unchanged =
            "<IMG><VAR><DL><E K=\"Exposure\" V=\"0\"/></DL><AL><E K=\"Basic_Rating\" V=\"0\"/></AL></VAR></IMG>";
        let brightened =
            "<IMG><VAR><DL><E K=\"Exposure\" V=\"0\"/></DL><AL><E K=\"Exposure\" V=\"0.4\"/></AL></VAR></IMG>";
        assert_eq!(parse_cos(unchanged).unwrap().exposure, Some(0.0));
        assert_eq!(parse_cos(brightened).unwrap().exposure, Some(0.4));
    }

    #[test]
    fn a_cos_without_al_reads_from_dl_alone() {
        let cos = "<IMG><VAR><DL><E K=\"Exposure\" V=\"1.5\"/></DL></VAR></IMG>";
        assert_eq!(parse_cos(cos).unwrap().exposure, Some(1.5));
    }

    #[test]
    fn malformed_files_report_which_part_is_missing() {
        assert!(matches!(parse_xmp("không phải xml"), Err(PresetError::Xml(_))));
        assert!(matches!(parse_cos("<IMG/>"), Err(PresetError::MissingElement("VAR"))));
        assert!(matches!(parse_cos("<IMG><VAR/></IMG>"), Err(PresetError::MissingElement("DL"))));
        assert!(matches!(
            parse_xmp("<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"/>"),
            Err(PresetError::MissingElement("Description"))
        ));
    }

    #[test]
    fn non_finite_or_garbage_numbers_read_as_missing() {
        let xmp = r#"<rdf:Description xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"
            xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" crs:Exposure2012="NaN" crs:Saturation="inf"
            crs:Shadows2012="abc" crs:Brightness="+7"/>"#;
        let params = parse_xmp(xmp).unwrap();
        assert_eq!((params.exposure, params.saturation, params.shadows), (None, None, None));
        assert_eq!(params.brightness, Some(7.0));
        let cos = "<IMG><VAR><DL><E K=\"Exposure\" V=\"NaN\"/></DL></VAR></IMG>";
        assert_eq!(parse_cos(cos).unwrap().exposure, None);
    }

    // ----- ghi: chỉ đổi đúng phần được yêu cầu --------------------------------------------------------------------

    #[test]
    fn update_xmp_changes_only_the_requested_fields() {
        let change = Params { exposure: Some(1.25), rotation: Some(Rotation::Cw180), ..Params::default() };
        let updated = update_xmp(SAMPLE_XMP, &change).unwrap();

        assert!(updated.contains(r#"crs:Exposure2012="+1.25""#));
        assert!(updated.contains(r#"tiff:Orientation="3""#));
        for untouched in [r#"crs:Saturation="-5""#, r#"crs:Shadows2012="+10""#, r#"crs:Temperature="5500""#] {
            assert!(updated.contains(untouched), "{untouched}");
        }
        assert!(updated.contains("<crs:ToneCurvePV2012>"));

        let reparsed = parse_xmp(&updated).unwrap();
        assert_eq!((reparsed.exposure, reparsed.rotation), (Some(1.25), Some(Rotation::Cw180)));
        // Mọi byte ngoài hai giá trị vừa đổi đều nguyên văn.
        let expected = SAMPLE_XMP
            .replace(r#"crs:Exposure2012="+0.50""#, r#"crs:Exposure2012="+1.25""#)
            .replace(r#"tiff:Orientation="1""#, r#"tiff:Orientation="3""#);
        assert_eq!(updated, expected);
    }

    #[test]
    fn update_cos_changes_only_the_requested_fields() {
        let change = Params { saturation: Some(-8.0), ..Params::default() };
        let updated = update_cos(SAMPLE_COS, &change).unwrap();
        assert_eq!(updated, SAMPLE_COS.replace(r#"K="Saturation" V="5""#, r#"K="Saturation" V="-8""#));
        let reparsed = parse_cos(&updated).unwrap();
        assert_eq!((reparsed.saturation, reparsed.exposure), (Some(-8.0), Some(-0.3)));
    }

    #[test]
    fn update_cos_writes_into_the_layer_that_holds_the_value() {
        // Exposure có ở cả DL (0.2) lẫn AL (-0.3): phải ghi vào AL, nơi đang có hiệu lực, DL giữ nguyên.
        let updated = update_cos(SAMPLE_COS, &exposure(1.1)).unwrap();
        assert!(updated.contains(r#"K="Exposure" V="1.1""#));
        assert!(!updated.contains(r#"K="Exposure" V="-0.3""#), "giá trị AL cũ không được sót lại");
        assert!(updated.contains(r#"K="Exposure" V="0.2""#), "DL là baseline, giữ nguyên");
        assert_eq!(parse_cos(&updated).unwrap().exposure, Some(1.1), "đọc lại phải ra đúng giá trị vừa ghi");

        // Saturation chỉ có ở DL: ghi vào DL.
        let updated = update_cos(SAMPLE_COS, &Params { saturation: Some(9.0), ..Params::default() }).unwrap();
        assert_eq!(parse_cos(&updated).unwrap().saturation, Some(9.0));
    }

    #[test]
    fn rotation_is_written_to_cos_and_xmp() {
        let change = Params { rotation: Some(Rotation::Cw270), ..Params::default() };
        assert_eq!(parse_cos(&update_cos(SAMPLE_COS, &change).unwrap()).unwrap().rotation, Some(Rotation::Cw270));
        assert_eq!(parse_xmp(&update_xmp(SAMPLE_XMP, &change).unwrap()).unwrap().rotation, Some(Rotation::Cw270));
    }

    #[test]
    fn a_missing_brightness_is_skipped_but_other_missing_fields_are_errors() {
        let brightness = Params { brightness: Some(5.0), ..Params::default() };
        assert_eq!(update_xmp(SAMPLE_XMP, &brightness).unwrap(), SAMPLE_XMP, "XMP PV2012 không có Brightness");
        let cos_without = "<IMG><VAR><DL><E K=\"Exposure\" V=\"0.2\"/></DL></VAR></IMG>";
        assert_eq!(update_cos(cos_without, &brightness).unwrap(), cos_without);
        // Có Brightness thì ghi bình thường, kể cả khi đi kèm thông số khác.
        let both = Params { brightness: Some(20.0), exposure: Some(1.1), ..Params::default() };
        let updated = update_cos(cos_without, &both).unwrap();
        assert!(updated.contains(r#"V="1.1""#) && !updated.contains("Brightness"));
        assert!(update_cos(SAMPLE_COS, &brightness).unwrap().contains(r#"K="Brightness" V="5""#));

        let saturation = Params { saturation: Some(10.0), ..Params::default() };
        assert_eq!(update_xmp(XMP_BARE, &saturation), Err(PresetError::MissingAttribute("crs:Saturation".to_string())));
        assert_eq!(update_cos(cos_without, &saturation), Err(PresetError::MissingAttribute("Saturation".to_string())));
        let shadows = Params { shadows: Some(1.0), ..Params::default() };
        assert_eq!(update_cos(cos_without, &shadows), Err(PresetError::MissingAttribute("ShadowRecovery".to_string())));
        let rotation = Params { rotation: Some(Rotation::Cw90), ..Params::default() };
        assert_eq!(update_xmp(XMP_BARE, &rotation), Err(PresetError::MissingAttribute("tiff:Orientation".to_string())));
        let wb = Params { white_balance: Some(WhiteBalance { temperature: 5000.0, tint: 0.0 }), ..Params::default() };
        assert_eq!(update_xmp(XMP_BARE, &wb), Err(PresetError::MissingAttribute("crs:Temperature".to_string())));
    }

    #[test]
    fn update_cos_ignores_white_balance() {
        let wb = Params { white_balance: Some(WhiteBalance { temperature: 5000.0, tint: 3.0 }), ..Params::default() };
        assert_eq!(update_cos(SAMPLE_COS, &wb).unwrap(), SAMPLE_COS);
    }

    // ----- ghi: kẹp giá trị -----------------------------------------------------------------------------------------

    #[test]
    fn values_are_clamped_to_what_the_target_app_accepts() {
        let wild = Params {
            exposure: Some(9.0),
            saturation: Some(250.0),
            brightness: Some(-400.0),
            shadows: Some(1e9),
            white_balance: Some(WhiteBalance { temperature: 999_999.0, tint: -999.0 }),
            ..Params::default()
        };
        let xmp = "<rdf:Description xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\" \
                   xmlns:crs=\"http://ns.adobe.com/camera-raw-settings/1.0/\" crs:Exposure2012=\"0\" crs:Saturation=\"0\" \
                   crs:Brightness=\"0\" crs:Shadows2012=\"0\" crs:Temperature=\"5500\" crs:Tint=\"0\"/>";
        let reparsed = parse_xmp(&update_xmp(xmp, &wild).unwrap()).unwrap();
        assert_eq!(reparsed.exposure, Some(5.0));
        assert_eq!(
            (reparsed.saturation, reparsed.brightness, reparsed.shadows),
            (Some(100.0), Some(-100.0), Some(100.0))
        );
        assert_eq!(reparsed.white_balance, Some(WhiteBalance { temperature: 50000.0, tint: -150.0 }));

        let too_cold =
            Params { white_balance: Some(WhiteBalance { temperature: 1.0, tint: 999.0 }), ..Params::default() };
        let reparsed = parse_xmp(&update_xmp(xmp, &too_cold).unwrap()).unwrap();
        assert_eq!(reparsed.white_balance, Some(WhiteBalance { temperature: 2000.0, tint: 150.0 }));

        let cos =
            update_cos(SAMPLE_COS, &Params { exposure: Some(4.7), saturation: Some(-300.0), ..Params::default() })
                .unwrap();
        let reparsed = parse_cos(&cos).unwrap();
        assert_eq!((reparsed.exposure, reparsed.saturation), (Some(4.0), Some(-100.0)), "C1 chỉ cho ±4 EV");
    }

    // ----- ghi: định dạng số ------------------------------------------------------------------------------------------

    #[test]
    fn zero_and_tiny_negatives_never_produce_plus_minus_zero() {
        assert_eq!(format_xmp_number(-0.0, 0), "0");
        assert_eq!(format_xmp_number(-0.0, 2), "0.00");
        assert_eq!(format_xmp_number(0.0, 2), "0.00");
        assert_eq!(format_xmp_number(-0.004, 2), "0.00", "làm tròn về 0 thì không có dấu");
        assert_eq!(format_xmp_number(-0.4, 0), "0");
        assert_eq!(format_xmp_number(0.004, 2), "0.00");
        assert_eq!(format_xmp_number(0.5, 2), "+0.50");
        assert_eq!(format_xmp_number(-1.25, 2), "-1.25");
        assert_eq!(format_xmp_number(31.0, 0), "+31");
        assert_eq!(format_xmp_number(-12.0, 0), "-12");
        assert_eq!(format_cos_number(-0.0), "0");
        assert_eq!(format_cos_number(-0.0000001), "0");

        // Đường đi đầy đủ: -0.0 ghi vào file thành "0.00", không phải "+-0.00".
        let updated = update_xmp(SAMPLE_XMP, &exposure(-0.0)).unwrap();
        assert!(updated.contains(r#"crs:Exposure2012="0.00""#), "{updated}");
        assert!(!updated.contains("+-"));
    }

    #[test]
    fn floating_point_noise_is_not_written_into_cos_files() {
        assert_eq!(format_cos_number(0.1 + 0.2), "0.3");
        assert_eq!(format_cos_number(2.1 + 0.7), "2.8");
        assert_eq!(format_cos_number(-0.3 + 0.1), "-0.2");
        assert_eq!(format_cos_number(1e-7 + 1.0), "1");
        assert_eq!(format_cos_number(0.123456789), "0.123457");
        assert_eq!(format_cos_number(15.0), "15");
        let updated = update_cos(SAMPLE_COS, &exposure(0.1 + 0.2)).unwrap();
        assert!(updated.contains(r#"K="Exposure" V="0.3""#), "{updated}");
        assert!(!updated.contains("0.30000000000000004"));
    }

    #[test]
    fn values_that_do_not_change_keep_the_original_text() {
        // `+0.50` đã là 0.5 nên không bị ghi lại; `0.20` ở DL không liên quan.
        assert_eq!(update_xmp(SAMPLE_XMP, &exposure(0.5)).unwrap(), SAMPLE_XMP);
        assert_eq!(update_xmp(SAMPLE_XMP, &exposure(0.504)).unwrap(), SAMPLE_XMP, "khác dưới độ chính xác sẽ ghi");
        let cos = "<IMG><VAR><DL><E K=\"Exposure\" V=\"0.40\"/></DL></VAR></IMG>";
        assert_eq!(update_cos(cos, &exposure(0.4)).unwrap(), cos);
        let all_same = Params {
            exposure: Some(0.5),
            saturation: Some(-5.0),
            shadows: Some(10.0),
            white_balance: Some(WhiteBalance { temperature: 5500.0, tint: 0.0 }),
            rotation: Some(Rotation::None),
            ..Params::default()
        };
        assert_eq!(update_xmp(SAMPLE_XMP, &all_same).unwrap(), SAMPLE_XMP);
    }

    #[test]
    fn white_balance_is_written_in_lightroom_style() {
        let wb = Params { white_balance: Some(WhiteBalance { temperature: 5499.6, tint: 7.4 }), ..Params::default() };
        let updated = update_xmp(SAMPLE_XMP, &wb).unwrap();
        assert!(updated.contains(r#"crs:Temperature="5500""#), "không dấu cộng ở Temperature");
        assert!(updated.contains(r#"crs:Tint="+7""#));
        let wb = Params { white_balance: Some(WhiteBalance { temperature: 3200.0, tint: -12.0 }), ..Params::default() };
        let updated = update_xmp(SAMPLE_XMP, &wb).unwrap();
        assert!(updated.contains(r#"crs:Temperature="3200""#) && updated.contains(r#"crs:Tint="-12""#));
    }

    // ----- giữ nguyên phần còn lại của file ----------------------------------------------------------------------------

    #[test]
    fn crlf_comments_xpacket_and_padding_are_preserved_byte_for_byte() {
        let xmp = format!(
            "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\r\n\
                   <x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><!-- giữ nguyên -->\r\n\
                   <rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\r\n\
                   <rdf:Description xmlns:crs='http://ns.adobe.com/camera-raw-settings/1.0/' crs:Exposure2012='+0.50'>\r\n\
                   </rdf:Description></rdf:RDF></x:xmpmeta>\r\n\
                   {pad}\r\n<?xpacket end=\"w\"?>",
            pad = " ".repeat(200)
        );
        let updated = update_xmp(&xmp, &exposure(-1.0)).unwrap();
        assert_eq!(
            updated,
            xmp.replace("'+0.50'", "'-1.00'"),
            "dấu nháy đơn, CRLF, xpacket và phần đệm đều nguyên văn"
        );
        assert_eq!(parse_xmp(&updated).unwrap().exposure, Some(-1.0));
    }

    #[test]
    fn a_leading_byte_order_mark_is_accepted_and_kept() {
        let bom_cos = format!("\u{feff}{SAMPLE_COS}");
        let updated = update_cos(&bom_cos, &exposure(1.0)).unwrap();
        assert!(updated.starts_with('\u{feff}'));
        assert_eq!(parse_cos(&updated).unwrap().exposure, Some(1.0));
        let bom_xmp = format!("\u{feff}{SAMPLE_XMP}");
        let updated = update_xmp(&bom_xmp, &exposure(1.0)).unwrap();
        assert!(updated.starts_with('\u{feff}'));
        assert_eq!(parse_xmp(&updated).unwrap().exposure, Some(1.0));
    }

    // ----- xoay ---------------------------------------------------------------------------------------------------------

    #[test]
    fn rotation_exif_mapping_round_trips() {
        for degrees in [0.0, 90.0, 180.0, 270.0] {
            let rotation = Rotation::from_cos_degrees(degrees).unwrap();
            let code = rotation.to_exif_orientation();
            assert_eq!(Rotation::from_exif_orientation(code), Some(rotation));
            assert_eq!(rotation.to_cos_degrees(), degrees);
        }
    }

    #[test]
    fn rotation_rejects_mirrored_codes_and_odd_angles() {
        for mirrored in [0, 2, 4, 5, 7, 9] {
            assert_eq!(Rotation::from_exif_orientation(mirrored), None, "{mirrored}");
        }
        for odd in [45.0, 91.0, 135.0] {
            assert_eq!(Rotation::from_cos_degrees(odd), None, "{odd}");
        }
        assert_eq!(Rotation::from_cos_degrees(360.0), Some(Rotation::None));
        assert_eq!(Rotation::from_cos_degrees(-90.0), Some(Rotation::Cw270));
        assert_eq!(Rotation::from_cos_degrees(89.6), Some(Rotation::Cw90));
        assert_eq!(Rotation::from_cos_degrees(f64::MAX), None);
    }

    #[test]
    fn a_mirrored_orientation_in_the_xmp_reads_as_no_rotation() {
        let xmp = SAMPLE_XMP.replace(r#"tiff:Orientation="1""#, r#"tiff:Orientation="2""#);
        assert_eq!(parse_xmp(&xmp).unwrap().rotation, None);
    }
}
