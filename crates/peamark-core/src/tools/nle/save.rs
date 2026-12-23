//! Đặt tên và ghi kết quả của NLE Convert: file XML cho chiều CapCut → FCP7, thư mục project cho chiều FCP7 → CapCut.

use std::{
    fs,
    path::{Path, PathBuf},
};

use serde_json::{Value, json};

use super::{os_error_text, timecode};
use crate::tools::{
    convert::py_type_name,
    pathutil,
    pytext::{self, ReadError},
};

/// Tên timeline khi file XML không có hoặc không đọc được tên.
pub const DEFAULT_TIMELINE_NAME: &str = "Timeline";

/// `re.sub(r'[^a-zA-Z0-9_\- ]', '', name).strip() or "Timeline"`: chỉ giữ chữ cái và chữ số ASCII, `_`, `-` và dấu cách.
fn clean_timeline_name(name: &str) -> String {
    let kept: String = name.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ' ')).collect();
    let trimmed = kept.trim_matches(' ');
    if trimmed.is_empty() { DEFAULT_TIMELINE_NAME.to_string() } else { trimmed.to_string() }
}

/// Tên timeline trong nội dung một file XML FCP7: `<name>` của phần tử `<sequence>` đầu tiên (`.//sequence`), đã lọc
/// ký tự lạ. Không đọc được, không có `sequence`/`name` hay tên rỗng đều cho "Timeline".
pub fn timeline_name_from(xml: &str) -> String {
    let Some(doc) = timecode::parse_xml(xml) else {
        return DEFAULT_TIMELINE_NAME.to_string();
    };
    let root = doc.root_element();
    let name = timecode::descendants_named(root, None, "sequence")
        .next()
        .and_then(|sequence| sequence.children().find(|child| timecode::is_named(*child, None, "name")))
        .and_then(|name| name.text());
    name.map_or_else(|| DEFAULT_TIMELINE_NAME.to_string(), clean_timeline_name)
}

/// Tên timeline của file XML tại `path` (đọc lại file như `ET.parse` của bản Python).
pub fn timeline_name(path: &Path) -> String {
    match fs::read(path) {
        Ok(bytes) => timeline_name_from(&String::from_utf8_lossy(&bytes)),
        Err(_) => DEFAULT_TIMELINE_NAME.to_string(),
    }
}

/// Thư mục project đầu ra chưa tồn tại: `{root}/{name}`, nếu trùng thì `{name}_v2`, `{name}_v3`...
pub fn unique_project_dir(root: &Path, name: &str) -> PathBuf {
    let mut candidate = root.join(name);
    let mut index = 2;
    while pathutil::exists(&candidate) {
        candidate = root.join(format!("{name}_v{index}"));
        index += 1;
    }
    candidate
}

/// Tên file XML gợi ý trong hộp "Lưu": `{tên}.xml`, nếu trong `parent_dir` đã có thì `{tên}_v2.xml`, `{tên}_v3.xml`...
pub fn suggest_xml_name(parent_dir: &str, base: &str) -> String {
    let mut name = format!("{base}.xml");
    let mut counter = 2;
    while pathutil::exists(Path::new(&pathutil::join_py(parent_dir, &name))) {
        name = format!("{base}_v{counter}.xml");
        counter += 1;
    }
    name
}

/// Thư mục chứa project CapCut (`os.path.dirname(target_path)`), nơi hộp "Lưu" mở ra và nơi gợi ý tên không trùng.
pub fn xml_parent_dir(target_path: &str) -> String {
    pathutil::dirname_nt(target_path).to_string()
}

/// `open(path, "w", encoding="utf-8").write(text)` cho file XML kết quả.
pub fn write_xml(path: &Path, text: &str) -> Result<(), String> {
    pytext::write_text(path, text).map_err(|e| os_error_text(&e, &path.to_string_lossy()))
}

/// Hai file của một project CapCut do server trả về.
#[derive(Clone, Debug, PartialEq)]
pub struct CapCutFiles {
    pub content: Value,
    pub meta: Value,
}

/// `json.loads(result_file)` rồi lấy `draft_content` và `draft_meta_info` (thiếu thì `{}`).
pub fn parse_capcut_result(result_file: &str) -> Result<CapCutFiles, String> {
    let value: Value = serde_json::from_str(result_file).map_err(|e| e.to_string())?;
    let Some(object) = value.as_object() else {
        return Err(format!("'{}' object has no attribute 'get'", py_type_name(&value)));
    };
    let part = |key: &str| object.get(key).cloned().unwrap_or_else(|| json!({}));
    Ok(CapCutFiles { content: part("draft_content"), meta: part("draft_meta_info") })
}

/// `json.dump(value, f, ensure_ascii=False, indent=2)`: thụt lề hai dấu cách, giữ nguyên ký tự Unicode.
fn write_json(path: &Path, value: &Value) -> Result<(), String> {
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    pytext::write_text(path, &text).map_err(|e| os_error_text(&e, &path.to_string_lossy()))
}

/// Tạo thư mục project mới (không ghi đè thư mục cũ) trong `root` và ghi `draft_content.json`, `draft_meta_info.json`.
/// Trả về thư mục đã tạo.
pub fn write_capcut_project(root: &Path, timeline: &str, files: &CapCutFiles) -> Result<PathBuf, String> {
    let dir = unique_project_dir(root, timeline);
    fs::create_dir_all(&dir).map_err(|e| os_error_text(&e, &dir.to_string_lossy()))?;
    write_json(&dir.join(super::capcut::CONTENT_FILE), &files.content)?;
    write_json(&dir.join(super::capcut::META_FILE), &files.meta)?;
    Ok(dir)
}

/// Đọc file XML FCP7 làm nội dung gửi lên server (`open(path, 'r', encoding='utf-8').read()`).
pub fn read_xml(path: &Path) -> Result<String, String> {
    pytext::read_text_strict(path).map_err(|e| match e {
        ReadError::Io(err) => os_error_text(&err, &path.to_string_lossy()),
        ReadError::Decode(message) => message,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn xml(name_element: &str) -> String {
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><!DOCTYPE xmeml>
<xmeml version="4"><project><children><sequence id="s1">{name_element}<duration>10</duration></sequence></children></project></xmeml>"#
        )
    }

    #[test]
    fn timeline_name_keeps_only_ascii_letters_digits_underscore_hyphen_and_space() {
        for (element, expected) in [
            ("<name>My Edit v2</name>", "My Edit v2"),
            ("<name>  Phim_A-01  </name>", "Phim_A-01"),
            ("<name>Dự án: số 1!</name>", "D n s 1"),
            ("<name>\n   Cut 1\n</name>", "Cut 1"),
            ("<name>*** ???</name>", "Timeline"),
            ("<name>   </name>", "Timeline"),
            ("<name>Tiếng Việt</name>", "Ting Vit"),
            ("<name>R&amp;D &lt;1&gt;</name>", "RD 1"),
            ("<name><![CDATA[Reel 3]]></name>", "Reel 3"),
            // Không có `name`, `name` rỗng, hoặc bắt đầu bằng phần tử con: `.text` là None.
            ("", "Timeline"),
            ("<name/>", "Timeline"),
            ("<name><x/>abc</name>", "Timeline"),
        ] {
            assert_eq!(timeline_name_from(&xml(element)), expected, "{element}");
        }
    }

    #[test]
    fn timeline_name_uses_the_first_sequence_and_a_direct_name_child() {
        let two = r#"<xmeml><sequence><name>First</name></sequence><sequence><name>Second</name></sequence></xmeml>"#;
        assert_eq!(timeline_name_from(two), "First");
        // `name` lồng sâu hơn một cấp không phải con trực tiếp của `sequence`.
        let nested = r#"<xmeml><sequence><media><name>Deep</name></media></sequence></xmeml>"#;
        assert_eq!(timeline_name_from(nested), "Timeline");
        // `sequence` đầu tiên không có `name` thì không nhìn sang `sequence` sau.
        let first_empty = r#"<xmeml><sequence/><sequence><name>Second</name></sequence></xmeml>"#;
        assert_eq!(timeline_name_from(first_empty), "Timeline");
    }

    #[test]
    fn timeline_name_needs_an_unnamespaced_descendant_sequence() {
        // Phần tử gốc không tính là "cháu" của chính nó.
        assert_eq!(timeline_name_from("<sequence><name>Root</name></sequence>"), "Timeline");
        // Có namespace mặc định thì `.//sequence` của ElementTree không khớp.
        let namespaced = r#"<xmeml xmlns="urn:x"><sequence><name>Edit</name></sequence></xmeml>"#;
        assert_eq!(timeline_name_from(namespaced), "Timeline");
        assert_eq!(timeline_name_from("không phải xml"), "Timeline");
        assert_eq!(timeline_name_from(""), "Timeline");
    }

    #[test]
    fn timeline_name_reads_the_file_and_falls_back_when_missing() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.xml");
        fs::write(&file, xml("<name>Reel 3</name>")).unwrap();
        assert_eq!(timeline_name(&file), "Reel 3");
        assert_eq!(timeline_name(&dir.path().join("khong_co.xml")), "Timeline");
        // Có BOM vẫn đọc được.
        fs::write(&file, format!("\u{feff}{}", xml("<name>Bom</name>"))).unwrap();
        assert_eq!(timeline_name(&file), "Bom");
    }

    #[test]
    fn project_dirs_get_numbered_when_taken() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(unique_project_dir(dir.path(), "Edit"), dir.path().join("Edit"));
        fs::create_dir(dir.path().join("Edit")).unwrap();
        assert_eq!(unique_project_dir(dir.path(), "Edit"), dir.path().join("Edit_v2"));
        fs::create_dir(dir.path().join("Edit_v2")).unwrap();
        // Một file trùng tên cũng là "đã tồn tại".
        fs::write(dir.path().join("Edit_v3"), "x").unwrap();
        assert_eq!(unique_project_dir(dir.path(), "Edit"), dir.path().join("Edit_v4"));
    }

    #[test]
    fn xml_names_get_numbered_when_taken() {
        let dir = tempfile::tempdir().unwrap();
        let parent = dir.path().to_string_lossy().into_owned();
        assert_eq!(suggest_xml_name(&parent, "Phim"), "Phim.xml");
        fs::write(dir.path().join("Phim.xml"), "x").unwrap();
        assert_eq!(suggest_xml_name(&parent, "Phim"), "Phim_v2.xml");
        fs::write(dir.path().join("Phim_v2.xml"), "x").unwrap();
        assert_eq!(suggest_xml_name(&parent, "Phim"), "Phim_v3.xml");
        // Tên project rỗng (toàn ký tự bị cấm) vẫn cho một tên hợp lệ như Python (".xml").
        assert_eq!(suggest_xml_name(&parent, ""), ".xml");
    }

    #[test]
    fn the_xml_is_suggested_next_to_the_project_folder() {
        assert_eq!(xml_parent_dir(r"C:\Users\x\Drafts\My Project"), r"C:\Users\x\Drafts");
        assert_eq!(xml_parent_dir("C:/Users/x/Drafts/My Project"), "C:/Users/x/Drafts");
        // Dấu phân cách ở cuối: `os.path.dirname` trả chính thư mục project.
        assert_eq!(xml_parent_dir(r"C:\Users\x\Drafts\My Project\"), r"C:\Users\x\Drafts\My Project");
        assert_eq!(xml_parent_dir("Project"), "");
    }

    #[test]
    fn the_capcut_result_is_split_into_its_two_files() {
        let files = parse_capcut_result(r#"{"draft_content": {"a": 1}, "draft_meta_info": {"b": [1, 2]}, "extra": 0}"#)
            .unwrap();
        assert_eq!(files, CapCutFiles { content: json!({"a": 1}), meta: json!({"b": [1, 2]}) });
        // Thiếu một phần: `{}` như `combined_data.get(key, {})`; có khoá nhưng null thì giữ null.
        let partial = parse_capcut_result(r#"{"draft_content": null}"#).unwrap();
        assert_eq!(partial, CapCutFiles { content: Value::Null, meta: json!({}) });
        assert_eq!(parse_capcut_result("{}").unwrap(), CapCutFiles { content: json!({}), meta: json!({}) });
    }

    #[test]
    fn a_bad_capcut_result_is_an_error() {
        assert_eq!(parse_capcut_result("[1]"), Err("'list' object has no attribute 'get'".to_string()));
        assert_eq!(parse_capcut_result("\"x\""), Err("'str' object has no attribute 'get'".to_string()));
        assert!(parse_capcut_result("").is_err());
        assert!(parse_capcut_result("<xml/>").is_err());
    }

    #[test]
    fn a_capcut_project_is_written_as_two_indented_json_files() {
        let dir = tempfile::tempdir().unwrap();
        let files = CapCutFiles {
            content: json!({"tracks": [], "meta": {}, "name": "Đầu", "list": [1, {"k": "v"}], "n": 2.5}),
            meta: json!({"draft_name": "Edit"}),
        };
        let out = write_capcut_project(dir.path(), "Edit", &files).unwrap();
        assert_eq!(out, dir.path().join("Edit"));
        let content = fs::read_to_string(out.join("draft_content.json")).unwrap();
        // `json.dump(..., ensure_ascii=False, indent=2)`: Unicode giữ nguyên, mảng/đối tượng rỗng viết gọn.
        let expected = "{\n  \"tracks\": [],\n  \"meta\": {},\n  \"name\": \"Đầu\",\n  \"list\": [\n    1,\n    {\n      \"k\": \"v\"\n    }\n  ],\n  \"n\": 2.5\n}";
        assert_eq!(content.replace("\r\n", "\n"), expected);
        assert_eq!(
            fs::read_to_string(out.join("draft_meta_info.json")).unwrap().replace("\r\n", "\n"),
            "{\n  \"draft_name\": \"Edit\"\n}"
        );

        // Lần sau cùng tên: sang thư mục mới, không ghi đè.
        let second = write_capcut_project(dir.path(), "Edit", &files).unwrap();
        assert_eq!(second, dir.path().join("Edit_v2"));
        assert!(out.join("draft_content.json").is_file() && second.join("draft_content.json").is_file());
    }

    #[test]
    fn writing_into_a_missing_root_creates_it_and_a_file_in_the_way_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let files = CapCutFiles { content: json!({}), meta: json!({}) };
        let nested = dir.path().join("a").join("b");
        let out = write_capcut_project(&nested, "Edit", &files).unwrap();
        assert!(out.join("draft_meta_info.json").is_file());

        let blocker = dir.path().join("blocker");
        fs::write(&blocker, "x").unwrap();
        assert!(write_capcut_project(&blocker, "Edit", &files).is_err());
    }

    #[test]
    fn xml_files_are_written_and_read_like_python_text_files() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("out.xml");
        write_xml(&file, "<a>\nTiếng Việt\n</a>").unwrap();
        let bytes = fs::read(&file).unwrap();
        let expected = if cfg!(windows) { "<a>\r\nTiếng Việt\r\n</a>" } else { "<a>\nTiếng Việt\n</a>" };
        assert_eq!(String::from_utf8(bytes).unwrap(), expected);
        // Đọc lại: xuống dòng được đưa về `\n` như chế độ text của Python.
        assert_eq!(read_xml(&file).unwrap(), "<a>\nTiếng Việt\n</a>");

        let err = read_xml(&dir.path().join("khong_co.xml")).unwrap_err();
        assert!(err.starts_with("[Errno 2] No such file or directory: '"), "{err}");
        fs::write(&file, [b'<', 0xff, b'>']).unwrap();
        assert_eq!(
            read_xml(&file).unwrap_err(),
            "'utf-8' codec can't decode byte 0xff in position 1: invalid start byte"
        );
        let err = write_xml(&dir.path().join("no_dir").join("x.xml"), "x").unwrap_err();
        assert!(err.starts_with("[Errno 2] No such file or directory: '"), "{err}");
    }
}
