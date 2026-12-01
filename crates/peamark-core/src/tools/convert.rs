//! Tab LR → C1 và C1 → XMP (`_build_tab_lr_c1`, `_build_tab_c1_xmp`), tách khỏi giao diện.
//!
//! Hai tab không tự tính gì: app chỉ đọc file, gói gửi server (`lr_xmp_to_c1.php`, `c1_to_xmp.php`) rồi ghi kết quả ra
//! đĩa. Server trừ phí NGAY trong request chuyển đổi (không gọi `deduct_balance.php`) và trả số dư mới trong phản hồi,
//! nên ở đây chỉ có việc đóng gói dữ liệu, đọc phản hồi và ghi file; việc gọi mạng nằm ở `service`.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use chrono::NaiveDateTime;
use serde_json::{Map, Value};

use super::{pathutil, pytext};
use crate::{pycompat, session::Deduction};

// ---------------------------------------------------------------------------------------------------------------
// Chế độ và tuỳ chọn của tab C1 → XMP
// ---------------------------------------------------------------------------------------------------------------

/// Ba chế độ của tab C1 → XMP (`c1x_mode_var`).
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

    /// Khoá i18n của nút chọn chế độ.
    pub fn label_key(self) -> &'static str {
        match self {
            C1Mode::C1ToLr => "mode_c1x_c1lr",
            C1Mode::C1ToC1 => "mode_c1x_c1c1",
            C1Mode::LrToLr => "mode_c1x_lrlr",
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
}

/// Năm ô tick chọn thông số cần đồng bộ (mặc định bật cả năm).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct C1Checks {
    pub exposure: bool,
    pub brightness: bool,
    pub wb: bool,
    pub shadows: bool,
    pub saturation: bool,
}

impl Default for C1Checks {
    fn default() -> Self {
        C1Checks { exposure: true, brightness: true, wb: true, shadows: true, saturation: true }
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

/// `payload_obj` của `_c1x_send_batch`, đúng thứ tự khoá của Python.
pub fn batch_payload(
    mode: C1Mode,
    checks: &C1Checks,
    offsets: &C1Offsets,
    items: Vec<BatchItem>,
    template: Option<String>,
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
        .into_iter()
        .map(|item| {
            let mut entry = Map::new();
            entry.insert("filename".into(), Value::from(item.filename));
            entry.insert("cos_data".into(), Value::from(item.cos_data));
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
    items: Vec<BatchItem>,
    template: Option<String>,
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

/// Tên file xuất của chế độ `C1ToLr`: `fname.replace('.cos', '').replace('.ARW', '') + ".xmp"` (thay MỌI chỗ khớp, phân
/// biệt hoa thường).
pub fn xmp_output_name(filename: &str) -> String {
    format!("{}.xmp", filename.replace(".cos", "").replace(".ARW", ""))
}

/// Tên file server trả về có an toàn để ghép vào thư mục không? Tên do server quyết định và bị ghép vào đường dẫn (ghi đè
/// tại chỗ!), nên từ chối tên có dấu phân cách thư mục, ổ đĩa hay `..`: bản Python nối thẳng và sẽ ghi ra ngoài thư mục.
pub fn is_plain_file_name(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\', ':', '\0'])
}

/// Việc xảy ra với một file khi áp kết quả của server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ItemOutcome {
    /// `C1ToLr`: đã ghi `dst` (trong thư mục xuất).
    Converted { src: String, dst: String },
    /// `C1ToC1` / `LrToLr`: đã sao lưu bản gốc rồi ghi đè.
    Updated { name: String },
    /// Server báo file này lỗi (`status` khác "success").
    ServerError { name: String, message: Option<String> },
    /// Server báo thành công nhưng không kèm nội dung; không đụng tới file nào.
    EmptyContent { name: String },
    /// Tên file server trả về không an toàn; không đụng tới file nào.
    BadName { name: String },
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
    /// `C1ToLr`: thư mục xuất do người dùng chọn. Hai chế độ kia: thư mục sao lưu. Phải đã tồn tại.
    pub out_dir: &'a Path,
}

/// Ghi kết quả của một file. Với chế độ ghi đè tại chỗ, SAO CHÉP bản gốc sang thư mục sao lưu trước (bản gốc vẫn còn
/// nguyên trong lúc đó) rồi mới ghi đè, nên nếu ghi lỗi giữa chừng thì bản sao lưu vẫn an toàn.
pub fn apply_item(output: &Output<'_>, item: &ItemResult) -> ItemOutcome {
    let name = item.filename.clone();
    if !item.ok {
        return ItemOutcome::ServerError { name, message: item.message.clone() };
    }
    if !is_plain_file_name(&item.filename) {
        return ItemOutcome::BadName { name };
    }
    let Some(content) = item.content.as_deref().filter(|content| !content.is_empty()) else {
        return ItemOutcome::EmptyContent { name };
    };
    if output.mode.needs_template() {
        let dst = xmp_output_name(&item.filename);
        return match pytext::write_text(&output.out_dir.join(&dst), content) {
            Ok(()) => ItemOutcome::Converted { src: name, dst },
            Err(e) => ItemOutcome::WriteFailed { name, error: e.to_string() },
        };
    }
    let original = output.src_folder.join(&item.filename);
    let backup = output.out_dir.join(&item.filename);
    match pathutil::copy2(&original, &backup).and_then(|()| pytext::write_text(&original, content)) {
        Ok(()) => ItemOutcome::Updated { name },
        Err(e) => ItemOutcome::WriteFailed { name, error: e.to_string() },
    }
}

/// `os.makedirs(path, exist_ok=True)`.
pub fn make_dirs(path: &Path) -> io::Result<()> {
    fs::create_dir_all(path)
}

// ---------------------------------------------------------------------------------------------------------------
// LR → C1
// ---------------------------------------------------------------------------------------------------------------

/// Tên file gợi ý trong hộp "Lưu": `f"{base_name}_Converted.costyle"`.
pub fn costyle_file_name(source: &Path) -> String {
    let name = pathutil::basename(source);
    format!("{}_Converted.costyle", pathutil::splitext(&name).0)
}

/// `defaultextension` của hộp "Lưu": người dùng gõ tên không có đuôi thì thêm đuôi mặc định.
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
        let checks = C1Checks { exposure: true, brightness: false, wb: true, shadows: true, saturation: false };
        let offsets = C1Offsets { exposure: 0.3, brightness: -4, temp: 50, tint: -2, shadows: 5, saturation: 0 };
        let items = vec![item("a.cos", "<x a=\"1\">\nTiếng Việt</x>"), item("b.cos", "é\t\\")];
        let got = batch_json(C1Mode::C1ToLr, &checks, &offsets, items, Some("<xmpmeta>\n\"q\"</xmpmeta>".into()));
        // Chuỗi mẫu là kết quả của `json.dumps(payload_obj)` trong Python với cùng dữ liệu.
        let expected = r##"{"mode": "c1_to_lr", "opt_exposure": true, "opt_brightness": false, "opt_wb": true, "opt_shadows": true, "opt_saturation": false, "exp_offset": 0.3, "bri_offset": -4, "temp_offset": 50, "tint_offset": -2, "sha_offset": 5, "sat_offset": 0, "items": [{"filename": "a.cos", "cos_data": "<x a=\"1\">\nTi\u1ebfng Vi\u1ec7t</x>"}, {"filename": "b.cos", "cos_data": "\u00e9\t\\"}], "xmp_template": "<xmpmeta>\n\"q\"</xmpmeta>"}"##;
        assert_eq!(got, expected);
    }

    #[test]
    fn in_place_modes_send_no_template_key() {
        let checks = C1Checks { exposure: true, brightness: true, wb: false, shadows: true, saturation: true };
        let offsets = C1Offsets { exposure: -1.25, brightness: 0, temp: 0, tint: 0, shadows: 0, saturation: 0 };
        for mode in [C1Mode::C1ToC1, C1Mode::LrToLr] {
            let got = batch_json(mode, &checks, &offsets, Vec::new(), Some("bị bỏ qua".into()));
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
            let got = batch_json(C1Mode::C1ToC1, &checks, &offsets, Vec::new(), None);
            assert!(got.contains(&format!("\"exp_offset\": {text},")), "{value} -> {got}");
        }
    }

    #[test]
    fn a_missing_template_is_sent_as_null_in_c1_to_lr() {
        let offsets = C1OffsetText::default().parse().unwrap();
        let got = batch_json(C1Mode::C1ToLr, &C1Checks::default(), &offsets, Vec::new(), None);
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

    // ----- ghi kết quả ra đĩa -------------------------------------------------------------------------------------

    fn ok_result(name: &str, content: &str) -> ItemResult {
        ItemResult { filename: name.into(), ok: true, message: None, content: Some(content.into()) }
    }

    #[test]
    fn output_names_replace_every_marker_like_python() {
        assert_eq!(xmp_output_name("IMG_001.cos"), "IMG_001.xmp");
        assert_eq!(xmp_output_name("IMG_001.ARW.cos"), "IMG_001.xmp");
        assert_eq!(xmp_output_name("A.cos.cos"), "A.xmp");
        assert_eq!(xmp_output_name("x.ARW.ARW.cos"), "x.xmp");
        assert_eq!(xmp_output_name("a.COS"), "a.COS.xmp", "phân biệt hoa thường");
        assert_eq!(xmp_output_name("a.arw.cos"), "a.arw.xmp");
        assert_eq!(xmp_output_name(".cos"), ".xmp");
    }

    #[test]
    fn only_plain_file_names_are_accepted_from_the_server() {
        for name in ["a.cos", "IMG 1.cos", "ảnh.cos", "a..cos", "...cos"] {
            assert!(is_plain_file_name(name), "{name}");
        }
        for name in ["", ".", "..", "a/b.cos", "..\\x.cos", "/etc/x", "C:x.cos", "C:\\x.cos", "a\0b"] {
            assert!(!is_plain_file_name(name), "{name:?}");
        }
    }

    #[test]
    fn c1_to_lr_writes_new_xmp_files_into_the_output_folder() {
        let dir = tempfile::tempdir().unwrap();
        let (src, out) = (dir.path().join("src"), dir.path().join("out"));
        fs::create_dir_all(&src).unwrap();
        make_dirs(&out).unwrap();
        make_dirs(&out).unwrap(); // đã có thì không lỗi (`exist_ok=True`)
        let output = Output { mode: C1Mode::C1ToLr, src_folder: &src, out_dir: &out };

        let outcome = apply_item(&output, &ok_result("IMG_001.ARW.cos", "<xmp>\nTiếng Việt</xmp>"));
        assert_eq!(outcome, ItemOutcome::Converted { src: "IMG_001.ARW.cos".into(), dst: "IMG_001.xmp".into() });
        assert!(outcome.is_ok());
        let written = fs::read(out.join("IMG_001.xmp")).unwrap();
        let expected = format!("<xmp>{nl}Tiếng Việt</xmp>", nl = pytext::OS_NEWLINE);
        assert_eq!(written, expected.as_bytes());
        assert!(fs::read_dir(&src).unwrap().next().is_none(), "không đụng tới thư mục nguồn");
    }

    #[test]
    fn in_place_modes_back_up_the_original_then_overwrite_it() {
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

        let output = Output { mode: C1Mode::C1ToC1, src_folder: dir.path(), out_dir: &backup };
        let outcome = apply_item(&output, &ok_result("a.cos", "moi\n"));
        assert_eq!(outcome, ItemOutcome::Updated { name: "a.cos".into() });
        assert_eq!(fs::read(backup.join("a.cos")).unwrap(), b"goc", "bản sao lưu là nội dung cũ");
        assert_eq!(fs::metadata(backup.join("a.cos")).unwrap().modified().unwrap(), old, "giữ thời gian sửa đổi");
        let expected = format!("moi{}", pytext::OS_NEWLINE);
        assert_eq!(fs::read(&original).unwrap(), expected.as_bytes(), "file gốc được ghi đè tại chỗ");
    }

    #[test]
    fn a_failed_backup_leaves_the_original_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let original = dir.path().join("a.xmp");
        fs::write(&original, b"goc").unwrap();
        // Thư mục sao lưu chưa được tạo nên không sao chép được: tuyệt đối không được ghi đè bản gốc.
        let missing = dir.path().join("khong_co");
        let output = Output { mode: C1Mode::LrToLr, src_folder: dir.path(), out_dir: &missing };
        let outcome = apply_item(&output, &ok_result("a.xmp", "moi"));
        assert!(matches!(outcome, ItemOutcome::WriteFailed { ref name, .. } if name == "a.xmp"), "{outcome:?}");
        assert!(!outcome.is_ok());
        assert_eq!(fs::read(&original).unwrap(), b"goc");

        // File gốc không còn trong thư mục: lỗi, không tạo file mới.
        let output = Output { mode: C1Mode::LrToLr, src_folder: dir.path(), out_dir: dir.path() };
        let outcome = apply_item(&output, &ok_result("vanished.xmp", "moi"));
        assert!(matches!(outcome, ItemOutcome::WriteFailed { .. }), "{outcome:?}");
        assert!(!dir.path().join("vanished.xmp").exists());
    }

    #[test]
    fn c1_to_lr_reports_a_write_failure_per_file() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("khong_co");
        let output = Output { mode: C1Mode::C1ToLr, src_folder: dir.path(), out_dir: &missing };
        match apply_item(&output, &ok_result("a.cos", "x")) {
            ItemOutcome::WriteFailed { name, error } => {
                assert_eq!(name, "a.cos");
                assert!(!error.is_empty());
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn server_errors_empty_content_and_unsafe_names_never_touch_the_disk() {
        let dir = tempfile::tempdir().unwrap();
        let victim = dir.path().join("a.cos");
        fs::write(&victim, b"goc").unwrap();
        let backup = dir.path().join("backup");
        make_dirs(&backup).unwrap();
        let output = Output { mode: C1Mode::C1ToC1, src_folder: dir.path(), out_dir: &backup };

        let failed = ItemResult { filename: "a.cos".into(), ok: false, message: Some("hỏng".into()), content: None };
        assert_eq!(
            apply_item(&output, &failed),
            ItemOutcome::ServerError { name: "a.cos".into(), message: Some("hỏng".into()) }
        );
        for content in [None, Some(String::new())] {
            let empty = ItemResult { filename: "a.cos".into(), ok: true, message: None, content };
            assert_eq!(apply_item(&output, &empty), ItemOutcome::EmptyContent { name: "a.cos".into() });
        }
        for name in ["../a.cos", "sub\\a.cos", "C:\\Windows\\x.cos", ""] {
            assert_eq!(apply_item(&output, &ok_result(name, "moi")), ItemOutcome::BadName { name: name.into() });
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

    #[test]
    fn costyle_names_follow_the_python_save_dialog() {
        assert_eq!(costyle_file_name(Path::new("/x/My Preset.xmp")), "My Preset_Converted.costyle");
        assert_eq!(costyle_file_name(Path::new("a.b.lrtemplate")), "a.b_Converted.costyle");
        assert_eq!(costyle_file_name(Path::new("noext")), "noext_Converted.costyle");
        assert_eq!(costyle_file_name(Path::new("/x/.hidden")), ".hidden_Converted.costyle");
    }

    #[test]
    fn the_default_extension_is_added_only_when_the_name_has_none() {
        assert_eq!(with_default_extension(PathBuf::from("/x/a"), "costyle"), PathBuf::from("/x/a.costyle"));
        assert_eq!(with_default_extension(PathBuf::from("/x/a.costyle"), "costyle"), PathBuf::from("/x/a.costyle"));
        assert_eq!(with_default_extension(PathBuf::from("/x/a.txt"), "costyle"), PathBuf::from("/x/a.txt"));
    }
}
