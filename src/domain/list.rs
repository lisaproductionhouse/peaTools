//! Màn hình List: cách liệt kê, bộ lọc đuôi và định dạng danh sách tên file.

/// Cách liệt kê.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListMode {
    /// Danh sách tên file phẳng (ghép theo `ListFormat`).
    Files,
    /// Cây thư mục: duyệt đệ quy mọi thư mục con rồi vẽ dạng ASCII (`├──`, `└──`).
    Tree,
}

impl ListMode {
    pub const ALL: [ListMode; 2] = [ListMode::Files, ListMode::Tree];

    pub fn index(self) -> usize {
        match self {
            ListMode::Files => 0,
            ListMode::Tree => 1,
        }
    }
}

/// Bộ lọc theo đuôi file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExtensionFilter {
    /// Không lọc: lấy mọi file trong thư mục, bất kể đuôi.
    All,
    /// Chỉ các đuôi này (chữ thường, không có dấu chấm).
    Only(Vec<String>),
}

impl ExtensionFilter {
    /// Chưa có điều kiện lọc nào dùng được: chọn lọc theo đuôi nhưng danh sách đuôi rỗng.
    pub fn is_empty(&self) -> bool {
        matches!(self, ExtensionFilter::Only(extensions) if extensions.is_empty())
    }
}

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

    #[test]
    fn mode_indexes_follow_all() {
        for (index, mode) in ListMode::ALL.into_iter().enumerate() {
            assert_eq!(mode.index(), index);
        }
    }

    #[test]
    fn only_an_empty_extension_list_is_unusable() {
        assert!(ExtensionFilter::Only(Vec::new()).is_empty());
        assert!(!ExtensionFilter::Only(vec!["arw".into()]).is_empty());
        assert!(!ExtensionFilter::All.is_empty());
    }
}
