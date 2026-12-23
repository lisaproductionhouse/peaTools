//! Cây thư mục dạng ASCII (màn hình List, kiểu "Cây thư mục").
//!
//! Chỉ làm phần thuần dữ liệu: nhận cây đã duyệt xong (`TreeEntry`) rồi vẽ ra văn bản. Việc duyệt
//! thư mục thật thuộc về `Processor`.

/// Một mục trong cây: file, hoặc thư mục kèm các mục con.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TreeEntry {
    File(String),
    Dir {
        name: String,
        entries: Vec<TreeEntry>,
    },
}

impl TreeEntry {
    #[cfg(test)]
    pub fn file(name: impl Into<String>) -> Self {
        TreeEntry::File(name.into())
    }

    pub fn dir(name: impl Into<String>, entries: Vec<TreeEntry>) -> Self {
        TreeEntry::Dir {
            name: name.into(),
            entries,
        }
    }

    fn name(&self) -> &str {
        match self {
            TreeEntry::File(name) | TreeEntry::Dir { name, .. } => name,
        }
    }

    fn is_dir(&self) -> bool {
        matches!(self, TreeEntry::Dir { .. })
    }
}

/// Tên các file (không tính thư mục) trong cây, duyệt sâu theo thứ tự đã lưu.
pub fn file_names(entries: &[TreeEntry]) -> Vec<String> {
    let mut names = Vec::new();
    collect_files(entries, &mut names);
    names
}

fn collect_files(entries: &[TreeEntry], names: &mut Vec<String>) {
    for entry in entries {
        match entry {
            TreeEntry::File(name) => names.push(name.clone()),
            TreeEntry::Dir { entries, .. } => collect_files(entries, names),
        }
    }
}

/// Vẽ cây dạng ASCII: dòng đầu là thư mục gốc `root/`, rồi các mục con với `├──` / `└──` và `│`
/// nối nhánh. Thư mục liệt kê trước file; mỗi nhóm xếp theo chữ cái, không phân biệt hoa thường.
pub fn render_tree(root: &str, entries: &[TreeEntry]) -> String {
    let root = if root.ends_with(['/', '\\']) {
        root.to_string()
    } else {
        format!("{root}/")
    };
    let mut lines = vec![root];
    push_children(entries, "", &mut lines);
    lines.join("\n")
}

fn push_children(entries: &[TreeEntry], prefix: &str, lines: &mut Vec<String>) {
    let mut sorted: Vec<&TreeEntry> = entries.iter().collect();
    sorted.sort_by_cached_key(|entry| (!entry.is_dir(), entry.name().to_lowercase()));

    let last = sorted.len().saturating_sub(1);
    for (index, entry) in sorted.into_iter().enumerate() {
        let is_last = index == last;
        let branch = if is_last { "└── " } else { "├── " };
        match entry {
            TreeEntry::File(name) => lines.push(format!("{prefix}{branch}{name}")),
            TreeEntry::Dir { name, entries } => {
                lines.push(format!("{prefix}{branch}{name}/"));
                let indent = if is_last { "    " } else { "│   " };
                push_children(entries, &format!("{prefix}{indent}"), lines);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<TreeEntry> {
        vec![
            TreeEntry::file("zeta.arw"),
            TreeEntry::dir(
                "Day2",
                vec![TreeEntry::file("b.arw"), TreeEntry::file("A.arw")],
            ),
            TreeEntry::dir(
                "day1",
                vec![TreeEntry::dir("Raw", vec![TreeEntry::file("c.arw")])],
            ),
            TreeEntry::file("alpha.arw"),
        ]
    }

    #[test]
    fn draws_branches_with_dirs_first_and_case_insensitive_order() {
        let expected = "\
Project/
├── day1/
│   └── Raw/
│       └── c.arw
├── Day2/
│   ├── A.arw
│   └── b.arw
├── alpha.arw
└── zeta.arw";
        assert_eq!(render_tree("Project", &sample()), expected);
    }

    #[test]
    fn empty_tree_is_just_the_root() {
        assert_eq!(render_tree("Project", &[]), "Project/");
    }

    #[test]
    fn root_keeps_an_existing_trailing_separator() {
        assert_eq!(render_tree("D:\\", &[]), "D:\\");
        assert_eq!(render_tree("a/", &[TreeEntry::file("x")]), "a/\n└── x");
    }

    #[test]
    fn lists_only_files_depth_first() {
        assert_eq!(
            file_names(&sample()),
            ["zeta.arw", "b.arw", "A.arw", "c.arw", "alpha.arw"]
        );
    }
}
