//! Màn hình List: định dạng danh sách tên file.

/// Cách nối các tên file thành một văn bản.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ListFormat {
    /// Mỗi file 1 hàng (nối bằng xuống dòng).
    Lines,
    /// Nối bằng chuỗi tuỳ ý, kể cả khoảng trắng hay nhiều ký tự (vd. `", "`, `"; "`, `" * "`).
    Custom(String),
}

impl ListFormat {
    /// Dấu phân cách điền sẵn cho kiểu tuỳ chỉnh.
    pub const DEFAULT_SEPARATOR: &'static str = ", ";

    pub fn separator(&self) -> &str {
        match self {
            ListFormat::Lines => "\n",
            ListFormat::Custom(separator) => separator,
        }
    }

    pub fn join(&self, names: &[String]) -> String {
        names.join(self.separator())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names() -> Vec<String> {
        ["a.arw", "b.arw", "c.arw"].map(String::from).to_vec()
    }

    fn custom(separator: &str) -> ListFormat {
        ListFormat::Custom(separator.to_string())
    }

    #[test]
    fn joins_with_newline() {
        assert_eq!(ListFormat::Lines.join(&names()), "a.arw\nb.arw\nc.arw");
    }

    #[test]
    fn joins_with_any_custom_separator() {
        assert_eq!(
            custom(ListFormat::DEFAULT_SEPARATOR).join(&names()),
            "a.arw, b.arw, c.arw"
        );
        assert_eq!(custom("; ").join(&names()), "a.arw; b.arw; c.arw");
        assert_eq!(custom(" ").join(&names()), "a.arw b.arw c.arw");
        assert_eq!(custom(" * ").join(&names()), "a.arw * b.arw * c.arw");
        assert_eq!(custom("|").join(&names()), "a.arw|b.arw|c.arw");
    }

    #[test]
    fn custom_separator_is_used_verbatim() {
        // Không cắt khoảng trắng đầu/cuối và không diễn giải ký tự đặc biệt.
        assert_eq!(custom("  ").join(&names()), "a.arw  b.arw  c.arw");
        assert_eq!(custom("\\n").join(&names()), "a.arw\\nb.arw\\nc.arw");
    }

    #[test]
    fn single_name_has_no_separator() {
        let one = ["a.arw".to_string()];
        assert_eq!(custom(", ").join(&one), "a.arw");
        assert_eq!(ListFormat::Lines.join(&one), "a.arw");
    }

    #[test]
    fn empty_list_gives_empty_text() {
        assert_eq!(custom(", ").join(&[]), "");
        assert_eq!(ListFormat::Lines.join(&[]), "");
    }
}
