//! Đọc project CapCut và dựng nội dung gửi `capcut_to_fcp7.php` (phần xử lý tại máy của `NLEConvertTab`).
//!
//! Một project CapCut là một thư mục có hai file JSON: `draft_meta_info.json` và `draft_content.json`. Trước khi gửi,
//! ứng dụng quét mọi vật liệu video/audio, tìm file thật trên máy (có thể hỏi người dùng để relink) và đọc timecode, fps
//! của file đó; server chỉ nhận project, bảng `timecode_map` và hai cài đặt FPS, DF/NDF.
//!
//! Thông báo lỗi giữ dạng của Python (`'list' object has no attribute 'get'`, `[Errno 2] No such file ...`) vì bản
//! Python hiện chúng nguyên văn trong hộp thoại lỗi; riêng lỗi cú pháp JSON dùng lời của `serde_json`.

use std::path::Path;

use serde_json::{Map, Value, json};

use super::{
    os_error_text,
    relink::Relink,
    sony_meta::Embedded,
    timecode::{self, MediaMeta},
};
use crate::{
    pycompat,
    tools::{
        convert::py_type_name,
        pathutil,
        pytext::{self, ReadError},
    },
};

pub const META_FILE: &str = "draft_meta_info.json";
pub const CONTENT_FILE: &str = "draft_content.json";

/// Tên project khi `draft_meta_info.json` không có tên.
pub const DEFAULT_PROJECT_NAME: &str = "CapCut_Converted";

/// Các khoá có thể chứa đường dẫn file media của một vật liệu, theo thứ tự thử.
const PATH_KEYS: [&str; 7] =
    ["path", "media_path", "file_path", "filePath", "production_path", "source_path", "local_path"];

/// Các khoá có thể chứa FPS của project (trong `draft_content.json` trước, rồi `draft_meta_info.json`), theo thứ tự thử.
const FPS_KEYS: [&str; 5] = ["fps", "frameRate", "frame_rate", "timelineFps", "timeline_fps"];

/// `json.load(open(os.path.join(folder, name), encoding="utf-8"))`.
fn load_json(folder: &str, name: &str) -> Result<Value, String> {
    let path = pathutil::join_py(folder, name);
    let text = pytext::read_text_strict(Path::new(&path)).map_err(|e| match e {
        ReadError::Io(err) => os_error_text(&err, &path),
        ReadError::Decode(message) => message,
    })?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

// ---------------------------------------------------------------------------------------------------------------
// Tự điền FPS và DF/NDF khi chọn thư mục project
// ---------------------------------------------------------------------------------------------------------------

/// Giá trị điền sẵn cho hai ô cài đặt sau khi chọn thư mục project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Autofill {
    pub fps: String,
    /// "DF" hoặc "NDF".
    pub df_ndf: &'static str,
}

/// Chuỗi FPS điền vào ô: số nguyên (sai lệch dưới 0.01) viết không có phần thập phân, còn lại tối đa ba chữ số lẻ bỏ
/// số 0 thừa (`29.97`, `23.976`). `None` với giá trị Python không làm tròn được (vô cực, NaN).
fn fps_text(fps: f64) -> Option<String> {
    if !fps.is_finite() {
        return None;
    }
    let rounded = fps.round_ties_even();
    if (fps - rounded).abs() < 0.01 {
        Some(if rounded == 0.0 { "0".to_string() } else { format!("{rounded:.0}") })
    } else {
        Some(timecode::format_fps(Some(fps)))
    }
}

/// Phần tính toán của [`autofill`] trên hai file đã đọc. `None` ứng với việc Python bắt ngoại lệ và bỏ qua (ô giữ
/// nguyên): khoá FPS có giá trị không đổi được sang số, hoặc file không phải đối tượng JSON.
pub fn autofill_from(meta: &Value, content: &Value) -> Option<Autofill> {
    let (meta, content) = (meta.as_object()?, content.as_object()?);
    let mut fps = 30.0;
    for key in FPS_KEYS {
        if let Some(value) = content.get(key).or_else(|| meta.get(key)) {
            fps = pycompat::to_float(value)?;
            break;
        }
    }
    let fps = fps_text(fps)?;
    let is_df = content.get("is_drop_frame_timecode").is_some_and(pycompat::truthy);
    Some(Autofill { fps, df_ndf: if is_df { super::DF } else { super::NDF } })
}

/// Đọc hai file của project trong `folder` rồi tự điền FPS và DF/NDF (như `browse_path` của bản Python); mọi lỗi
/// (thiếu file, JSON hỏng) là `None`, người dùng vẫn tự điền được.
pub fn autofill(folder: &str) -> Option<Autofill> {
    let meta = load_json(folder, META_FILE).ok()?;
    let content = load_json(folder, CONTENT_FILE).ok()?;
    autofill_from(&meta, &content)
}

// ---------------------------------------------------------------------------------------------------------------
// Dựng nội dung gửi lên server
// ---------------------------------------------------------------------------------------------------------------

/// Tên gợi ý cho file XML kết quả, đọc từ `draft_meta_info.json` của project; `None` nếu không đọc được.
pub fn read_project_name(folder: &str) -> Option<String> {
    let meta = load_json(folder, META_FILE).ok()?;
    project_name(&meta).ok()
}

/// `meta.get("draft_name") or meta.get("projectName") or "CapCut_Converted"` rồi bỏ các ký tự Windows cấm trong tên file.
pub fn project_name(meta: &Value) -> Result<String, String> {
    let object = meta.as_object().ok_or_else(|| attribute_error(meta))?;
    let raw = [object.get("draft_name"), object.get("projectName")]
        .into_iter()
        .flatten()
        .find(|value| pycompat::truthy(value));
    match raw {
        None => Ok(DEFAULT_PROJECT_NAME.to_string()),
        Some(Value::String(name)) => Ok(clean_name(name)),
        Some(other) => Err(format!("expected string or bytes-like object, got '{}'", py_type_name(other))),
    }
}

/// `re.sub(r'[\\/*?:"<>|]', "", name)`.
pub fn clean_name(name: &str) -> String {
    name.chars().filter(|c| !matches!(c, '\\' | '/' | '*' | '?' | ':' | '"' | '<' | '>' | '|')).collect()
}

/// `AttributeError` của Python khi gọi `.get` trên một giá trị không phải `dict`.
fn attribute_error(value: &Value) -> String {
    format!("'{}' object has no attribute 'get'", py_type_name(value))
}

fn is_numeric(value: &Value) -> bool {
    matches!(value, Value::Number(_) | Value::Bool(_))
}

/// `materials.get("videos", []) + materials.get("audios", [])` rồi duyệt từng phần tử: hai danh sách thì nối lại; các
/// kiểu khác cho lỗi giống Python (`TypeError`, hoặc `AttributeError` ở phần tử đầu tiên khi nối hai chuỗi).
fn all_materials(materials: &Map<String, Value>) -> Result<Vec<&Value>, String> {
    static EMPTY_LIST: Value = Value::Array(Vec::new());
    let videos = materials.get("videos").unwrap_or(&EMPTY_LIST);
    let audios = materials.get("audios").unwrap_or(&EMPTY_LIST);
    match (videos, audios) {
        (Value::Array(a), Value::Array(b)) => Ok(a.iter().chain(b).collect()),
        (Value::Array(_), other) => Err(format!("can only concatenate list (not \"{}\") to list", py_type_name(other))),
        (Value::String(a), Value::String(b)) => {
            if a.is_empty() && b.is_empty() {
                Ok(Vec::new())
            } else {
                Err("'str' object has no attribute 'get'".to_string())
            }
        }
        (Value::String(_), other) => Err(format!("can only concatenate str (not \"{}\") to str", py_type_name(other))),
        (a, b) if is_numeric(a) && is_numeric(b) => {
            let sum_type = if py_type_name(a) == "float" || py_type_name(b) == "float" { "float" } else { "int" };
            Err(format!("'{sum_type}' object is not iterable"))
        }
        (a, b) => Err(format!("unsupported operand type(s) for +: '{}' and '{}'", py_type_name(a), py_type_name(b))),
    }
}

/// Khoá của `timecode_map` từ `id` của vật liệu: `json.dumps` đổi khoá không phải chuỗi thành chuỗi (`null`, `true`,
/// số); danh sách và đối tượng không dùng làm khoá dict được.
fn map_key(id: &Value) -> Result<String, String> {
    match id {
        Value::String(text) => Ok(text.clone()),
        Value::Array(_) | Value::Object(_) => Err(format!("unhashable type: '{}'", py_type_name(id))),
        other => Ok(pycompat::json_dumps(other)),
    }
}

/// Đường dẫn media của một vật liệu: giá trị chuỗi không rỗng (sau `strip`) đầu tiên trong [`PATH_KEYS`].
fn material_path(material: &Map<String, Value>) -> Option<String> {
    PATH_KEYS.iter().find_map(|key| match material.get(*key) {
        Some(Value::String(text)) if !pycompat::py_strip(text).is_empty() => Some(pycompat::py_strip(text).to_string()),
        _ => None,
    })
}

/// Hai cài đặt người dùng nhập, gửi nguyên văn (`cc_fps_var.get()`, `cc_df_ndf_var.get()`).
#[derive(Clone, Copy, Debug)]
pub struct Settings<'a> {
    pub fps: &'a str,
    pub df_ndf: &'a str,
}

/// Điều đọc được cho một vật liệu có đường dẫn media, để báo cho người dùng biết timecode và fps của từng clip từ đâu ra
/// (không gửi lên server: server chỉ nhận [`MediaMeta`] trong `timecode_map`).
#[derive(Clone, Debug, PartialEq)]
pub struct ClipReport {
    /// Tên file: phần sau dấu `\` hoặc `/` cuối của đường dẫn đã dùng để đọc.
    pub name: String,
    /// Đường dẫn đã dùng để đọc (`resolved_path` gửi lên server).
    pub path: String,
    /// Có file thật ở đường dẫn đó trên máy này không.
    pub exists: bool,
    /// Mục của `timecode_map` gửi lên server.
    pub meta: MediaMeta,
    /// Kết quả đọc metadata nhúng trong file; `None` nếu không phải đọc (không phải video, hoặc sidecar đã đủ).
    pub embedded: Option<Embedded>,
}

/// Kết quả chuẩn bị gửi một project CapCut.
#[derive(Clone, Debug, PartialEq)]
pub struct Prepared {
    /// `file_data`: `json.dumps({meta, content, timecode_map, settings})`.
    pub payload: String,
    /// Tên project đã làm sạch, dùng đặt tên file XML kết quả (`temp_proj_name`).
    pub project_name: String,
    /// Timecode và fps tìm được cho từng vật liệu có đường dẫn media, theo thứ tự trong project.
    pub clips: Vec<ClipReport>,
}

/// Hàm hỏi người dùng khi cần relink: `(tên file, đường dẫn gốc)` -> file đã chọn.
pub type Ask<'a> = &'a mut dyn FnMut(&str, &str) -> Option<String>;

/// Đọc project trong `folder`, quét mọi vật liệu để lấy timecode/fps rồi dựng `file_data` (nhánh `capcut_to_fcp7` của
/// `run_conversion`). `relink` bật việc tìm lại file media bị mất (hỏi qua `ask`); `memory` giữ câu trả lời của người
/// dùng cho các lần sau.
pub fn prepare(
    folder: &str,
    relink: bool,
    memory: &mut Relink,
    ask: Ask<'_>,
    settings: Settings<'_>,
) -> Result<Prepared, String> {
    let meta = load_json(folder, META_FILE)?;
    let content = load_json(folder, CONTENT_FILE)?;

    let project_name = project_name(&meta)?;

    let content_object = content.as_object().ok_or_else(|| attribute_error(&content))?;
    let empty = Value::Object(Map::new());
    let materials = content_object.get("materials").unwrap_or(&empty);
    let materials = materials.as_object().ok_or_else(|| attribute_error(materials))?;

    let mut timecode_map = Map::new();
    let mut clips = Vec::new();
    for material in all_materials(materials)? {
        let material = material.as_object().ok_or_else(|| attribute_error(material))?;
        // `m.get("id") or m.get("material_id")`: giá trị đầu tiên "đúng", không có thì giá trị của khoá thứ hai.
        let id = match material.get("id").filter(|value| pycompat::truthy(value)) {
            Some(id) => id.clone(),
            None => material.get("material_id").cloned().unwrap_or(Value::Null),
        };
        let Some(original) = material_path(material) else {
            continue;
        };
        let mut resolved = if relink { memory.find(&original, |name, path| ask(name, path)) } else { original.clone() };
        let exists = Path::new(&resolved).is_file();
        if !exists {
            resolved = original;
        }
        let info = timecode::resolve_media(&resolved);
        let meta = info.meta;
        timecode_map.insert(
            map_key(&id)?,
            json!({
                "tc": meta.tc,
                "fps": meta.fps,
                "resolved_path": resolved,
                "src_tc": meta.src_tc,
                "src_fps": meta.src_fps,
            }),
        );
        clips.push(ClipReport {
            name: pathutil::basename_nt(&resolved).to_string(),
            path: resolved,
            exists,
            meta,
            embedded: info.embedded,
        });
    }

    let payload = json!({
        "meta": meta,
        "content": content,
        "timecode_map": timecode_map,
        "settings": {"fps": settings.fps, "df_ndf": settings.df_ndf},
    });
    Ok(Prepared { payload: pycompat::json_dumps(&payload), project_name, clips })
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, fs};

    use super::*;

    fn folder_text(dir: &Path) -> String {
        dir.to_string_lossy().into_owned()
    }

    fn write_project(dir: &Path, meta: &Value, content: &Value) {
        fs::write(dir.join(META_FILE), meta.to_string()).unwrap();
        fs::write(dir.join(CONTENT_FILE), content.to_string()).unwrap();
    }

    const SETTINGS: Settings<'static> = Settings { fps: "25", df_ndf: "NDF" };

    fn never_ask(_: &str, _: &str) -> Option<String> {
        panic!("không được hỏi relink");
    }

    // ----- tự điền FPS và DF/NDF ---------------------------------------------------------------------------------

    fn auto(meta: Value, content: Value) -> Option<(String, &'static str)> {
        autofill_from(&meta, &content).map(|a| (a.fps, a.df_ndf))
    }

    #[test]
    fn autofill_defaults_to_30_ndf() {
        assert_eq!(auto(json!({}), json!({})), Some(("30".into(), "NDF")));
    }

    #[test]
    fn autofill_reads_fps_keys_in_order_and_content_before_meta() {
        assert_eq!(auto(json!({}), json!({"fps": 25})), Some(("25".into(), "NDF")));
        assert_eq!(auto(json!({}), json!({"frameRate": 29.97})), Some(("29.97".into(), "NDF")));
        // Cùng một khoá: content thắng meta.
        assert_eq!(auto(json!({"fps": 60}), json!({"fps": 24})), Some(("24".into(), "NDF")));
        // Khoá đứng trước (fps) thắng khoá đứng sau (frameRate), dù khoá sau nằm trong content.
        assert_eq!(auto(json!({"fps": 60}), json!({"frameRate": 24})), Some(("60".into(), "NDF")));
        assert_eq!(auto(json!({"timeline_fps": "24"}), json!({})), Some(("24".into(), "NDF")));
        assert_eq!(auto(json!({}), json!({"timelineFps": 23.976})), Some(("23.976".into(), "NDF")));
        assert_eq!(auto(json!({}), json!({"frame_rate": true})), Some(("1".into(), "NDF")));
    }

    #[test]
    fn autofill_formats_fps_like_python() {
        for (fps, expected) in [
            (24.0, "24"),
            (24.005, "24"),
            (29.99, "29.99"),
            (29.97, "29.97"),
            (59.94, "59.94"),
            (23.976023976, "23.976"),
            (2.5, "2.5"),
            (0.0, "0"),
            (-0.4, "-0.4"),
            (-0.001, "0"),
            (-25.0, "-25"),
            (1e20, "100000000000000000000"),
        ] {
            assert_eq!(auto(json!({}), json!({"fps": fps})).map(|a| a.0).as_deref(), Some(expected), "{fps}");
        }
    }

    #[test]
    fn autofill_drop_frame_follows_python_truthiness() {
        assert_eq!(auto(json!({}), json!({"is_drop_frame_timecode": true})).unwrap().1, "DF");
        assert_eq!(auto(json!({}), json!({"is_drop_frame_timecode": 1})).unwrap().1, "DF");
        assert_eq!(auto(json!({}), json!({"is_drop_frame_timecode": "false"})).unwrap().1, "DF");
        assert_eq!(auto(json!({}), json!({"is_drop_frame_timecode": 0})).unwrap().1, "NDF");
        assert_eq!(auto(json!({}), json!({"is_drop_frame_timecode": null})).unwrap().1, "NDF");
        // Chỉ `draft_content.json` nói về DF; meta bị bỏ qua.
        assert_eq!(auto(json!({"is_drop_frame_timecode": true}), json!({})).unwrap().1, "NDF");
    }

    #[test]
    fn autofill_gives_up_like_python_when_a_value_cannot_be_read() {
        assert_eq!(auto(json!({}), json!({"fps": null})), None);
        assert_eq!(auto(json!({}), json!({"fps": "abc"})), None);
        assert_eq!(auto(json!({}), json!({"fps": [24]})), None);
        assert_eq!(auto(json!({}), json!({"fps": "inf"})), None);
        assert_eq!(auto(json!([]), json!({})), None);
        assert_eq!(auto(json!({}), json!([])), None);
    }

    #[test]
    fn autofill_reads_both_files_of_a_folder() {
        let dir = tempfile::tempdir().unwrap();
        let folder = folder_text(dir.path());
        assert_eq!(autofill(&folder), None, "chưa có file nào");
        fs::write(dir.path().join(META_FILE), "{}").unwrap();
        assert_eq!(autofill(&folder), None, "thiếu draft_content.json");
        fs::write(dir.path().join(CONTENT_FILE), r#"{"fps": 50, "is_drop_frame_timecode": true}"#).unwrap();
        assert_eq!(autofill(&folder), Some(Autofill { fps: "50".into(), df_ndf: "DF" }));
        fs::write(dir.path().join(CONTENT_FILE), "không phải json").unwrap();
        assert_eq!(autofill(&folder), None);
    }

    // ----- tên project --------------------------------------------------------------------------------------------

    #[test]
    fn project_name_prefers_draft_name_then_project_name_then_default() {
        assert_eq!(project_name(&json!({"draft_name": "Phim A", "projectName": "B"})).unwrap(), "Phim A");
        assert_eq!(project_name(&json!({"draft_name": "", "projectName": "B"})).unwrap(), "B");
        assert_eq!(project_name(&json!({"draft_name": null})).unwrap(), "CapCut_Converted");
        assert_eq!(project_name(&json!({})).unwrap(), "CapCut_Converted");
        assert_eq!(project_name(&json!({"draft_name": 0, "projectName": false})).unwrap(), "CapCut_Converted");
    }

    #[test]
    fn project_name_drops_the_characters_windows_forbids() {
        assert_eq!(project_name(&json!({"draft_name": r#"a\b/c*d?e:f"g<h>i|j"#})).unwrap(), "abcdefghij");
        // Chỉ chín ký tự đó bị bỏ; dấu, khoảng trắng và dấu chấm giữ nguyên (không strip).
        assert_eq!(project_name(&json!({"draft_name": " Dự án 1. "})).unwrap(), " Dự án 1. ");
        assert_eq!(project_name(&json!({"draft_name": "???"})).unwrap(), "");
    }

    #[test]
    fn project_name_reports_python_errors_for_odd_types() {
        assert_eq!(
            project_name(&json!({"draft_name": 5})),
            Err("expected string or bytes-like object, got 'int'".to_string())
        );
        assert_eq!(
            project_name(&json!({"projectName": ["x"]})),
            Err("expected string or bytes-like object, got 'list'".to_string())
        );
        assert_eq!(project_name(&json!([])), Err("'list' object has no attribute 'get'".to_string()));
        assert_eq!(project_name(&json!(null)), Err("'NoneType' object has no attribute 'get'".to_string()));
    }

    // ----- gộp vật liệu -------------------------------------------------------------------------------------------

    fn materials_of(value: Value) -> Result<usize, String> {
        all_materials(value.as_object().unwrap()).map(|items| items.len())
    }

    #[test]
    fn video_and_audio_lists_are_concatenated() {
        assert_eq!(materials_of(json!({})), Ok(0));
        assert_eq!(materials_of(json!({"videos": [1, 2]})), Ok(2));
        assert_eq!(materials_of(json!({"audios": [1]})), Ok(1));
        assert_eq!(materials_of(json!({"videos": [1, 2], "audios": [3]})), Ok(3));
        assert_eq!(materials_of(json!({"texts": [1]})), Ok(0), "chỉ videos và audios được quét");
    }

    #[test]
    fn odd_material_containers_report_the_python_type_error() {
        let cases = [
            (json!({"videos": [], "audios": "x"}), "can only concatenate list (not \"str\") to list"),
            (json!({"videos": [], "audios": null}), "can only concatenate list (not \"NoneType\") to list"),
            (json!({"videos": "a"}), "can only concatenate str (not \"list\") to str"),
            (json!({"videos": "a", "audios": "b"}), "'str' object has no attribute 'get'"),
            (json!({"videos": 5, "audios": 6}), "'int' object is not iterable"),
            (json!({"videos": 1.5, "audios": true}), "'float' object is not iterable"),
            (json!({"videos": {}, "audios": {}}), "unsupported operand type(s) for +: 'dict' and 'dict'"),
            (json!({"videos": null}), "unsupported operand type(s) for +: 'NoneType' and 'list'"),
            (json!({"videos": 5}), "unsupported operand type(s) for +: 'int' and 'list'"),
            (json!({"videos": {}}), "unsupported operand type(s) for +: 'dict' and 'list'"),
        ];
        for (materials, message) in cases {
            assert_eq!(materials_of(materials.clone()), Err(message.to_string()), "{materials}");
        }
        // Hai chuỗi rỗng nối lại vẫn là chuỗi rỗng: không có phần tử nào để duyệt.
        assert_eq!(materials_of(json!({"videos": "", "audios": ""})), Ok(0));
    }

    // ----- dựng nội dung gửi --------------------------------------------------------------------------------------

    /// Một thư mục project có hai vật liệu video (một file thật kèm sidecar Sony, một file mất) và một audio.
    struct Fixture {
        _dir: tempfile::TempDir,
        media: std::path::PathBuf,
    }

    fn fixture() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let media = dir.path().join("C0001.MP4");
        fs::write(&media, "x").unwrap();
        fs::write(
            dir.path().join("C0001M01.XML"),
            r#"<?xml version="1.0"?><NonRealTimeMeta xmlns="urn:schemas-professionalDisc:nonRealTimeMeta:ver.2.00">
                 <LtcChangeTable tcFps="25"><LtcChange frameCount="0" value="00000100" status="increment"/></LtcChangeTable>
                 <VideoFormat><VideoFrame formatFps="25p"/></VideoFormat></NonRealTimeMeta>"#,
        )
        .unwrap();
        Fixture { _dir: dir, media }
    }

    fn project_dir() -> (tempfile::TempDir, String) {
        let dir = tempfile::tempdir().unwrap();
        let folder = folder_text(dir.path());
        (dir, folder)
    }

    #[test]
    fn the_payload_carries_project_timecodes_and_settings_in_python_order() {
        let fx = fixture();
        let media = folder_text(&fx.media);
        let (project, folder) = project_dir();
        let meta = json!({"draft_name": "Phim: \"Đầu\"", "id": 7});
        let content = json!({
            "fps": 25.0,
            "materials": {
                "videos": [{"id": "v1", "path": media}, {"id": "v2", "type": "photo"}],
                "audios": [{"material_id": "a1", "media_path": "  ", "file_path": " /không/có/a.wav "}],
            }
        });
        write_project(project.path(), &meta, &content);

        let mut memory = Relink::new();
        let prepared = prepare(&folder, false, &mut memory, &mut never_ask, SETTINGS).unwrap();
        assert_eq!(prepared.project_name, "Phim Đầu");

        let payload: Value = serde_json::from_str(&prepared.payload).unwrap();
        let keys: Vec<_> = payload.as_object().unwrap().keys().cloned().collect();
        assert_eq!(keys, ["meta", "content", "timecode_map", "settings"]);
        assert_eq!(payload["meta"], meta);
        assert_eq!(payload["content"], content);
        assert_eq!(payload["settings"], json!({"fps": "25", "df_ndf": "NDF"}));

        let map = payload["timecode_map"].as_object().unwrap();
        assert_eq!(map.keys().collect::<Vec<_>>(), ["v1", "a1"], "vật liệu không có đường dẫn bị bỏ qua");
        assert_eq!(
            map["v1"],
            json!({"tc": "00:01:00:00", "fps": "25", "resolved_path": media, "src_tc": "sidecar", "src_fps": "sidecar"})
        );
        // File audio không có trên đĩa: đường dẫn gốc (đã strip) vẫn gửi; audio không có timecode; fps không rõ.
        assert_eq!(
            map["a1"],
            json!({"tc": "", "fps": "0", "resolved_path": "/không/có/a.wav", "src_tc": "skip", "src_fps": "unknown"})
        );
    }

    #[test]
    fn the_payload_text_is_python_json_dumps() {
        let (project, folder) = project_dir();
        write_project(project.path(), &json!({"draft_name": "Đầu"}), &json!({"materials": {"videos": []}}));
        let mut memory = Relink::new();
        let prepared = prepare(&folder, false, &mut memory, &mut never_ask, SETTINGS).unwrap();
        // `json.dumps`: dấu ", " và ": ", ký tự ngoài ASCII được thoát.
        assert_eq!(
            prepared.payload,
            r#"{"meta": {"draft_name": "\u0110\u1ea7u"}, "content": {"materials": {"videos": []}}, "timecode_map": {}, "settings": {"fps": "25", "df_ndf": "NDF"}}"#
        );
    }

    #[test]
    fn the_settings_are_sent_exactly_as_typed() {
        let (project, folder) = project_dir();
        write_project(project.path(), &json!({}), &json!({}));
        let mut memory = Relink::new();
        let settings = Settings { fps: " 29.97 ", df_ndf: "DF" };
        let prepared = prepare(&folder, false, &mut memory, &mut never_ask, settings).unwrap();
        let payload: Value = serde_json::from_str(&prepared.payload).unwrap();
        assert_eq!(payload["settings"], json!({"fps": " 29.97 ", "df_ndf": "DF"}));
        assert_eq!(prepared.project_name, "CapCut_Converted");
    }

    #[test]
    fn material_ids_become_json_object_keys_like_python() {
        let fx = fixture();
        let media = folder_text(&fx.media);
        let (project, folder) = project_dir();
        let content = json!({"materials": {"videos": [
            {"id": 5, "path": media},
            {"id": "", "material_id": "m2", "path": media},
            {"id": 0, "material_id": 0, "path": media},
            {"path": media},
            {"id": true, "path": media},
            {"id": "dup", "path": media},
            {"id": "dup", "material_id": "x", "path": media, "extra": 1},
        ]}});
        write_project(project.path(), &json!({}), &content);
        let mut memory = Relink::new();
        let prepared = prepare(&folder, false, &mut memory, &mut never_ask, SETTINGS).unwrap();
        let payload: Value = serde_json::from_str(&prepared.payload).unwrap();
        let keys: Vec<_> = payload["timecode_map"].as_object().unwrap().keys().cloned().collect();
        // 5 -> "5"; "" rồi "m2"; 0 và 0 -> "0"; thiếu cả hai -> "null"; true -> "true"; trùng khoá gộp lại một mục.
        assert_eq!(keys, ["5", "m2", "0", "null", "true", "dup"]);
    }

    #[test]
    fn an_unhashable_material_id_is_an_error_after_the_media_was_resolved() {
        let (project, folder) = project_dir();
        let content = json!({"materials": {"videos": [{"id": ["a"], "path": "/khong/co.mp4"}]}});
        write_project(project.path(), &json!({}), &content);
        let mut memory = Relink::new();
        let err = prepare(&folder, false, &mut memory, &mut never_ask, SETTINGS).unwrap_err();
        assert_eq!(err, "unhashable type: 'list'");
        // Không có đường dẫn thì không có mục nào để gắn khoá: không lỗi.
        let content = json!({"materials": {"videos": [{"id": ["a"]}]}});
        write_project(project.path(), &json!({}), &content);
        assert!(prepare(&folder, false, &mut memory, &mut never_ask, SETTINGS).is_ok());
    }

    #[test]
    fn missing_media_is_relinked_by_asking_and_the_answer_is_reused() {
        let fx = fixture();
        let found = folder_text(&fx.media);
        let (project, folder) = project_dir();
        let content = json!({"materials": {
            "videos": [{"id": "v1", "path": "C:/Gone/C0001.MP4"}, {"id": "v2", "path": "C:/Gone/C0001.MP4"}],
        }});
        write_project(project.path(), &json!({}), &content);

        let asked = RefCell::new(Vec::new());
        let mut ask = |name: &str, path: &str| {
            asked.borrow_mut().push((name.to_string(), path.to_string()));
            Some(found.clone())
        };
        let mut memory = Relink::new();
        let prepared = prepare(&folder, true, &mut memory, &mut ask, SETTINGS).unwrap();
        assert_eq!(*asked.borrow(), [("C0001.MP4".to_string(), "C:/Gone/C0001.MP4".to_string())], "chỉ hỏi một lần");

        let payload: Value = serde_json::from_str(&prepared.payload).unwrap();
        for id in ["v1", "v2"] {
            let entry = &payload["timecode_map"][id];
            assert_eq!(entry["resolved_path"], json!(found), "{id}");
            // File đã relink có sidecar cạnh nó nên đọc được timecode.
            assert_eq!((entry["tc"].as_str(), entry["src_tc"].as_str()), (Some("00:01:00:00"), Some("sidecar")));
        }
    }

    #[test]
    fn with_relink_off_nothing_is_asked_and_the_original_path_is_sent() {
        let (project, folder) = project_dir();
        let content = json!({"materials": {"videos": [{"id": "v1", "path": "C:/Gone/clip.mov"}]}});
        write_project(project.path(), &json!({}), &content);
        let mut memory = Relink::new();
        let prepared = prepare(&folder, false, &mut memory, &mut never_ask, SETTINGS).unwrap();
        let payload: Value = serde_json::from_str(&prepared.payload).unwrap();
        // File không có trên máy này: timecode mặc định, fps không biết.
        assert_eq!(
            payload["timecode_map"]["v1"],
            json!({"tc": "01:00:00:00", "fps": "0", "resolved_path": "C:/Gone/clip.mov",
                   "src_tc": "default", "src_fps": "unknown"})
        );
    }

    #[test]
    fn a_timecode_found_inside_the_video_is_sent_with_its_source() {
        // Không có sidecar: timecode và fps lấy từ tài liệu `NonRealTimeMeta` nằm cuối file MP4, nhãn nguồn của bản web.
        let media_dir = tempfile::tempdir().unwrap();
        let media = media_dir.path().join("C0007.MP4");
        let doc = r#"<NonRealTimeMeta><LtcChangeTable tcFps="25"><LtcChange value="12302512" status="increment"/></LtcChangeTable></NonRealTimeMeta>"#;
        fs::write(&media, [b"\0\0\0\x08free".as_slice(), doc.as_bytes()].concat()).unwrap();
        let media = folder_text(&media);

        let (project, folder) = project_dir();
        let content = json!({"materials": {"videos": [{"id": "v1", "path": media}]}});
        write_project(project.path(), &json!({}), &content);
        let mut memory = Relink::new();
        let prepared = prepare(&folder, false, &mut memory, &mut never_ask, SETTINGS).unwrap();
        let payload: Value = serde_json::from_str(&prepared.payload).unwrap();
        assert_eq!(
            payload["timecode_map"]["v1"],
            json!({"tc": "12:25:30:12", "fps": "25", "resolved_path": media,
                   "src_tc": "sony_metadata_extractor", "src_fps": "sony_metadata_extractor"})
        );
    }

    #[test]
    fn a_declined_relink_falls_back_to_the_original_path() {
        let (project, folder) = project_dir();
        let content = json!({"materials": {"videos": [{"id": "v1", "path": "C:/Gone/clip.mov"}]}});
        write_project(project.path(), &json!({}), &content);
        let mut memory = Relink::new();
        let mut decline = |_: &str, _: &str| None;
        let prepared = prepare(&folder, true, &mut memory, &mut decline, SETTINGS).unwrap();
        let payload: Value = serde_json::from_str(&prepared.payload).unwrap();
        assert_eq!(payload["timecode_map"]["v1"]["resolved_path"], "C:/Gone/clip.mov");
    }

    #[test]
    fn the_first_usable_path_key_wins() {
        let fx = fixture();
        let media = folder_text(&fx.media);
        let (project, folder) = project_dir();
        let content = json!({"materials": {"videos": [
            {"id": "v1", "path": 5, "media_path": "", "file_path": media, "local_path": "C:/other.mp4"},
        ]}});
        write_project(project.path(), &json!({}), &content);
        let mut memory = Relink::new();
        let prepared = prepare(&folder, false, &mut memory, &mut never_ask, SETTINGS).unwrap();
        let payload: Value = serde_json::from_str(&prepared.payload).unwrap();
        assert_eq!(payload["timecode_map"]["v1"]["resolved_path"], json!(media));
    }

    #[test]
    fn malformed_projects_fail_with_python_style_messages_before_anything_is_sent() {
        let (project, folder) = project_dir();
        let mut memory = Relink::new();
        let run = |memory: &mut Relink| prepare(&folder, false, memory, &mut never_ask, SETTINGS);

        let err = run(&mut memory).unwrap_err();
        assert!(err.starts_with("[Errno 2] No such file or directory: "), "{err}");
        assert!(err.contains("draft_meta_info.json"), "{err}");

        fs::write(project.path().join(META_FILE), "{}").unwrap();
        let err = run(&mut memory).unwrap_err();
        assert!(err.contains("draft_content.json"), "{err}");

        fs::write(project.path().join(CONTENT_FILE), "[]").unwrap();
        assert_eq!(run(&mut memory), Err("'list' object has no attribute 'get'".to_string()));

        fs::write(project.path().join(CONTENT_FILE), r#"{"materials": null}"#).unwrap();
        assert_eq!(run(&mut memory), Err("'NoneType' object has no attribute 'get'".to_string()));

        fs::write(project.path().join(CONTENT_FILE), r#"{"materials": {"videos": ["x.mp4"]}}"#).unwrap();
        assert_eq!(run(&mut memory), Err("'str' object has no attribute 'get'".to_string()));

        fs::write(project.path().join(CONTENT_FILE), "{ hỏng").unwrap();
        assert!(run(&mut memory).is_err());

        fs::write(project.path().join(CONTENT_FILE), [0xff, 0xfe, b'{']).unwrap();
        let err = run(&mut memory).unwrap_err();
        assert!(err.starts_with("'utf-8' codec can't decode byte 0xff in position 0"), "{err}");

        fs::write(project.path().join(META_FILE), "[1]").unwrap();
        fs::write(project.path().join(CONTENT_FILE), "{}").unwrap();
        assert_eq!(run(&mut memory), Err("'list' object has no attribute 'get'".to_string()));
    }

    // ----- báo cáo từng clip (cho log của ứng dụng, không gửi lên server) ----------------------------------------------

    #[test]
    fn the_report_lists_each_material_with_a_path_and_what_was_found_for_it() {
        let fx = fixture();
        let sidecar_clip = folder_text(&fx.media);
        // Clip có metadata nhúng, clip không có gì, file mất (đường dẫn kiểu Windows), audio.
        let files = tempfile::tempdir().unwrap();
        let doc = r#"<NonRealTimeMeta><LtcChangeTable tcFps="25"><LtcChange value="12302512" status="increment"/></LtcChangeTable></NonRealTimeMeta>"#;
        let embedded = files.path().join("C0007.MP4");
        fs::write(&embedded, [b"\0\0\0\x08free".as_slice(), doc.as_bytes()].concat()).unwrap();
        let plain = files.path().join("C0008.MOV");
        fs::write(&plain, "không có tài liệu").unwrap();
        let (embedded, plain) = (folder_text(&embedded), folder_text(&plain));

        let (project, folder) = project_dir();
        let content = json!({"materials": {
            "videos": [
                {"id": "v1", "path": sidecar_clip},
                {"id": "v2", "path": embedded},
                {"id": "v3", "path": plain},
                {"id": "v4", "path": "C:\\Gone\\C0009.MP4"},
                {"id": "v5", "type": "photo"},
            ],
            "audios": [{"id": "a1", "path": "/không/có/voice.wav"}],
        }});
        write_project(project.path(), &json!({}), &content);
        let mut memory = Relink::new();
        let prepared = prepare(&folder, false, &mut memory, &mut never_ask, SETTINGS).unwrap();

        let names: Vec<&str> = prepared.clips.iter().map(|clip| clip.name.as_str()).collect();
        assert_eq!(names, ["C0001.MP4", "C0007.MP4", "C0008.MOV", "C0009.MP4", "voice.wav"]);
        let found = |tc: &str, fps: f64| {
            Some(Embedded::Found(super::super::sony_meta::SonyMeta { tc: Some(tc.to_string()), fps: Some(fps) }))
        };
        let [first, second, third, fourth, audio] = &prepared.clips[..] else { panic!("{:?}", prepared.clips) };
        // Sidecar đủ cả hai giá trị: file không phải đọc.
        assert_eq!((first.path.as_str(), first.exists, &first.embedded), (sidecar_clip.as_str(), true, &None));
        assert_eq!(first.meta.src_tc, "sidecar");
        // Metadata nhúng.
        assert_eq!((second.path.as_str(), second.exists), (embedded.as_str(), true));
        assert_eq!((second.meta.tc.as_str(), second.meta.src_tc), ("12:25:30:12", "sony_metadata_extractor"));
        assert_eq!(second.embedded, found("12:25:30:12", 25.0));
        // File có thật nhưng không có metadata của Sony.
        assert_eq!((third.exists, third.meta.src_tc, &third.embedded), (true, "default", &Some(Embedded::NoMetadata)));
        // File mất: đường dẫn gốc giữ nguyên, tên lấy sau dấu `\`, file không mở được.
        assert_eq!(
            (fourth.path.as_str(), fourth.exists, fourth.meta.src_tc),
            ("C:\\Gone\\C0009.MP4", false, "default")
        );
        assert!(
            matches!(&fourth.embedded, Some(Embedded::Unreadable(why)) if !why.is_empty()),
            "{:?}",
            fourth.embedded
        );
        // Audio: không phải video nên không đọc.
        assert_eq!((audio.exists, audio.meta.src_tc, &audio.embedded), (false, "skip", &None));

        // Báo cáo và bảng gửi server cùng một nguồn: mọi giá trị trùng nhau.
        let payload: Value = serde_json::from_str(&prepared.payload).unwrap();
        for (id, clip) in [("v1", first), ("v2", second), ("v3", third), ("v4", fourth), ("a1", audio)] {
            let entry = &payload["timecode_map"][id];
            let sent = (entry["tc"].as_str(), entry["fps"].as_str(), entry["resolved_path"].as_str());
            assert_eq!(
                sent,
                (Some(clip.meta.tc.as_str()), Some(clip.meta.fps.as_str()), Some(clip.path.as_str())),
                "{id}"
            );
            assert_eq!(
                (entry["src_tc"].as_str(), entry["src_fps"].as_str()),
                (Some(clip.meta.src_tc), Some(clip.meta.src_fps))
            );
        }
    }

    #[test]
    fn a_relinked_clip_is_reported_at_its_new_path() {
        let fx = fixture();
        let media = folder_text(&fx.media);
        let (project, folder) = project_dir();
        let content = json!({"materials": {"videos": [{"id": "v1", "path": "C:/Old/C0001.MP4"}]}});
        write_project(project.path(), &json!({}), &content);
        let mut memory = Relink::new();
        let mut pick = |_: &str, _: &str| Some(media.clone());
        let prepared = prepare(&folder, true, &mut memory, &mut pick, SETTINGS).unwrap();
        let [clip] = &prepared.clips[..] else { panic!("{:?}", prepared.clips) };
        assert_eq!((clip.path.as_str(), clip.exists, clip.name.as_str()), (media.as_str(), true, "C0001.MP4"));
        assert_eq!(clip.meta.src_tc, "sidecar");
    }

    /// Đoạn clip thật của Sony ILCE-7C (C6410.MP4, timecode đầu 04:37:55:10 ở 25 fps) và file sidecar `C6410M01.XML` của nó;
    /// xem `sony_meta` về cách đoạn clip được cắt từ file gốc.
    const REAL_CLIP: &[u8] = include_bytes!("../../../tests/data/ilce7c_trimmed.mp4");
    const REAL_SIDECAR: &[u8] = include_bytes!("../../../tests/data/C6410M01.XML");

    #[test]
    fn a_real_sony_clip_is_sent_with_the_same_values_with_and_without_its_sidecar() {
        // Cùng một clip thật: một bản có file XML cạnh nó, một bản đứng một mình (không có sidecar).
        let media = tempfile::tempdir().unwrap();
        let (with, alone) = (media.path().join("with"), media.path().join("alone"));
        fs::create_dir(&with).unwrap();
        fs::create_dir(&alone).unwrap();
        fs::write(with.join("C6410.MP4"), REAL_CLIP).unwrap();
        fs::write(with.join("C6410M01.XML"), REAL_SIDECAR).unwrap();
        fs::write(alone.join("C6410.MP4"), REAL_CLIP).unwrap();
        let (with, alone) = (folder_text(&with.join("C6410.MP4")), folder_text(&alone.join("C6410.MP4")));

        let (project, folder) = project_dir();
        let content = json!({"materials": {"videos": [{"id": "with", "path": with}, {"id": "alone", "path": alone}]}});
        write_project(project.path(), &json!({}), &content);
        let mut memory = Relink::new();
        let prepared = prepare(&folder, false, &mut memory, &mut never_ask, SETTINGS).unwrap();
        let payload: Value = serde_json::from_str(&prepared.payload).unwrap();
        let map = &payload["timecode_map"];

        assert_eq!(
            map["with"],
            json!({"tc": "04:37:55:10", "fps": "25", "resolved_path": with, "src_tc": "sidecar", "src_fps": "sidecar"})
        );
        assert_eq!(
            map["alone"],
            json!({"tc": "04:37:55:10", "fps": "25", "resolved_path": alone,
                   "src_tc": "sony_metadata_extractor", "src_fps": "sony_metadata_extractor"})
        );
    }
}
