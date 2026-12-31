//! Đuôi file: danh sách RAW có sẵn, cách đọc ô "Đuôi khác" và các nút đuôi đi cùng ô đó.

/// Các đuôi RAW phổ biến hiện thành nút chọn nhanh (chữ thường, không có dấu chấm); đuôi
/// khác nhập ở ô "đuôi khác".
pub const RAW_EXTENSIONS: [&str; 6] = ["arw", "cr2", "cr3", "nef", "raf", "dng"];

/// Toàn bộ đuôi RAW thường gặp (kể cả loại ít dùng) — làm đuôi mặc định khi quét dung lượng ảnh.
pub const ALL_RAW_EXTENSIONS: [&str; 10] = [
    "arw", "cr2", "cr3", "nef", "raf", "dng", "orf", "rw2", "pef", "srw",
];

/// Ký tự ngăn cách các đuôi trong ô nhập.
fn is_separator(c: char) -> bool {
    c == ',' || c == ';' || c.is_whitespace()
}

/// Đuôi của một mục người dùng gõ: bỏ `*` và dấu chấm đầu, đưa về chữ thường. Rỗng hoặc có ký
/// tự lạ thì không phải đuôi.
fn normalize_extension(token: &str) -> Option<String> {
    let ext = token
        .trim()
        .trim_start_matches('*')
        .trim_start_matches('.')
        .to_ascii_lowercase();
    let valid = !ext.is_empty() && ext.chars().all(|c| c.is_ascii_alphanumeric());
    valid.then_some(ext)
}

/// `"jpg, .PNG; *.mp4  mov"` → `["jpg", "png", "mp4", "mov"]`.
/// Chấp nhận dấu phẩy / chấm phẩy / khoảng trắng, bỏ dấu chấm và `*` đầu, bỏ trùng, bỏ ký tự lạ.
pub fn parse_extensions(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for ext in text.split(is_separator).filter_map(normalize_extension) {
        if !out.contains(&ext) {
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

/// Gỡ đúng các đuôi trong `remove` khỏi chữ người dùng gõ; các mục còn lại và dấu phân cách đứng
/// trước chúng giữ nguyên như đã gõ. Vd. gỡ `arw` khỏi `"jpg, .ARW, png"` → `"jpg, png"`.
fn remove_extensions(text: &str, remove: &[&str]) -> String {
    // Mỗi mục đi kèm dấu phân cách đứng trước nó; `tail` là phần dấu phân cách còn lại ở cuối.
    let mut items: Vec<(&str, &str)> = Vec::new();
    let mut tail = text;
    while let Some(start) = tail.find(|c| !is_separator(c)) {
        let (separator, rest) = tail.split_at(start);
        let (token, rest) = rest.split_at(rest.find(is_separator).unwrap_or(rest.len()));
        items.push((separator, token));
        tail = rest;
    }

    let removed =
        |token: &str| normalize_extension(token).is_some_and(|ext| remove.contains(&ext.as_str()));
    if !items.iter().any(|(_, token)| removed(token)) {
        return text.to_owned();
    }
    let lead = items[0].0;
    let mut out = String::new();
    for (separator, token) in items.into_iter().filter(|(_, token)| !removed(token)) {
        out.push_str(if out.is_empty() { lead } else { separator });
        out.push_str(token);
    }
    if !out.is_empty() {
        out.push_str(tail);
    }
    out
}

/// Các nút đuôi trong `RAW_EXTENSIONS` đi cùng ô "Đuôi khác". Nút sáng khi đuôi của nó đang được
/// áp dụng: do bật nút, hoặc do gõ đúng đuôi đó vào ô. Đuôi không có nút thì chỉ người dùng sửa.
#[derive(Clone, Debug)]
pub struct ExtensionChips {
    on: [bool; RAW_EXTENSIONS.len()],
}

impl Default for ExtensionChips {
    /// Bật sẵn toàn bộ nút.
    fn default() -> Self {
        Self {
            on: [true; RAW_EXTENSIONS.len()],
        }
    }
}

impl ExtensionChips {
    /// Nút nào đang sáng (theo thứ tự `RAW_EXTENSIONS`) khi ô đang chứa `typed`.
    pub fn lit(&self, typed: &str) -> [bool; RAW_EXTENSIONS.len()] {
        let typed = parse_extensions(typed);
        std::array::from_fn(|i| self.on[i] || typed.iter().any(|ext| ext == RAW_EXTENSIONS[i]))
    }

    /// Đuôi đang áp dụng: các nút sáng rồi đến đuôi khác trong ô; chữ thường, bỏ trùng.
    pub fn applied(&self, typed: &str) -> Vec<String> {
        let lit: Vec<&str> = RAW_EXTENSIONS
            .into_iter()
            .zip(self.lit(typed))
            .filter_map(|(ext, on)| on.then_some(ext))
            .collect();
        merge_extensions(&lit, typed)
    }

    /// Bấm nút `index`: đang sáng thì tắt, đang tắt thì bật. Tắt một đuôi có gõ trong ô thì trả
    /// về chữ mới của ô (chỉ gỡ đúng đuôi đó).
    pub fn toggle(&mut self, index: usize, typed: &str) -> Option<String> {
        self.on[index] = !self.lit(typed)[index];
        if self.on[index] {
            return None;
        }
        let text = remove_extensions(typed, &[RAW_EXTENSIONS[index]]);
        (text != typed).then_some(text)
    }

    /// "Chọn tất cả" / "Bỏ chọn" các nút. Bỏ chọn thì đuôi có nút đang gõ trong ô cũng được gỡ,
    /// đuôi khác giữ nguyên; trả về chữ mới của ô khi có thay đổi.
    pub fn set_all(&mut self, on: bool, typed: &str) -> Option<String> {
        self.on = [on; RAW_EXTENSIONS.len()];
        if on {
            return None;
        }
        let text = remove_extensions(typed, &RAW_EXTENSIONS);
        (text != typed).then_some(text)
    }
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

    #[test]
    fn removing_keeps_the_other_entries_as_typed() {
        assert_eq!(remove_extensions("jpg, .ARW, png", &["arw"]), "jpg, png");
        assert_eq!(remove_extensions("arw, jpg", &["arw"]), "jpg");
        assert_eq!(remove_extensions("jpg;*.arw  MP4", &["arw"]), "jpg  MP4");
        assert_eq!(remove_extensions("jpg, arw, ", &["arw"]), "jpg, ");
        assert_eq!(remove_extensions("arw, arw", &["arw"]), "");
        assert_eq!(remove_extensions("jpg ,arw2", &["arw"]), "jpg ,arw2");
    }

    #[test]
    fn chip_toggle_leaves_custom_extensions_alone() {
        let mut chips = ExtensionChips::default();
        assert_eq!(chips.toggle(0, "jpg, png"), None);
        assert_eq!(
            chips.applied("jpg, png"),
            ["cr2", "cr3", "nef", "raf", "dng", "jpg", "png"]
        );
        assert_eq!(chips.toggle(0, "jpg, png"), None);
        assert_eq!(chips.applied("jpg, png")[0], "arw");
    }

    #[test]
    fn typed_preset_lights_its_chip_and_turning_it_off_removes_only_it() {
        let mut chips = ExtensionChips::default();
        chips.set_all(false, "");
        assert_eq!(
            chips.lit("jpg, .ARW"),
            [true, false, false, false, false, false]
        );
        assert_eq!(chips.applied("jpg, .ARW"), ["arw", "jpg"]);
        assert_eq!(chips.toggle(0, "jpg, .ARW").as_deref(), Some("jpg"));
        assert_eq!(chips.applied("jpg"), ["jpg"]);
    }

    #[test]
    fn clear_all_turns_off_every_chip_but_keeps_custom_extensions() {
        let mut chips = ExtensionChips::default();
        let text = chips.set_all(false, "cr3, jpg, png");
        assert_eq!(text.as_deref(), Some("jpg, png"));
        assert_eq!(chips.applied("jpg, png"), ["jpg", "png"]);
        assert_eq!(chips.set_all(true, "jpg, png"), None);
        assert_eq!(chips.applied("jpg, png").len(), 8);
    }
}
