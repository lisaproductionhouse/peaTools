//! Màn hình List: định dạng danh sách tên file.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ListFormat {
    /// Mỗi file 1 hàng.
    #[default]
    Lines,
    /// `a, b, c`
    Comma,
    /// `a; b; c`
    Semicolon,
    /// `a b c` trên một hàng.
    Space,
}

impl ListFormat {
    pub const ALL: [ListFormat; 4] = [
        ListFormat::Lines,
        ListFormat::Comma,
        ListFormat::Semicolon,
        ListFormat::Space,
    ];

    pub const fn separator(self) -> &'static str {
        match self {
            ListFormat::Lines => "\n",
            ListFormat::Comma => ", ",
            ListFormat::Semicolon => "; ",
            ListFormat::Space => " ",
        }
    }

    pub fn index(self) -> usize {
        Self::ALL
            .iter()
            .position(|format| *format == self)
            .unwrap_or(0)
    }

    pub fn join(self, names: &[String]) -> String {
        names.join(self.separator())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names() -> Vec<String> {
        ["a.arw", "b.arw", "c.arw"].map(String::from).to_vec()
    }

    #[test]
    fn joins_with_every_separator() {
        assert_eq!(ListFormat::Lines.join(&names()), "a.arw\nb.arw\nc.arw");
        assert_eq!(ListFormat::Comma.join(&names()), "a.arw, b.arw, c.arw");
        assert_eq!(ListFormat::Semicolon.join(&names()), "a.arw; b.arw; c.arw");
        assert_eq!(ListFormat::Space.join(&names()), "a.arw b.arw c.arw");
    }

    #[test]
    fn empty_list_gives_empty_text() {
        assert_eq!(ListFormat::Comma.join(&[]), "");
    }
}
