//! Hai tab chuyển đổi preset: Preset và C1 → XMP Mix (`_build_tab_lr_c1`, `_build_tab_c1_xmp`), tách khỏi giao diện.
//!
//! - Tab Preset có ba chế độ (`PresetMode`), cả ba chỉ cần chọn thư mục nguồn: LR → C1, C1 → C1 và LR → LR.
//! - Tab C1 → XMP Mix chỉ có một luồng: lấy thông số từ `.cos`, cộng bù trừ rồi ghi vào bản sao của file XMP mẫu.
//!
//! LR → C1 không tự tính gì: app đọc từng file Lightroom trong thư mục, gói gửi server (`lr_xmp_to_c1.php`) rồi ghi kết
//! quả `.costyle` ngay cạnh file nguồn. Server trừ phí NGAY trong từng request chuyển đổi (không gọi
//! `deduct_balance.php`) và trả số dư mới trong phản hồi.
//!
//! Phần còn lại tính ngay trên máy: lõi đọc/sửa `.xmp`/`.cos` ở `preset`, cách áp ô tick và bù trừ ở `c1sync`. Ở đây là các
//! kiểu dùng chung (kiểu xử lý lô `C1Mode`, ô tick, ô bù trừ), đóng gói lô gửi `c1_to_xmp.php`, đọc phản hồi và ghi kết
//! quả ra đĩa. Server chỉ còn được hỏi White Balance của luồng C1 → XMP Mix (quy đổi vector → Temperature/Tint nằm ở
//! server), và khi đó vẫn trừ phí NGAY trong request đó; mọi trường hợp khác trừ phí qua `deduct_balance.php` như các
//! công cụ chạy trên máy. Việc gọi mạng nằm ở `service`.

use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
};

use chrono::NaiveDateTime;
use serde_json::{Map, Value};

use super::{pathutil, preset::PresetError, pytext};
use crate::{pycompat, session::Deduction};

// ---------------------------------------------------------------------------------------------------------------
// Chế độ và tuỳ chọn của hai tab
// ---------------------------------------------------------------------------------------------------------------

/// Ba kiểu xử lý lô `.cos`/`.xmp` (`c1x_mode_var` của bản Python). Người dùng không chọn kiểu này trực tiếp nữa: tab
/// C1 → XMP Mix luôn chạy `C1ToLr`, còn hai kiểu sửa tại chỗ là chế độ C1 → C1 và LR → LR của tab Preset (xem
/// [`PresetMode::batch_mode`]).
///
/// - `C1ToLr`: cần một file XMP mẫu, xuất file `.xmp` mới ra thư mục do người dùng chọn.
/// - `C1ToC1`: chỉnh thẳng trong các file `.cos`; bản gốc được sao lưu rồi file mới ghi đè đúng chỗ cũ.
/// - `LrToLr`: như `C1ToC1` nhưng trên các file `.xmp`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum C1Mode {
    #[default]
    C1ToLr,
    C1ToC1,
    LrToLr,
}

impl C1Mode {
    pub const ALL: [C1Mode; 3] = [C1Mode::C1ToLr, C1Mode::C1ToC1, C1Mode::LrToLr];

    /// Giá trị gửi lên server (`mode` trong `batch_json`) và ghi vào log sử dụng.
    pub fn code(self) -> &'static str {
        match self {
            C1Mode::C1ToLr => "c1_to_lr",
            C1Mode::C1ToC1 => "c1_to_c1",
            C1Mode::LrToLr => "lr_to_lr",
        }
    }

    /// Đuôi file nguồn trong thư mục (`ext` của `start_c1_to_xmp_conversion`).
    pub fn source_ext(self) -> &'static str {
        if self == C1Mode::LrToLr { ".xmp" } else { ".cos" }
    }

    /// Chỉ `C1ToLr` cần file XMP mẫu và hỏi thư mục xuất.
    pub fn needs_template(self) -> bool {
        self == C1Mode::C1ToLr
    }

    /// Hai chế độ còn lại ghi đè tại chỗ và tự tạo thư mục sao lưu.
    pub fn in_place(self) -> bool {
        !self.needs_template()
    }

    /// `C1ToC1`: WhiteBalance của `.cos` lưu dạng vector RGB nên ô WB bị khoá (và bỏ tick).
    pub fn wb_locked(self) -> bool {
        self == C1Mode::C1ToC1
    }

    /// `LrToLr`: XMP hiện đại không có thuộc tính Brightness riêng nên ô Brightness bị khoá (và bỏ tick).
    pub fn brightness_locked(self) -> bool {
        self == C1Mode::LrToLr
    }

    /// Góc xoay chỉ có nghĩa khi chép từ `.cos` sang `.xmp` (không có "bù trừ" cho góc xoay), nên hai chế độ sửa tại
    /// chỗ khoá ô Rotation (và bỏ tick).
    pub fn rotation_locked(self) -> bool {
        self != C1Mode::C1ToLr
    }
}

/// Ba chế độ của tab Preset. Cả ba chỉ cần chọn thư mục nguồn (không dùng file XMP mẫu, không hỏi thư mục xuất).
///
/// - `LrToC1`: chuyển các file preset Lightroom (`.xmp`, `.lrtemplate`) trong thư mục thành style Capture One
///   (`.costyle`) nhờ server; mỗi file nguồn ra một file `.costyle` ngay trong thư mục đó.
/// - `C1ToC1`: cộng bù trừ thẳng vào các file `.cos` trong thư mục (ghi đè tại chỗ, bản gốc được sao lưu).
/// - `LrToLr`: như `C1ToC1` nhưng trên các file `.xmp`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PresetMode {
    #[default]
    LrToC1,
    C1ToC1,
    LrToLr,
}

impl PresetMode {
    pub const ALL: [PresetMode; 3] = [PresetMode::LrToC1, PresetMode::C1ToC1, PresetMode::LrToLr];

    /// Khoá i18n của nút chọn chế độ.
    pub fn label_key(self) -> &'static str {
        match self {
            PresetMode::LrToC1 => "mode_preset_lrc1",
            PresetMode::C1ToC1 => "mode_preset_c1c1",
            PresetMode::LrToLr => "mode_preset_lrlr",
        }
    }

    /// Khoá i18n của dòng mô tả dưới thanh chọn chế độ.
    pub fn hint_key(self) -> &'static str {
        match self {
            PresetMode::LrToC1 => "lbl_preset_lrc1",
            PresetMode::C1ToC1 => "lbl_preset_c1c1",
            PresetMode::LrToLr => "lbl_preset_lrlr",
        }
    }

    /// Khoá giá trong bảng giá của server. Mỗi chế độ giữ đúng khoá giá của công cụ cũ mà nó thuộc về: LR → C1 là
    /// `lr_c1` (server trừ phí từng file); hai chế độ sửa tại chỗ từng nằm ở tab C1 → XMP nên vẫn là `c1_xmp` (trừ một lần
    /// cho cả lô).
    pub fn cost_key(self) -> &'static str {
        match self {
            PresetMode::LrToC1 => "lr_c1",
            PresetMode::C1ToC1 | PresetMode::LrToLr => "c1_xmp",
        }
    }

    /// Kiểu xử lý lô `.cos`/`.xmp` tương ứng; `None` với LR → C1 (đi qua `lr_xmp_to_c1.php`, không có thông số).
    pub fn batch_mode(self) -> Option<C1Mode> {
        match self {
            PresetMode::LrToC1 => None,
            PresetMode::C1ToC1 => Some(C1Mode::C1ToC1),
            PresetMode::LrToLr => Some(C1Mode::LrToLr),
        }
    }

    /// Chỉ hai chế độ sửa tại chỗ có ô tick và ô bù trừ.
    pub fn has_params(self) -> bool {
        self.batch_mode().is_some()
    }

    /// Ô White Balance bị khoá (và bỏ tick) ở C1 → C1: WhiteBalance của `.cos` lưu dạng vector RGB.
    pub fn wb_locked(self) -> bool {
        self.batch_mode().is_some_and(C1Mode::wb_locked)
    }

    /// Ô Brightness bị khoá (và bỏ tick) ở LR → LR: XMP hiện đại không có thuộc tính Brightness riêng.
    pub fn brightness_locked(self) -> bool {
        self.batch_mode().is_some_and(C1Mode::brightness_locked)
    }
}

/// Sáu ô tick chọn thông số cần đồng bộ: năm ô đầu mặc định bật, `rotation` mặc định tắt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct C1Checks {
    pub exposure: bool,
    pub brightness: bool,
    pub wb: bool,
    pub shadows: bool,
    pub saturation: bool,
    /// Chép góc xoay của `.cos` sang `tiff:Orientation` của XMP mẫu (chỉ C1 → LR). Không có ô bù trừ và không gửi lên
    /// server (`batch_payload` không có khoá này).
    pub rotation: bool,
}

impl Default for C1Checks {
    fn default() -> Self {
        C1Checks { exposure: true, brightness: true, wb: true, shadows: true, saturation: true, rotation: false }
    }
}

impl C1Checks {
    /// `c1x_toggle_mode`: đổi chế độ thì ô bị khoá được bỏ tick. Khi đổi sang chế độ khác, ô chỉ được mở khoá chứ KHÔNG
    /// được tick lại (Python chỉ `configure(state="normal")`).
    pub fn on_mode_selected(&mut self, mode: C1Mode) {
        if mode.wb_locked() {
            self.wb = false;
        }
        if mode.brightness_locked() {
            self.brightness = false;
        }
        if mode.rotation_locked() {
            self.rotation = false;
        }
    }
}

/// Sáu giá trị bù trừ đã đổi sang số.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct C1Offsets {
    pub exposure: f64,
    pub brightness: i64,
    pub temp: i64,
    pub tint: i64,
    pub shadows: i64,
    pub saturation: i64,
}

/// Một trong sáu ô bù trừ (để báo ô nào nhập sai).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OffsetField {
    Exposure,
    Brightness,
    Temp,
    Tint,
    Shadows,
    Saturation,
}

impl OffsetField {
    /// Khoá i18n của nhãn ô (cùng nhãn với ô tick tương ứng).
    pub fn label_key(self) -> &'static str {
        match self {
            OffsetField::Exposure => "chk_c1x_exposure",
            OffsetField::Brightness => "chk_c1x_brightness",
            OffsetField::Temp => "chk_c1x_wb",
            OffsetField::Tint => "lbl_c1x_tint",
            OffsetField::Shadows => "chk_c1x_shadows",
            OffsetField::Saturation => "chk_c1x_saturation",
        }
    }
}

/// Ô bù trừ có chữ không đổi được sang số.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BadOffset {
    pub field: OffsetField,
    pub text: String,
}

/// Chữ trong sáu ô bù trừ (`tk.DoubleVar` / `tk.IntVar`). Chỉ đổi sang số khi bấm nút bắt đầu: người dùng có thể đang gõ
/// dở, nên chữ không hợp lệ được giữ nguyên trong ô.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct C1OffsetText {
    pub exposure: String,
    pub brightness: String,
    pub temp: String,
    pub tint: String,
    pub shadows: String,
    pub saturation: String,
}

impl Default for C1OffsetText {
    fn default() -> Self {
        let zero = || "0".to_string();
        C1OffsetText {
            exposure: "0.0".to_string(),
            brightness: zero(),
            temp: zero(),
            tint: zero(),
            shadows: zero(),
            saturation: zero(),
        }
    }
}

impl C1OffsetText {
    /// Đổi cả sáu ô sang số, theo thứ tự của `payload_obj` trong Python; ô sai đầu tiên là lỗi.
    pub fn parse(&self) -> Result<C1Offsets, BadOffset> {
        let bad = |field, text: &str| BadOffset { field, text: text.to_string() };
        Ok(C1Offsets {
            exposure: parse_float_field(&self.exposure).ok_or_else(|| bad(OffsetField::Exposure, &self.exposure))?,
            brightness: parse_int_field(&self.brightness)
                .ok_or_else(|| bad(OffsetField::Brightness, &self.brightness))?,
            temp: parse_int_field(&self.temp).ok_or_else(|| bad(OffsetField::Temp, &self.temp))?,
            tint: parse_int_field(&self.tint).ok_or_else(|| bad(OffsetField::Tint, &self.tint))?,
            shadows: parse_int_field(&self.shadows).ok_or_else(|| bad(OffsetField::Shadows, &self.shadows))?,
            saturation: parse_int_field(&self.saturation)
                .ok_or_else(|| bad(OffsetField::Saturation, &self.saturation))?,
        })
    }
}

/// Chữ trong ô số thực (`DoubleVar.get`): số thập phân hữu hạn. Dùng cách đọc của Tcl chứ không phải `float()` của
/// Python, nên "1_0" không hợp lệ; `inf` và `nan` bị từ chối vì JSON không có giá trị đó.
pub fn parse_float_field(text: &str) -> Option<f64> {
    text.trim().parse::<f64>().ok().filter(|f| f.is_finite())
}

/// Chữ trong ô số nguyên (`IntVar.get`): số nguyên thập phân, hoặc số thực hữu hạn thì bỏ phần lẻ. (Tk còn hiểu "010" là
/// hệ tám và "0x10" là hệ mười sáu; bản Rust coi là thập phân/không hợp lệ.)
pub fn parse_int_field(text: &str) -> Option<i64> {
    let text = text.trim();
    let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
    if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
        return text.parse().ok();
    }
    let value = parse_float_field(text)?;
    (value.abs() < 9.0e18).then(|| value.trunc() as i64)
}

/// Cụm `[−][ô nhập][+]` của một thông số bù trừ (`make_stepper`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stepper {
    pub step: f64,
    pub min: f64,
    pub max: f64,
    /// Ô số thực (làm tròn 2 chữ số thập phân) hay số nguyên.
    pub float: bool,
}

pub const STEP_EXPOSURE: Stepper = Stepper { step: 0.1, min: -5.0, max: 5.0, float: true };
pub const STEP_BRIGHTNESS: Stepper = Stepper { step: 1.0, min: -50.0, max: 50.0, float: false };
pub const STEP_TEMP: Stepper = Stepper { step: 50.0, min: -20000.0, max: 20000.0, float: false };
pub const STEP_TINT: Stepper = Stepper { step: 1.0, min: -150.0, max: 150.0, float: false };
pub const STEP_SHADOWS: Stepper = Stepper { step: 1.0, min: -100.0, max: 100.0, float: false };
pub const STEP_SATURATION: Stepper = Stepper { step: 1.0, min: -100.0, max: 100.0, float: false };

impl Stepper {
    /// Bấm `−` (`direction` < 0) hoặc `+` (`direction` > 0): chữ mới của ô. Chữ hiện tại không đọc được thì coi là 0.
    pub fn press(self, text: &str, direction: i32) -> String {
        let current = if self.float { parse_float_field(text) } else { parse_int_field(text).map(|v| v as f64) };
        let value = (current.unwrap_or(0.0) + f64::from(direction) * self.step).min(self.max).max(self.min);
        if self.float {
            // `round(v, 2)` của Python làm tròn theo giá trị nhị phân chính xác, `{:.2}` của Rust cũng vậy.
            let rounded = format!("{value:.2}").parse().unwrap_or(value);
            format!("{rounded:?}")
        } else {
            // `int(round(v))`: làm tròn về số chẵn khi đúng giữa hai số nguyên.
            (value.round_ties_even() as i64).to_string()
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Đọc file nguồn và đóng gói lô
// ---------------------------------------------------------------------------------------------------------------

/// Tên các file nguồn trong thư mục: `sorted(f for f in os.listdir(folder) if f.lower().endswith(ext))`.
/// Mục thư mục có đuôi trùng cũng được tính (như Python) và sẽ báo lỗi ở bước đọc.
pub fn source_files(folder: &Path, mode: C1Mode) -> io::Result<Vec<String>> {
    let ext = mode.source_ext();
    let mut names: Vec<String> =
        pathutil::listdir(folder)?.into_iter().filter(|name| name.to_lowercase().ends_with(ext)).collect();
    names.sort();
    Ok(names)
}

/// Một file nguồn trong lô gửi server. Khoá `cos_data` giữ nguyên cho cả chế độ `.xmp`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BatchItem {
    pub filename: String,
    pub cos_data: String,
}

/// Bước "đóng gói" duy nhất ở máy khách: đọc toàn bộ file nguồn vào RAM (`encoding='utf-8', errors='ignore'`).
/// File không đọc được được báo qua `on_error(tên, lỗi)` và bị bỏ qua.
pub fn read_items(folder: &Path, names: &[String], mut on_error: impl FnMut(&str, &io::Error)) -> Vec<BatchItem> {
    let mut items = Vec::with_capacity(names.len());
    for name in names {
        match pytext::read_text_ignore(&folder.join(name)) {
            Ok(cos_data) => items.push(BatchItem { filename: name.clone(), cos_data }),
            Err(e) => on_error(name, &e),
        }
    }
    items
}

/// Như `read_items` nhưng đọc NGUYÊN VĂN (UTF-8 nghiêm ngặt, giữ nguyên `\r\n`) cho hai chế độ sửa tại chỗ: file sẽ bị ghi
/// đè nên không được lặng lẽ bỏ byte lạ hay đổi dấu xuống dòng. File không đọc được hoặc không phải UTF-8 được báo qua
/// `on_error(tên, lỗi)` và bị bỏ qua, file gốc không bị đụng tới.
pub fn read_items_exact(folder: &Path, names: &[String], mut on_error: impl FnMut(&str, &io::Error)) -> Vec<BatchItem> {
    let mut items = Vec::with_capacity(names.len());
    for name in names {
        match fs::read_to_string(folder.join(name)) {
            Ok(cos_data) => items.push(BatchItem { filename: name.clone(), cos_data }),
            Err(e) => on_error(name, &e),
        }
    }
    items
}

/// Đọc file nguồn theo chế độ: chế độ tạo file mới chỉ đọc (như bản Python, bỏ byte lạ), hai chế độ sửa tại chỗ đọc
/// nguyên văn.
pub fn read_sources(
    mode: C1Mode,
    folder: &Path,
    names: &[String],
    on_error: impl FnMut(&str, &io::Error),
) -> Vec<BatchItem> {
    if mode.in_place() { read_items_exact(folder, names, on_error) } else { read_items(folder, names, on_error) }
}

/// `payload_obj` của `_c1x_send_batch`, đúng thứ tự khoá của Python.
pub fn batch_payload(
    mode: C1Mode,
    checks: &C1Checks,
    offsets: &C1Offsets,
    items: &[BatchItem],
    template: Option<&str>,
) -> Value {
    let mut obj = Map::new();
    obj.insert("mode".into(), Value::from(mode.code()));
    obj.insert("opt_exposure".into(), Value::from(checks.exposure));
    obj.insert("opt_brightness".into(), Value::from(checks.brightness));
    obj.insert("opt_wb".into(), Value::from(checks.wb));
    obj.insert("opt_shadows".into(), Value::from(checks.shadows));
    obj.insert("opt_saturation".into(), Value::from(checks.saturation));
    obj.insert("exp_offset".into(), Value::from(offsets.exposure));
    obj.insert("bri_offset".into(), Value::from(offsets.brightness));
    obj.insert("temp_offset".into(), Value::from(offsets.temp));
    obj.insert("tint_offset".into(), Value::from(offsets.tint));
    obj.insert("sha_offset".into(), Value::from(offsets.shadows));
    obj.insert("sat_offset".into(), Value::from(offsets.saturation));
    let items = items
        .iter()
        .map(|item| {
            let mut entry = Map::new();
            entry.insert("filename".into(), Value::from(item.filename.as_str()));
            entry.insert("cos_data".into(), Value::from(item.cos_data.as_str()));
            Value::Object(entry)
        })
        .collect();
    obj.insert("items".into(), Value::Array(items));
    if mode.needs_template() {
        obj.insert("xmp_template".into(), template.map_or(Value::Null, Value::from));
    }
    Value::Object(obj)
}

/// `json.dumps(payload_obj)`: giá trị của khoá `batch_json`.
pub fn batch_json(
    mode: C1Mode,
    checks: &C1Checks,
    offsets: &C1Offsets,
    items: &[BatchItem],
    template: Option<&str>,
) -> String {
    pycompat::json_dumps(&batch_payload(mode, checks, offsets, items, template))
}

// ---------------------------------------------------------------------------------------------------------------
// Phản hồi của server
// ---------------------------------------------------------------------------------------------------------------

/// Tên kiểu Python của một giá trị JSON (cho các thông báo lỗi giống Python).
pub(crate) fn py_type_name(value: &Value) -> &'static str {
    match value {
        Value::Null => "NoneType",
        Value::Bool(_) => "bool",
        Value::Number(n) if n.is_f64() => "float",
        Value::Number(_) => "int",
        Value::String(_) => "str",
        Value::Array(_) => "list",
        Value::Object(_) => "dict",
    }
}

/// `str(value)` của một giá trị JSON nằm trong thông báo (chuỗi thì giữ nguyên, `null` là "None").
pub(crate) fn py_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => "None".to_string(),
        other => other.to_string(),
    }
}

/// Phản hồi của một endpoint chuyển đổi không dùng được.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConvertFailure {
    /// `status == "error"`; kèm `message` của server (thiếu thì giao diện hiện "Lỗi Server").
    Server(Option<String>),
    /// Phản hồi không phải đối tượng JSON; chuỗi là thông báo giống lỗi của Python.
    BadResponse(String),
}

/// `if res.get("status") == "error": raise ...` rồi `_apply_deduction_result(res)`: chỉ đúng chuỗi "error" mới là lỗi
/// (thiếu `status` hay giá trị khác vẫn coi như thành công, như Python). Thành công trả số dư mới và số vừa trừ.
pub fn check_response(res: &Value) -> Result<Deduction, ConvertFailure> {
    let Some(obj) = res.as_object() else {
        return Err(ConvertFailure::BadResponse(format!("'{}' object has no attribute 'get'", py_type_name(res))));
    };
    if obj.get("status").and_then(Value::as_str) == Some("error") {
        return Err(ConvertFailure::Server(obj.get("message").map(py_text)));
    }
    Ok(Deduction::from_response(res))
}

/// Chuỗi không rỗng của một khoá trong phản hồi (`costyle_content`, `xmp_content`); thiếu, rỗng hay không phải chuỗi là
/// `None`. Python ghi ra file rỗng trong các trường hợp đó; bản Rust báo lỗi thay vì tạo file rỗng.
pub fn text_of(res: &Value, key: &str) -> Option<String> {
    res.get(key).and_then(Value::as_str).filter(|text| !text.is_empty()).map(str::to_string)
}

/// Kết quả của một file trong `results[]` của `c1_to_xmp.php`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemResult {
    /// `filename` (thiếu thì "?").
    pub filename: String,
    /// `status == "success"`.
    pub ok: bool,
    pub message: Option<String>,
    /// `xmp_content` nếu là chuỗi.
    pub content: Option<String>,
}

/// `res.get("results", [])`. Có khoá nhưng không phải mảng là lỗi (Python: `TypeError ... is not iterable`).
pub fn parse_results(res: &Value) -> Result<Vec<ItemResult>, String> {
    let items = match res.get("results") {
        None => return Ok(Vec::new()),
        Some(Value::Array(items)) => items,
        Some(other) => return Err(format!("'{}' object is not iterable", py_type_name(other))),
    };
    Ok(items
        .iter()
        .map(|item| ItemResult {
            filename: item.get("filename").map_or_else(|| "?".to_string(), py_text),
            ok: item.get("status").and_then(Value::as_str) == Some("success"),
            message: item.get("message").map(py_text),
            content: item.get("xmp_content").and_then(Value::as_str).map(str::to_string),
        })
        .collect())
}

// ---------------------------------------------------------------------------------------------------------------
// Ghi kết quả ra đĩa
// ---------------------------------------------------------------------------------------------------------------

/// `backup_<năm tháng ngày>_<giờ phút giây>` (giờ máy), tên thư mục sao lưu của chế độ ghi đè tại chỗ.
pub fn backup_folder_name(now: NaiveDateTime) -> String {
    format!("backup_{}", now.format("%Y%m%d_%H%M%S"))
}

/// Đuôi file RAW mà Capture One đánh dấu trong tên `.cos` (so không phân biệt hoa thường): hợp của `tools::RAW_EXTS` và
/// vài hãng nữa (Pentax, Samsung). Chỉ dùng để đặt tên `.xmp`.
pub const SIDECAR_RAW_EXTS: &[&str] = &["arw", "cr2", "cr3", "nef", "raf", "dng", "orf", "rw2", "pef", "srw"];

/// Tên file `.xmp` đi kèm RAW của một file `.cos` (chế độ `C1ToLr`).
///
/// Capture One đặt tên sidecar theo một trong hai kiểu: `TenAnh_ARW.cos` (gạch dưới thay dấu chấm trước đuôi RAW) hoặc
/// `TenAnh.ARW.cos`. Dù kiểu nào, sidecar đúng của `TenAnh.ARW` luôn là `TenAnh.xmp` (thay hẳn đuôi RAW, không nối thêm).
/// Chỉ cắt khi phần sau dấu `_` hoặc `.` cuối cùng thật sự là một đuôi RAW đã biết, nên `Chuyen_Di_2024.cos` giữ nguyên.
/// Đuôi `.cos` và đuôi RAW đều không phân biệt hoa thường.
///
/// Bản cũ (giống Python) chỉ thay chuỗi `.cos` và `.ARW` đúng hoa thường, nên `IMG_0001_ARW.cos` ra `IMG_0001_ARW.xmp`,
/// `IMG.COS` ra `IMG.COS.xmp` và `IMG.arw.cos` ra `IMG.arw.xmp`: Lightroom không nhận các file sidecar đó.
pub fn xmp_output_name(filename: &str) -> String {
    format!("{}.xmp", strip_raw_marker(strip_cos_extension(filename)))
}

/// Bỏ đuôi `.cos` ở cuối tên (không phân biệt hoa thường); không có đuôi đó thì giữ nguyên.
fn strip_cos_extension(name: &str) -> &str {
    match name.len().checked_sub(4).and_then(|at| name.get(at..).map(|tail| (at, tail))) {
        Some((at, tail)) if tail.eq_ignore_ascii_case(".cos") => &name[..at],
        _ => name,
    }
}

/// Bỏ hậu tố đánh dấu đuôi RAW (`_ARW` hoặc `.ARW`) khi phần sau dấu `_` / `.` cuối cùng khớp một đuôi RAW đã biết và
/// phần còn lại không rỗng.
fn strip_raw_marker(stem: &str) -> &str {
    for separator in ['_', '.'] {
        if let Some(at) = stem.rfind(separator) {
            let (head, marker) = (&stem[..at], &stem[at + 1..]);
            if !head.is_empty() && SIDECAR_RAW_EXTS.iter().any(|ext| ext.eq_ignore_ascii_case(marker)) {
                return head;
            }
        }
    }
    stem
}

/// Tên file có an toàn để ghép vào thư mục không? Tên bị ghép vào đường dẫn (ghi đè tại chỗ!), nên từ chối tên có dấu
/// phân cách thư mục, ổ đĩa hay `..`: bản Python nối thẳng tên server trả về và sẽ ghi ra ngoài thư mục. Dùng cho cả tên
/// server báo về lẫn tên file nguồn trước khi ghi.
pub fn is_plain_file_name(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\', ':', '\0'])
}

/// Việc xảy ra với một file khi xử lý và ghi kết quả.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ItemOutcome {
    /// `C1ToLr`: đã ghi `dst` (trong thư mục xuất). `backed_up`: đã có file `.xmp` trùng tên từ trước và bản đó được sao
    /// lưu vào thư mục sao lưu trước khi bị ghi đè.
    Converted { src: String, dst: String, backed_up: bool },
    /// `C1ToC1` / `LrToLr`: đã sao lưu bản gốc rồi ghi đè.
    Updated { name: String },
    /// Server báo file này lỗi (`status` khác "success").
    ServerError { name: String, message: Option<String> },
    /// Server báo thành công nhưng không kèm nội dung; không đụng tới file nào.
    EmptyContent { name: String },
    /// Tên file không an toàn (hoặc server trả về tên không có trong lô đã gửi); không đụng tới file nào.
    BadName { name: String },
    /// Server báo thành công nhưng XMP trả về không có White Balance (Temperature/Tint); không đụng tới file nào.
    NoServerWb { name: String },
    /// Không tính được nội dung mới (file nguồn hoặc XMP mẫu không phải XML, thiếu thuộc tính bắt buộc...); không đụng
    /// tới file nào.
    Unprocessable { name: String, error: PresetError },
    /// Không sao lưu/ghi được file (kèm lỗi của hệ điều hành).
    WriteFailed { name: String, error: String },
}

impl ItemOutcome {
    /// Có tính vào số file thành công (`done_ok`) không.
    pub fn is_ok(&self) -> bool {
        matches!(self, ItemOutcome::Converted { .. } | ItemOutcome::Updated { .. })
    }
}

/// Nơi ghi kết quả của cả lô.
#[derive(Clone, Copy, Debug)]
pub struct Output<'a> {
    pub mode: C1Mode,
    /// Thư mục chứa các file nguồn.
    pub src_folder: &'a Path,
    /// `C1ToLr`: thư mục xuất do người dùng chọn (phải đã tồn tại). Hai chế độ kia không ghi vào đây.
    pub out_dir: &'a Path,
    /// Nơi đặt bản gốc trước khi bị ghi đè. Hai chế độ sửa tại chỗ: thư mục sao lưu (phải đã tồn tại). `C1ToLr`: thư mục
    /// con của `out_dir`, chỉ được tạo khi thật sự có file `.xmp` cũ cần sao lưu.
    pub backup_dir: &'a Path,
}

/// Ghi kết quả của từng file trong một lô.
///
/// Mọi chế độ đều SAO CHÉP bản cũ sang thư mục sao lưu trước (bản cũ vẫn còn nguyên trong lúc đó) rồi mới ghi đè, nên
/// nếu không sao lưu được thì file không bị đụng tới, và nếu ghi lỗi giữa chừng thì bản sao lưu vẫn an toàn.
#[derive(Debug)]
pub struct Writer<'a> {
    output: Output<'a>,
    /// `C1ToLr`: tên `.xmp` đã ghi trong lần chạy này. Hai file `.cos` có thể ra cùng tên (`A.cos` và `A.ARW.cos`): file
    /// đó là kết quả của lần chạy chứ không phải bản của người dùng nên không sao lưu đè lên bản gốc đã sao lưu.
    written: HashSet<String>,
}

impl<'a> Writer<'a> {
    pub fn new(output: Output<'a>) -> Self {
        Writer { output, written: HashSet::new() }
    }

    /// Ghi `content` (nội dung đã tính cho file nguồn `name`).
    ///
    /// - `C1ToLr`: tạo/ghi đè `<tên>.xmp` trong thư mục xuất (file mới dùng `os.linesep` như Python); file `.xmp` có sẵn
    ///   từ trước được sao lưu trước.
    /// - Hai chế độ kia: sao lưu file nguồn rồi ghi đè ĐÚNG NGUYÊN VĂN `content` (không đổi dấu xuống dòng).
    pub fn write(&mut self, name: &str, content: &str) -> ItemOutcome {
        let name = name.to_string();
        if !is_plain_file_name(&name) {
            return ItemOutcome::BadName { name };
        }
        let output = self.output;
        if output.mode.needs_template() {
            let dst = xmp_output_name(&name);
            let target = output.out_dir.join(&dst);
            let backed_up = !self.written.contains(&dst) && target.exists();
            if backed_up {
                let saved = fs::create_dir_all(output.backup_dir)
                    .and_then(|()| pathutil::copy2(&target, &output.backup_dir.join(&dst)));
                if let Err(e) = saved {
                    return ItemOutcome::WriteFailed { name, error: e.to_string() };
                }
            }
            return match pytext::write_text(&target, content) {
                Ok(()) => {
                    self.written.insert(dst.clone());
                    ItemOutcome::Converted { src: name, dst, backed_up }
                }
                Err(e) => ItemOutcome::WriteFailed { name, error: e.to_string() },
            };
        }
        let original = output.src_folder.join(&name);
        let backup = output.backup_dir.join(&name);
        match pathutil::copy2(&original, &backup).and_then(|()| fs::write(&original, content)) {
            Ok(()) => ItemOutcome::Updated { name },
            Err(e) => ItemOutcome::WriteFailed { name, error: e.to_string() },
        }
    }
}

/// `os.makedirs(path, exist_ok=True)`.
pub fn make_dirs(path: &Path) -> io::Result<()> {
    fs::create_dir_all(path)
}

// ---------------------------------------------------------------------------------------------------------------
// LR → C1 (chế độ của tab Preset)
// ---------------------------------------------------------------------------------------------------------------

/// Đuôi các file preset Lightroom mà server nhận diện (`lr_xmp_to_c1.php` tự phân biệt XMP và LRTemplate).
pub const LR_PRESET_EXTS: [&str; 2] = [".xmp", ".lrtemplate"];

/// Tên các file preset Lightroom (`.xmp`, `.lrtemplate`, không phân biệt hoa thường) trong thư mục, đã sắp xếp.
/// Thư mục con hay mục không phải file thường (dù tên có đuôi trùng) bị bỏ qua.
pub fn lr_source_files(folder: &Path) -> io::Result<Vec<String>> {
    let mut names: Vec<String> = pathutil::listdir(folder)?
        .into_iter()
        .filter(|name| {
            let lower = name.to_lowercase();
            LR_PRESET_EXTS.iter().any(|ext| lower.ends_with(ext))
        })
        .filter(|name| folder.join(name).is_file())
        .collect();
    names.sort();
    Ok(names)
}

/// Tên file `.costyle` của một file Lightroom: `<tên bỏ đuôi cuối>_Converted.costyle` (đúng tên gợi ý trong hộp "Lưu" của
/// bản trước, mà bản Python gợi ý là `f"{base_name}_Converted.costyle"`).
pub fn costyle_file_name(source_name: &str) -> String {
    format!("{}_Converted.costyle", pathutil::splitext(source_name).0)
}

/// Tên file `.costyle` cho cả lô, cùng thứ tự với `names`; không có hai tên nào trùng nhau.
///
/// Hai file nguồn cùng tên gốc nhưng khác đuôi (`Look.xmp` và `Look.lrtemplate`, hay chỉ khác hoa thường như `Look.xmp` và
/// `look.XMP`) cùng ra `Look_Converted.costyle`. File đến trước giữ tên đó; file đến sau chèn đuôi nguồn vào tên
/// (`Look_xmp_Converted.costyle`), thêm số thứ tự nếu vẫn trùng. So tên không phân biệt hoa thường vì Windows coi
/// `Look` và `look` là một file.
pub fn costyle_output_names(names: &[String]) -> Vec<String> {
    let mut taken: HashSet<String> = HashSet::new();
    names
        .iter()
        .map(|name| {
            let plain = costyle_file_name(name);
            let chosen = if taken.contains(&plain.to_lowercase()) {
                let (stem, ext) = pathutil::splitext(name);
                let ext = ext.trim_start_matches('.');
                let mut candidate = format!("{stem}_{ext}_Converted.costyle");
                let mut n = 2;
                while taken.contains(&candidate.to_lowercase()) {
                    candidate = format!("{stem}_{ext}_{n}_Converted.costyle");
                    n += 1;
                }
                candidate
            } else {
                plain
            };
            taken.insert(chosen.to_lowercase());
            chosen
        })
        .collect()
}

/// Ghi file `.costyle` `name` vào `folder`. Đã có file trùng tên (của lần chạy trước hay của người dùng) thì SAO CHÉP nó
/// sang `backup_dir` (tạo khi cần) trước khi ghi đè: không sao lưu được thì file cũ không bị đụng tới. Trả `true` khi đã
/// sao lưu một file cũ.
///
/// Nội dung ghi bằng `pytext::write_text` (`\n` thành dấu xuống dòng của hệ điều hành), như `open(save_path, "w")` của bản
/// Python.
pub fn write_costyle(folder: &Path, backup_dir: &Path, name: &str, content: &str) -> io::Result<bool> {
    if !is_plain_file_name(name) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("Tên file không hợp lệ: {name}")));
    }
    let target = folder.join(name);
    let backed_up = target.exists();
    if backed_up {
        fs::create_dir_all(backup_dir)?;
        pathutil::copy2(&target, &backup_dir.join(name))?;
    }
    pytext::write_text(&target, content)?;
    Ok(backed_up)
}

/// `defaultextension` của hộp "Lưu" (NLE Convert): người dùng gõ tên không có đuôi thì thêm đuôi mặc định.
pub fn with_default_extension(path: PathBuf, ext: &str) -> PathBuf {
    if path.extension().is_some() {
        return path;
    }
    let mut text = path.into_os_string();
    text.push(".");
    text.push(ext);
    PathBuf::from(text)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn item(name: &str, data: &str) -> BatchItem {
        BatchItem { filename: name.to_string(), cos_data: data.to_string() }
    }

    // ----- gói lô -----------------------------------------------------------------------------------------------

    #[test]
    fn batch_json_matches_python_json_dumps_for_c1_to_lr() {
        // `rotation` không có trong gói gửi server dù đang bật.
        let checks = C1Checks { brightness: false, saturation: false, rotation: true, ..C1Checks::default() };
        let offsets = C1Offsets { exposure: 0.3, brightness: -4, temp: 50, tint: -2, shadows: 5, saturation: 0 };
        let items = vec![item("a.cos", "<x a=\"1\">\nTiếng Việt</x>"), item("b.cos", "é\t\\")];
        let got = batch_json(C1Mode::C1ToLr, &checks, &offsets, &items, Some("<xmpmeta>\n\"q\"</xmpmeta>"));
        // Chuỗi mẫu là kết quả của `json.dumps(payload_obj)` trong Python với cùng dữ liệu.
        let expected = r##"{"mode": "c1_to_lr", "opt_exposure": true, "opt_brightness": false, "opt_wb": true, "opt_shadows": true, "opt_saturation": false, "exp_offset": 0.3, "bri_offset": -4, "temp_offset": 50, "tint_offset": -2, "sha_offset": 5, "sat_offset": 0, "items": [{"filename": "a.cos", "cos_data": "<x a=\"1\">\nTi\u1ebfng Vi\u1ec7t</x>"}, {"filename": "b.cos", "cos_data": "\u00e9\t\\"}], "xmp_template": "<xmpmeta>\n\"q\"</xmpmeta>"}"##;
        assert_eq!(got, expected);
    }

    #[test]
    fn in_place_modes_send_no_template_key() {
        let checks = C1Checks { wb: false, ..C1Checks::default() };
        let offsets = C1Offsets { exposure: -1.25, brightness: 0, temp: 0, tint: 0, shadows: 0, saturation: 0 };
        for mode in [C1Mode::C1ToC1, C1Mode::LrToLr] {
            let got = batch_json(mode, &checks, &offsets, &[], Some("bị bỏ qua"));
            let expected = format!(
                r##"{{"mode": "{}", "opt_exposure": true, "opt_brightness": true, "opt_wb": false, "opt_shadows": true, "opt_saturation": true, "exp_offset": -1.25, "bri_offset": 0, "temp_offset": 0, "tint_offset": 0, "sha_offset": 0, "sat_offset": 0, "items": []}}"##,
                mode.code()
            );
            assert_eq!(got, expected);
        }
    }

    #[test]
    fn exposure_offset_is_always_written_as_a_float() {
        let checks = C1Checks::default();
        for (value, text) in [(0.0, "0.0"), (-0.1, "-0.1"), (5.0, "5.0"), (100.0, "100.0"), (1.5, "1.5")] {
            let offsets = C1Offsets { exposure: value, brightness: 0, temp: 0, tint: 0, shadows: 0, saturation: 0 };
            let got = batch_json(C1Mode::C1ToC1, &checks, &offsets, &[], None);
            assert!(got.contains(&format!("\"exp_offset\": {text},")), "{value} -> {got}");
        }
    }

    #[test]
    fn a_missing_template_is_sent_as_null_in_c1_to_lr() {
        let offsets = C1OffsetText::default().parse().unwrap();
        let got = batch_json(C1Mode::C1ToLr, &C1Checks::default(), &offsets, &[], None);
        assert!(got.ends_with(r#""items": [], "xmp_template": null}"#), "{got}");
    }

    // ----- tuỳ chọn và ô số ---------------------------------------------------------------------------------------

    #[test]
    fn mode_changes_untick_locked_options_but_never_tick_them_back() {
        let mut checks = C1Checks::default();
        checks.on_mode_selected(C1Mode::C1ToC1);
        assert!(!checks.wb && checks.brightness);
        checks.on_mode_selected(C1Mode::C1ToLr);
        assert!(!checks.wb, "mở khoá nhưng không tick lại");
        checks.on_mode_selected(C1Mode::LrToLr);
        assert!(!checks.brightness && !checks.wb && checks.exposure && checks.shadows && checks.saturation);
        assert!(C1Mode::C1ToC1.wb_locked() && !C1Mode::C1ToLr.wb_locked() && !C1Mode::LrToLr.wb_locked());
        assert!(C1Mode::LrToLr.brightness_locked() && !C1Mode::C1ToC1.brightness_locked());
    }

    #[test]
    fn rotation_is_off_by_default_and_only_available_in_c1_to_lr() {
        let mut checks = C1Checks::default();
        assert!(!checks.rotation, "mặc định tắt để kết quả mặc định không đổi so với trước");
        assert!(
            !C1Mode::C1ToLr.rotation_locked() && C1Mode::C1ToC1.rotation_locked() && C1Mode::LrToLr.rotation_locked()
        );
        checks.rotation = true;
        checks.on_mode_selected(C1Mode::C1ToLr);
        assert!(checks.rotation, "C1 → LR giữ nguyên ô Rotation");
        checks.on_mode_selected(C1Mode::C1ToC1);
        assert!(!checks.rotation, "chế độ sửa tại chỗ khoá và bỏ tick");
        checks.on_mode_selected(C1Mode::C1ToLr);
        assert!(!checks.rotation, "mở khoá nhưng không tự tick lại");
        checks.rotation = true;
        checks.on_mode_selected(C1Mode::LrToLr);
        assert!(!checks.rotation);
    }

    #[test]
    fn mode_properties_follow_the_python_tab() {
        assert_eq!(C1Mode::ALL.map(C1Mode::code), ["c1_to_lr", "c1_to_c1", "lr_to_lr"]);
        assert_eq!(C1Mode::ALL.map(C1Mode::source_ext), [".cos", ".cos", ".xmp"]);
        assert_eq!(C1Mode::ALL.map(C1Mode::needs_template), [true, false, false]);
        assert_eq!(C1Mode::ALL.map(C1Mode::in_place), [false, true, true]);
        assert_eq!(C1Mode::default(), C1Mode::C1ToLr);
    }

    #[test]
    fn steppers_match_the_python_clamp_and_round() {
        // Kỳ vọng sinh bằng bản sao của `_clamp` / `_inc` / `_dec` trong Python.
        let mut text = "0.0".to_string();
        let mut seen = Vec::new();
        for _ in 0..4 {
            text = STEP_EXPOSURE.press(&text, 1);
            seen.push(text.clone());
        }
        assert_eq!(seen, ["0.1", "0.2", "0.3", "0.4"], "không dư 0.30000000000000004");
        assert_eq!(STEP_EXPOSURE.press("4.95", 1), "5.0");
        assert_eq!(STEP_EXPOSURE.press("5.0", 1), "5.0");
        assert_eq!(STEP_EXPOSURE.press("-4.95", -1), "-5.0");
        assert_eq!(STEP_EXPOSURE.press("1.005", 1), "1.1");
        assert_eq!(STEP_EXPOSURE.press("0.0", -1), "-0.1");
        assert_eq!(STEP_BRIGHTNESS.press("49", 1), "50");
        assert_eq!(STEP_BRIGHTNESS.press("50", 1), "50");
        assert_eq!(STEP_TEMP.press("-20000", -1), "-20000");
        assert_eq!(STEP_TEMP.press("19990", 1), "20000");
        assert_eq!(STEP_TEMP.press("100", 1), "150");
        assert_eq!(STEP_TINT.press("150", 1), "150");
        assert_eq!(STEP_SHADOWS.press("-100", -1), "-100");
        assert_eq!(STEP_SATURATION.press("-100", 1), "-99");
        // Nhập chữ lạ thì bắt đầu từ 0; số lẻ trong ô nguyên bị cắt phần lẻ trước khi cộng.
        assert_eq!(STEP_BRIGHTNESS.press("abc", 1), "1");
        assert_eq!(STEP_BRIGHTNESS.press("", -1), "-1");
        assert_eq!(STEP_BRIGHTNESS.press("0.5", 1), "1");
        assert_eq!(STEP_EXPOSURE.press("abc", 1), "0.1");
        // `round` của Python làm tròn về số chẵn khi đúng giữa hai số nguyên.
        let half = Stepper { step: 0.5, min: -50.0, max: 50.0, float: false };
        assert_eq!(half.press("2", 1), "2");
        assert_eq!(half.press("3", 1), "4");
    }

    #[test]
    fn offset_text_parses_like_tk_variables() {
        let mut text = C1OffsetText::default();
        assert_eq!(
            text.parse().unwrap(),
            C1Offsets { exposure: 0.0, brightness: 0, temp: 0, tint: 0, shadows: 0, saturation: 0 }
        );
        text.exposure = " -1.5 ".into();
        text.brightness = "5.9".into();
        text.temp = "+3".into();
        text.tint = "-5.9".into();
        text.shadows = "1e1".into();
        text.saturation = "7".into();
        assert_eq!(
            text.parse().unwrap(),
            C1Offsets { exposure: -1.5, brightness: 5, temp: 3, tint: -5, shadows: 10, saturation: 7 }
        );
    }

    #[test]
    fn the_first_unreadable_offset_is_reported() {
        let mut text = C1OffsetText { tint: "x".into(), saturation: String::new(), ..C1OffsetText::default() };
        let bad = text.parse().unwrap_err();
        assert_eq!(bad, BadOffset { field: OffsetField::Tint, text: "x".into() });
        text.tint = "0".into();
        assert_eq!(text.parse().unwrap_err(), BadOffset { field: OffsetField::Saturation, text: String::new() });
        text.saturation = "0".into();
        text.exposure = "abc".into();
        assert_eq!(text.parse().unwrap_err().field, OffsetField::Exposure);
        for hostile in ["inf", "nan", "-inf", "1e999", "0x10", "1_0"] {
            text.exposure = "0.0".into();
            text.brightness = hostile.into();
            assert_eq!(text.parse().unwrap_err().field, OffsetField::Brightness, "{hostile}");
        }
        text.brightness = "0".into();
        text.exposure = "inf".into();
        assert_eq!(text.parse().unwrap_err().field, OffsetField::Exposure, "số thực vô hạn không gửi được lên server");
    }

    // ----- đọc file nguồn -----------------------------------------------------------------------------------------

    #[test]
    fn source_files_are_filtered_by_extension_and_sorted_like_python() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["b.cos", "A.COS", "a.cos", "c.xmp", "d.txt", "e.cos.bak", "F.Xmp"] {
            fs::write(dir.path().join(name), b"x").unwrap();
        }
        fs::create_dir(dir.path().join("dir.cos")).unwrap();
        assert_eq!(source_files(dir.path(), C1Mode::C1ToLr).unwrap(), ["A.COS", "a.cos", "b.cos", "dir.cos"]);
        assert_eq!(source_files(dir.path(), C1Mode::C1ToC1).unwrap(), ["A.COS", "a.cos", "b.cos", "dir.cos"]);
        assert_eq!(source_files(dir.path(), C1Mode::LrToLr).unwrap(), ["F.Xmp", "c.xmp"]);
        assert!(source_files(&dir.path().join("missing"), C1Mode::C1ToLr).is_err());
    }

    #[test]
    fn read_items_drops_bad_bytes_translates_newlines_and_reports_unreadable_files() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("ok.cos"), b"<a>\r\n\xff x\r</a>").unwrap();
        fs::write(dir.path().join("vi.cos"), "Tiếng Việt".as_bytes()).unwrap();
        fs::create_dir(dir.path().join("dir.cos")).unwrap();
        let names: Vec<String> = ["dir.cos", "missing.cos", "ok.cos", "vi.cos"].map(String::from).to_vec();
        let mut errors = Vec::new();
        let items = read_items(dir.path(), &names, |name, _| errors.push(name.to_string()));
        assert_eq!(errors, ["dir.cos", "missing.cos"]);
        assert_eq!(items, [item("ok.cos", "<a>\n x\n</a>"), item("vi.cos", "Tiếng Việt")]);
    }

    // ----- phản hồi của server ----------------------------------------------------------------------------------

    #[test]
    fn results_are_read_with_python_defaults() {
        let res = json!({"status": "success", "results": [
            {"filename": "a.cos", "status": "success", "xmp_content": "X"},
            {"filename": "b.cos", "status": "error", "message": "hỏng"},
            {"status": "weird"},
            {"filename": 7, "status": "success", "xmp_content": null}
        ]});
        let got = parse_results(&res).unwrap();
        assert_eq!(got.len(), 4);
        assert_eq!(got[0], ItemResult { filename: "a.cos".into(), ok: true, message: None, content: Some("X".into()) });
        assert_eq!(
            got[1],
            ItemResult { filename: "b.cos".into(), ok: false, message: Some("hỏng".into()), content: None }
        );
        assert_eq!(got[2], ItemResult { filename: "?".into(), ok: false, message: None, content: None });
        assert_eq!(got[3].filename, "7");
        assert!(got[3].ok && got[3].content.is_none());
    }

    #[test]
    fn missing_results_mean_an_empty_batch_but_a_non_list_is_an_error() {
        assert_eq!(parse_results(&json!({"status": "success"})).unwrap(), []);
        assert_eq!(parse_results(&json!({"results": null})).unwrap_err(), "'NoneType' object is not iterable");
        assert_eq!(parse_results(&json!({"results": {}})).unwrap_err(), "'dict' object is not iterable");
        assert_eq!(parse_results(&json!({"results": "x"})).unwrap_err(), "'str' object is not iterable");
    }

    #[test]
    fn only_status_error_is_a_failure_and_success_applies_the_deduction() {
        let ok = json!({"status": "success", "new_gold": 5, "new_coin": "3", "gold_deducted": 1, "coin_deducted": 0});
        assert_eq!(
            check_response(&ok).unwrap(),
            Deduction { new_gold: Some(5), new_coin: Some(3), gold_deducted: 1, coin_deducted: 0 }
        );
        // Thiếu `status` hay giá trị khác "error" vẫn coi là thành công (như Python).
        assert_eq!(check_response(&json!({})).unwrap(), Deduction::default());
        assert!(check_response(&json!({"status": "weird", "gold_deducted": 2})).is_ok());
        assert_eq!(
            check_response(&json!({"status": "error", "message": "Không đủ tiền"})),
            Err(ConvertFailure::Server(Some("Không đủ tiền".into())))
        );
        assert_eq!(check_response(&json!({"status": "error"})), Err(ConvertFailure::Server(None)));
        assert_eq!(
            check_response(&json!({"status": "error", "message": null})),
            Err(ConvertFailure::Server(Some("None".into())))
        );
        assert_eq!(
            check_response(&json!([1])),
            Err(ConvertFailure::BadResponse("'list' object has no attribute 'get'".into()))
        );
        assert_eq!(
            check_response(&Value::Null),
            Err(ConvertFailure::BadResponse("'NoneType' object has no attribute 'get'".into()))
        );
    }

    #[test]
    fn text_of_rejects_missing_empty_and_non_string_content() {
        let res = json!({"a": "nội dung", "b": "", "c": null, "d": 5});
        assert_eq!(text_of(&res, "a").as_deref(), Some("nội dung"));
        for key in ["b", "c", "d", "missing"] {
            assert_eq!(text_of(&res, key), None, "{key}");
        }
    }

    // ----- đọc nguyên văn -----------------------------------------------------------------------------------------

    #[test]
    fn exact_reads_keep_every_byte_and_refuse_invalid_utf8() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("crlf.cos"), b"<a>\r\nx\r</a>\n").unwrap();
        fs::write(dir.path().join("bom.xmp"), "\u{feff}<a/>".as_bytes()).unwrap();
        fs::write(dir.path().join("bad.cos"), b"<a>\xff</a>").unwrap();
        let names: Vec<String> = ["bad.cos", "bom.xmp", "crlf.cos", "missing.cos"].map(String::from).to_vec();
        let mut errors = Vec::new();
        let items = read_items_exact(dir.path(), &names, |name, _| errors.push(name.to_string()));
        assert_eq!(errors, ["bad.cos", "missing.cos"], "file sai mã hoá bị báo lỗi thay vì bị bỏ byte lạ rồi ghi đè");
        assert_eq!(items, [item("bom.xmp", "\u{feff}<a/>"), item("crlf.cos", "<a>\r\nx\r</a>\n")]);
    }

    #[test]
    fn the_reader_depends_on_the_mode() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a.cos"), b"<a>\r\n\xff</a>").unwrap();
        let names = vec!["a.cos".to_string()];
        let lossy = read_sources(C1Mode::C1ToLr, dir.path(), &names, |_, _| panic!("đọc được"));
        assert_eq!(lossy, [item("a.cos", "<a>\n</a>")], "tạo file mới: như Python (bỏ byte lạ, \\n)");
        for mode in [C1Mode::C1ToC1, C1Mode::LrToLr] {
            let mut errors = 0;
            let exact = read_sources(mode, dir.path(), &names, |_, _| errors += 1);
            assert!(exact.is_empty() && errors == 1, "{mode:?}: sửa tại chỗ không đọc file sai mã hoá");
        }
    }

    // ----- ghi kết quả ra đĩa -------------------------------------------------------------------------------------

    #[test]
    fn output_names_drop_the_cos_and_raw_markers() {
        for (cos, xmp) in [
            ("IMG_001.cos", "IMG_001.xmp"),
            ("IMG_001.ARW.cos", "IMG_001.xmp"),
            ("IMG_001_ARW.cos", "IMG_001.xmp"),
            ("IMG_001.arw.cos", "IMG_001.xmp"),
            ("IMG_001_cr3.cos", "IMG_001.xmp"),
            ("A.DNG.COS", "A.xmp"),
            ("C.COS", "C.xmp"),
            ("a.pef.cos", "a.xmp"),
            ("a_SRW.cos", "a.xmp"),
            ("Chuyen_Di_2024.cos", "Chuyen_Di_2024.xmp"),
            ("my.photo.v2.cos", "my.photo.v2.xmp"),
            ("ảnh_01_ARW.cos", "ảnh_01.xmp"),
            ("IMG.xyz.cos", "IMG.xyz.xmp"),
            ("ARW.cos", "ARW.xmp"),
            ("_ARW.cos", "_ARW.xmp"),
            (".cos", ".xmp"),
        ] {
            assert_eq!(xmp_output_name(cos), xmp, "{cos}");
        }
        // Chỉ cắt MỘT đuôi `.cos` và MỘT dấu RAW.
        assert_eq!(xmp_output_name("A.cos.cos"), "A.cos.xmp");
        assert_eq!(xmp_output_name("x.ARW.ARW.cos"), "x.ARW.xmp");
    }

    #[test]
    fn the_old_python_naming_got_these_wrong() {
        // Ghi lại các tên mà `replace('.cos','').replace('.ARW','')` đặt sai và Lightroom không nhận.
        let old = |name: &str| format!("{}.xmp", name.replace(".cos", "").replace(".ARW", ""));
        for (cos, wrong) in
            [("IMG_0001_ARW.cos", "IMG_0001_ARW.xmp"), ("IMG.COS", "IMG.COS.xmp"), ("IMG.arw.cos", "IMG.arw.xmp")]
        {
            assert_eq!(old(cos), wrong);
            assert_ne!(xmp_output_name(cos), wrong, "{cos}");
        }
    }

    #[test]
    fn only_plain_file_names_are_accepted() {
        for name in ["a.cos", "IMG 1.cos", "ảnh.cos", "a..cos", "...cos"] {
            assert!(is_plain_file_name(name), "{name}");
        }
        for name in ["", ".", "..", "a/b.cos", "..\\x.cos", "/etc/x", "C:x.cos", "C:\\x.cos", "a\0b"] {
            assert!(!is_plain_file_name(name), "{name:?}");
        }
    }

    /// Thư mục nguồn, thư mục xuất và thư mục sao lưu (con của thư mục xuất, chưa được tạo) của một lần chạy C1 → LR.
    fn c1_to_lr_dirs(root: &Path) -> (PathBuf, PathBuf, PathBuf) {
        let (src, out) = (root.join("src"), root.join("out"));
        fs::create_dir_all(&src).unwrap();
        make_dirs(&out).unwrap();
        make_dirs(&out).unwrap(); // đã có thì không lỗi (`exist_ok=True`)
        let backup = out.join("backup_20261128_120000");
        (src, out, backup)
    }

    fn c1_to_lr_writer<'a>(src: &'a Path, out: &'a Path, backup: &'a Path) -> Writer<'a> {
        Writer::new(Output { mode: C1Mode::C1ToLr, src_folder: src, out_dir: out, backup_dir: backup })
    }

    #[test]
    fn c1_to_lr_writes_new_xmp_files_into_the_output_folder() {
        let dir = tempfile::tempdir().unwrap();
        let (src, out, backup) = c1_to_lr_dirs(dir.path());
        let mut writer = c1_to_lr_writer(&src, &out, &backup);

        let outcome = writer.write("IMG_001.ARW.cos", "<xmp>\nTiếng Việt</xmp>");
        let expected =
            ItemOutcome::Converted { src: "IMG_001.ARW.cos".into(), dst: "IMG_001.xmp".into(), backed_up: false };
        assert_eq!(outcome, expected);
        assert!(outcome.is_ok());
        let written = fs::read(out.join("IMG_001.xmp")).unwrap();
        assert_eq!(written, format!("<xmp>{nl}Tiếng Việt</xmp>", nl = pytext::OS_NEWLINE).as_bytes());
        assert!(fs::read_dir(&src).unwrap().next().is_none(), "không đụng tới thư mục nguồn");
        assert!(!backup.exists(), "không có file cũ nào bị ghi đè thì không tạo thư mục sao lưu");
    }

    #[test]
    fn c1_to_lr_backs_up_an_existing_xmp_before_overwriting_it() {
        let dir = tempfile::tempdir().unwrap();
        let (src, out, backup) = c1_to_lr_dirs(dir.path());
        fs::write(out.join("IMG_001.xmp"), b"ban cu cua nguoi dung").unwrap();
        fs::write(out.join("khac.xmp"), b"khong lien quan").unwrap();
        let mut writer = c1_to_lr_writer(&src, &out, &backup);

        let outcome = writer.write("IMG_001_ARW.cos", "moi");
        assert_eq!(
            outcome,
            ItemOutcome::Converted { src: "IMG_001_ARW.cos".into(), dst: "IMG_001.xmp".into(), backed_up: true }
        );
        assert_eq!(fs::read(backup.join("IMG_001.xmp")).unwrap(), b"ban cu cua nguoi dung");
        assert_eq!(fs::read(out.join("IMG_001.xmp")).unwrap(), b"moi");
        assert_eq!(fs::read(out.join("khac.xmp")).unwrap(), b"khong lien quan");
        assert!(!backup.join("khac.xmp").exists());
    }

    #[test]
    fn two_sources_with_the_same_xmp_name_keep_the_users_original_in_the_backup() {
        let dir = tempfile::tempdir().unwrap();
        let (src, out, backup) = c1_to_lr_dirs(dir.path());
        fs::write(out.join("A.xmp"), b"goc").unwrap();
        let mut writer = c1_to_lr_writer(&src, &out, &backup);

        assert!(matches!(writer.write("A.cos", "lan 1"), ItemOutcome::Converted { backed_up: true, .. }));
        // `A.ARW.cos` cũng ra `A.xmp`: file đang có là kết quả lần 1, không sao lưu đè lên bản gốc.
        assert!(matches!(writer.write("A.ARW.cos", "lan 2"), ItemOutcome::Converted { backed_up: false, .. }));
        assert_eq!(fs::read(backup.join("A.xmp")).unwrap(), b"goc");
        assert_eq!(fs::read(out.join("A.xmp")).unwrap(), b"lan 2");
    }

    #[test]
    fn c1_to_lr_never_overwrites_an_existing_xmp_it_could_not_back_up() {
        let dir = tempfile::tempdir().unwrap();
        let (src, out, _) = c1_to_lr_dirs(dir.path());
        fs::write(out.join("A.xmp"), b"goc").unwrap();
        // Thư mục sao lưu nằm dưới một FILE nên không tạo được.
        fs::write(out.join("la_file"), b"x").unwrap();
        let blocked = out.join("la_file").join("backup");
        let mut writer = c1_to_lr_writer(&src, &out, &blocked);
        let outcome = writer.write("A.cos", "moi");
        assert!(matches!(outcome, ItemOutcome::WriteFailed { ref name, .. } if name == "A.cos"), "{outcome:?}");
        assert_eq!(fs::read(out.join("A.xmp")).unwrap(), b"goc", "bản của người dùng còn nguyên");
        assert!(!outcome.is_ok());
    }

    #[test]
    fn in_place_modes_back_up_the_original_then_overwrite_it_exactly() {
        use std::time::{Duration, SystemTime};

        let dir = tempfile::tempdir().unwrap();
        let backup = dir.path().join("backup_20261128_120000");
        make_dirs(&backup).unwrap();
        let original = dir.path().join("a.cos");
        fs::write(&original, b"goc").unwrap();
        let old = SystemTime::UNIX_EPOCH + Duration::from_secs(1_600_000_000);
        fs::File::options()
            .write(true)
            .open(&original)
            .unwrap()
            .set_times(fs::FileTimes::new().set_modified(old))
            .unwrap();

        let output = Output { mode: C1Mode::C1ToC1, src_folder: dir.path(), out_dir: &backup, backup_dir: &backup };
        let mut writer = Writer::new(output);
        let outcome = writer.write("a.cos", "moi\r\ndong 2\n");
        assert_eq!(outcome, ItemOutcome::Updated { name: "a.cos".into() });
        assert_eq!(fs::read(backup.join("a.cos")).unwrap(), b"goc", "bản sao lưu là nội dung cũ");
        assert_eq!(fs::metadata(backup.join("a.cos")).unwrap().modified().unwrap(), old, "giữ thời gian sửa đổi");
        assert_eq!(fs::read(&original).unwrap(), b"moi\r\ndong 2\n", "ghi đúng nguyên văn, không đổi dấu xuống dòng");
    }

    #[test]
    fn a_failed_backup_leaves_the_original_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let original = dir.path().join("a.xmp");
        fs::write(&original, b"goc").unwrap();
        // Thư mục sao lưu chưa được tạo nên không sao chép được: tuyệt đối không được ghi đè bản gốc.
        let missing = dir.path().join("khong_co");
        let output = Output { mode: C1Mode::LrToLr, src_folder: dir.path(), out_dir: &missing, backup_dir: &missing };
        let outcome = Writer::new(output).write("a.xmp", "moi");
        assert!(matches!(outcome, ItemOutcome::WriteFailed { ref name, .. } if name == "a.xmp"), "{outcome:?}");
        assert!(!outcome.is_ok());
        assert_eq!(fs::read(&original).unwrap(), b"goc");

        // File gốc không còn trong thư mục: lỗi, không tạo file mới.
        let output =
            Output { mode: C1Mode::LrToLr, src_folder: dir.path(), out_dir: dir.path(), backup_dir: dir.path() };
        let outcome = Writer::new(output).write("vanished.xmp", "moi");
        assert!(matches!(outcome, ItemOutcome::WriteFailed { .. }), "{outcome:?}");
        assert!(!dir.path().join("vanished.xmp").exists());
    }

    #[test]
    fn c1_to_lr_reports_a_write_failure_per_file() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("khong_co");
        let backup = missing.join("backup");
        match c1_to_lr_writer(dir.path(), &missing, &backup).write("a.cos", "x") {
            ItemOutcome::WriteFailed { name, error } => {
                assert_eq!(name, "a.cos");
                assert!(!error.is_empty());
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn unsafe_names_never_touch_the_disk() {
        let dir = tempfile::tempdir().unwrap();
        let victim = dir.path().join("a.cos");
        fs::write(&victim, b"goc").unwrap();
        let backup = dir.path().join("backup");
        make_dirs(&backup).unwrap();
        for mode in C1Mode::ALL {
            let output = Output { mode, src_folder: dir.path(), out_dir: &backup, backup_dir: &backup };
            let mut writer = Writer::new(output);
            for name in ["../a.cos", "sub\\a.cos", "C:\\Windows\\x.cos", ""] {
                assert_eq!(writer.write(name, "moi"), ItemOutcome::BadName { name: name.into() }, "{mode:?} {name:?}");
            }
        }
        assert_eq!(fs::read(&victim).unwrap(), b"goc");
        assert!(fs::read_dir(&backup).unwrap().next().is_none(), "không có gì được sao lưu");
        assert!(!dir.path().join("a.xmp").exists());
    }

    #[test]
    fn backup_folder_name_uses_local_date_and_time() {
        let at = chrono::NaiveDate::from_ymd_opt(2026, 11, 28).unwrap().and_hms_opt(7, 5, 9).unwrap();
        assert_eq!(backup_folder_name(at), "backup_20261128_070509");
    }

    // ----- LR → C1 ----------------------------------------------------------------------------------------------

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|name| name.to_string()).collect()
    }

    #[test]
    fn lightroom_sources_are_the_xmp_and_lrtemplate_files_sorted_by_name() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["b.xmp", "A.XMP", "c.lrtemplate", "D.LrTemplate", "e.cos", "f.costyle", "g.xmp.bak", "h.txt"] {
            fs::write(dir.path().join(name), b"x").unwrap();
        }
        // Thư mục có đuôi trùng không phải preset: bỏ qua (khác với `source_files` chỉ báo lỗi ở bước đọc).
        fs::create_dir(dir.path().join("dir.xmp")).unwrap();
        assert_eq!(lr_source_files(dir.path()).unwrap(), ["A.XMP", "D.LrTemplate", "b.xmp", "c.lrtemplate"]);
        assert!(lr_source_files(&dir.path().join("missing")).is_err());
        let empty = tempfile::tempdir().unwrap();
        assert!(lr_source_files(empty.path()).unwrap().is_empty());
    }

    #[test]
    fn costyle_names_drop_only_the_last_extension_like_the_old_save_dialog() {
        assert_eq!(costyle_file_name("My Preset.xmp"), "My Preset_Converted.costyle");
        assert_eq!(costyle_file_name("a.b.lrtemplate"), "a.b_Converted.costyle");
        assert_eq!(costyle_file_name("noext"), "noext_Converted.costyle");
        assert_eq!(costyle_file_name(".hidden"), ".hidden_Converted.costyle");
    }

    #[test]
    fn output_names_are_unique_even_when_sources_share_a_name() {
        // Không trùng thì mỗi file một tên theo quy tắc chung.
        assert_eq!(
            costyle_output_names(&names(&["A.xmp", "B.lrtemplate"])),
            ["A_Converted.costyle", "B_Converted.costyle"]
        );
        // `Look.lrtemplate` đứng trước `Look.xmp` khi sắp xếp, nên giữ tên gốc; file sau chèn đuôi nguồn vào tên.
        assert_eq!(
            costyle_output_names(&names(&["Look.lrtemplate", "Look.xmp"])),
            ["Look_Converted.costyle", "Look_xmp_Converted.costyle"]
        );
        // Windows không phân biệt hoa thường: `look.XMP` trùng `Look.xmp`.
        assert_eq!(
            costyle_output_names(&names(&["Look.xmp", "look.XMP"])),
            ["Look_Converted.costyle", "look_XMP_Converted.costyle"]
        );
        // Ba file cùng tên gốc và cùng đuôi (khác hoa thường): file thứ ba đánh số để không đè lên file thứ hai.
        let got = costyle_output_names(&names(&["a.xmp", "A.xmp", "a.XMP"]));
        assert_eq!(got, ["a_Converted.costyle", "A_xmp_Converted.costyle", "a_XMP_2_Converted.costyle"]);
        let all: HashSet<String> = got.iter().map(|name| name.to_lowercase()).collect();
        assert_eq!(all.len(), got.len(), "{got:?}");
        assert!(costyle_output_names(&[]).is_empty());
    }

    #[test]
    fn a_costyle_is_written_next_to_the_sources_with_the_os_newline() {
        let dir = tempfile::tempdir().unwrap();
        let backup = dir.path().join("backup_x");
        let backed_up = write_costyle(dir.path(), &backup, "Look_Converted.costyle", "<a>\nTiếng Việt</a>\n").unwrap();
        assert!(!backed_up);
        let expected = format!("<a>{nl}Tiếng Việt</a>{nl}", nl = pytext::OS_NEWLINE);
        assert_eq!(fs::read(dir.path().join("Look_Converted.costyle")).unwrap(), expected.as_bytes());
        assert!(!backup.exists(), "không có file cũ thì không tạo thư mục sao lưu");
    }

    #[test]
    fn an_existing_costyle_is_backed_up_before_it_is_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let backup = dir.path().join("backup_x");
        fs::write(dir.path().join("Look_Converted.costyle"), b"ban cu").unwrap();
        fs::write(dir.path().join("Khac_Converted.costyle"), b"khong lien quan").unwrap();

        assert!(write_costyle(dir.path(), &backup, "Look_Converted.costyle", "moi").unwrap());
        assert_eq!(fs::read(backup.join("Look_Converted.costyle")).unwrap(), b"ban cu");
        assert_eq!(fs::read(dir.path().join("Look_Converted.costyle")).unwrap(), b"moi");
        assert_eq!(fs::read(dir.path().join("Khac_Converted.costyle")).unwrap(), b"khong lien quan");
        assert!(!backup.join("Khac_Converted.costyle").exists());
    }

    #[test]
    fn a_costyle_that_cannot_be_backed_up_is_never_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("Look_Converted.costyle"), b"ban cu").unwrap();
        // Thư mục sao lưu nằm dưới một FILE nên không tạo được.
        fs::write(dir.path().join("la_file"), b"x").unwrap();
        let blocked = dir.path().join("la_file").join("backup");
        assert!(write_costyle(dir.path(), &blocked, "Look_Converted.costyle", "moi").is_err());
        assert_eq!(fs::read(dir.path().join("Look_Converted.costyle")).unwrap(), b"ban cu");
    }

    #[test]
    fn writing_a_costyle_fails_cleanly_when_the_target_cannot_be_written() {
        let dir = tempfile::tempdir().unwrap();
        let backup = dir.path().join("backup_x");
        // Một THƯ MỤC chiếm chỗ tên file: không sao lưu và cũng không ghi được.
        fs::create_dir(dir.path().join("Look_Converted.costyle")).unwrap();
        assert!(write_costyle(dir.path(), &backup, "Look_Converted.costyle", "moi").is_err());
        assert!(dir.path().join("Look_Converted.costyle").is_dir());
        // Thư mục đích không có thật.
        assert!(write_costyle(&dir.path().join("khong_co"), &backup, "A.costyle", "moi").is_err());
    }

    #[test]
    fn a_costyle_name_with_a_path_in_it_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let backup = dir.path().join("backup_x");
        for name in ["../x.costyle", "sub\\x.costyle", "C:\\x.costyle", ""] {
            assert!(write_costyle(dir.path(), &backup, name, "moi").is_err(), "{name:?}");
        }
        assert!(fs::read_dir(dir.path()).unwrap().next().is_none());
    }

    #[test]
    fn preset_modes_map_onto_the_batch_modes_and_the_price_keys_of_the_old_tabs() {
        assert_eq!(PresetMode::default(), PresetMode::LrToC1);
        assert_eq!(PresetMode::ALL.map(PresetMode::batch_mode), [None, Some(C1Mode::C1ToC1), Some(C1Mode::LrToLr)]);
        assert_eq!(PresetMode::ALL.map(PresetMode::has_params), [false, true, true]);
        // Giá giữ đúng khoá của công cụ cũ: LR → C1 là `lr_c1`, hai chế độ sửa tại chỗ từng thuộc C1 → XMP là `c1_xmp`.
        assert_eq!(PresetMode::ALL.map(PresetMode::cost_key), ["lr_c1", "c1_xmp", "c1_xmp"]);
        assert_eq!(PresetMode::ALL.map(PresetMode::wb_locked), [false, true, false]);
        assert_eq!(PresetMode::ALL.map(PresetMode::brightness_locked), [false, false, true]);
        // Hai chế độ có thông số đều là chế độ sửa tại chỗ: không cần file mẫu, ô Rotation bị khoá.
        for mode in PresetMode::ALL.into_iter().filter_map(PresetMode::batch_mode) {
            assert!(mode.in_place() && !mode.needs_template() && mode.rotation_locked(), "{mode:?}");
        }
    }

    #[test]
    fn every_preset_mode_has_its_texts() {
        use crate::i18n::{Lang, tr};
        for mode in PresetMode::ALL {
            for key in [mode.label_key(), mode.hint_key()] {
                for lang in Lang::ALL {
                    assert_ne!(tr(lang, key), key, "thiếu khoá {key} ({lang:?})");
                }
            }
        }
    }

    #[test]
    fn the_default_extension_is_added_only_when_the_name_has_none() {
        assert_eq!(with_default_extension(PathBuf::from("/x/a"), "costyle"), PathBuf::from("/x/a.costyle"));
        assert_eq!(with_default_extension(PathBuf::from("/x/a.costyle"), "costyle"), PathBuf::from("/x/a.costyle"));
        assert_eq!(with_default_extension(PathBuf::from("/x/a.txt"), "costyle"), PathBuf::from("/x/a.txt"));
    }
}
