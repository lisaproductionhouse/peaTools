//! File cấu hình cục bộ `peamark_config.json`.
//!
//! Cùng các khoá và cách mã hoá với bản Python (`user`, `token`, `lang`, `theme`, `min_to_tray`), nên đọc được file cũ.
//! Khác biệt có chủ ý: bản Python ghi file này theo thư mục làm việc hiện tại (khi chạy từ Registry Run thì đó là
//! thư mục lạ, thường không ghi được), còn bản Rust lưu ở `%APPDATA%\PeaMark\`, và nếu chưa có thì đọc thử file cũ nằm
//! cạnh file .exe để người dùng không phải đăng nhập lại.
//!
//! `min_to_tray` ("Thu nhỏ xuống Traybar khi bấm tắt") mặc định TẮT: bấm X là thoát hẳn. Mặc định chỉ áp dụng khi chưa có
//! file hay file không có khoá này; file đã lưu thì giữ nguyên lựa chọn đã ghi, dù bật hay tắt.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use serde_json::{Map, Value, ser::PrettyFormatter};

use crate::{codec, consts::CONFIG_FILE_NAME, lang::Lang};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Theme {
    #[default]
    Dark,
    Light,
}

impl Theme {
    pub fn code(self) -> &'static str {
        match self {
            Theme::Dark => "dark",
            Theme::Light => "light",
        }
    }

    pub fn from_code(s: &str) -> Theme {
        if s == "light" { Theme::Light } else { Theme::Dark }
    }

    pub fn toggled(self) -> Theme {
        match self {
            Theme::Dark => Theme::Light,
            Theme::Light => Theme::Dark,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LocalConfig {
    /// Email đã ghi nhớ (rỗng nếu người dùng không tick "Ghi nhớ").
    pub user: String,
    /// JWT đã ghi nhớ. Chỉ được ghi ra đĩa khi `user` không rỗng.
    pub token: String,
    pub lang: Lang,
    pub theme: Theme,
    /// Bấm X thì ẩn xuống khay thay vì thoát. Mặc định tắt.
    pub min_to_tray: bool,
}

impl Default for LocalConfig {
    fn default() -> Self {
        LocalConfig {
            user: String::new(),
            token: String::new(),
            lang: Lang::Vi,
            theme: Theme::Dark,
            min_to_tray: false,
        }
    }
}

/// `%APPDATA%\PeaMark\peamark_config.json` (Linux/macOS dùng thư mục config tương ứng, phục vụ test).
pub fn default_config_path() -> PathBuf {
    dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("PeaMark").join(CONFIG_FILE_NAME)
}

/// File cấu hình cũ của bản Python: nằm cạnh file .exe.
pub fn legacy_config_path() -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.parent()?.join(CONFIG_FILE_NAME))
}

fn read_object(path: &Path) -> Option<Map<String, Value>> {
    let text = fs::read_to_string(path).ok()?;
    match serde_json::from_str::<Value>(&text).ok()? {
        Value::Object(map) => Some(map),
        _ => None,
    }
}

impl LocalConfig {
    /// Đọc config; lỗi hay thiếu thì dùng mặc định (như `check_local_license` bọc try/except).
    pub fn load(path: &Path) -> LocalConfig {
        let mut cfg = LocalConfig::default();
        let Some(map) = read_object(path) else {
            return cfg;
        };
        if let Some(Value::String(s)) = map.get("user") {
            cfg.user = codec::decode_data(s);
        }
        if let Some(Value::String(s)) = map.get("token") {
            cfg.token = codec::decode_data(s);
        }
        if let Some(Value::String(s)) = map.get("lang") {
            cfg.lang = Lang::from_code(s);
        }
        if let Some(Value::String(s)) = map.get("theme") {
            cfg.theme = Theme::from_code(s);
        }
        if let Some(Value::Bool(b)) = map.get("min_to_tray") {
            cfg.min_to_tray = *b;
        }
        cfg
    }

    /// Đọc `path`; nếu chưa có thì thử file cũ của bản Python (nếu có).
    pub fn load_with_legacy(path: &Path, legacy: Option<&Path>) -> LocalConfig {
        if path.exists() {
            return LocalConfig::load(path);
        }
        match legacy {
            Some(old) if old.exists() => LocalConfig::load(old),
            _ => LocalConfig::default(),
        }
    }

    /// Ghi config (`save_license`): gộp vào các khoá sẵn có để không làm mất khoá lạ; token chỉ ghi khi có `user`.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let encode = |s: &str| {
            codec::encode_data(s).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "không mã hoá được dữ liệu"))
        };
        let user = if self.user.is_empty() { String::new() } else { encode(&self.user)? };
        let token = if !self.user.is_empty() && !self.token.is_empty() { encode(&self.token)? } else { String::new() };

        let mut map = read_object(path).unwrap_or_default();
        map.insert("user".into(), Value::String(user));
        map.insert("token".into(), Value::String(token));
        map.insert("lang".into(), Value::String(self.lang.code().into()));
        map.insert("theme".into(), Value::String(self.theme.code().into()));
        map.insert("min_to_tray".into(), Value::Bool(self.min_to_tray));

        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        // json.dump(indent=4)
        let mut buf = Vec::new();
        {
            use serde::Serialize;
            let fmt = PrettyFormatter::with_indent(b"    ");
            let mut ser = serde_json::Serializer::with_formatter(&mut buf, fmt);
            Value::Object(map).serialize(&mut ser).map_err(io::Error::other)?;
        }
        // Ghi qua file tạm rồi đổi tên để không bao giờ để lại file cấu hình dở dang.
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, &buf)?;
        fs::rename(&tmp, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("peamark-test-{}-{}", std::process::id(), name));
        let _ = fs::remove_dir_all(&dir);
        dir.join(CONFIG_FILE_NAME)
    }

    #[test]
    fn missing_file_gives_defaults() {
        let cfg = LocalConfig::load(&temp_path("missing"));
        assert_eq!(cfg, LocalConfig::default());
        assert!(!cfg.min_to_tray, "Traybar mặc định tắt");
        assert_eq!(cfg.theme, Theme::Dark);
        assert_eq!(cfg.lang, Lang::Vi);
    }

    #[test]
    fn round_trip_and_keep_unknown_keys() {
        let path = temp_path("roundtrip");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, r#"{"khoa_la": 42, "lang": "VI"}"#).unwrap();

        let cfg = LocalConfig {
            user: "user@example.com".into(),
            token: "tok.en-123".into(),
            lang: Lang::Cn,
            theme: Theme::Light,
            min_to_tray: true,
        };
        cfg.save(&path).unwrap();
        assert_eq!(LocalConfig::load(&path), cfg);

        let raw: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(raw["khoa_la"], 42);
        // user/token đúng định dạng của bản Python
        assert_eq!(raw["user"], "ORoWExMRDQUEHzM2SwAdCA==");
        assert_eq!(raw["lang"], "CN");
        assert_eq!(raw["theme"], "light");
        assert_eq!(raw["min_to_tray"], true);
    }

    /// "Thu nhỏ xuống Traybar khi bấm tắt" mặc định TẮT: chưa có file, file hỏng, file không có khoá hay khoá sai kiểu đều ra
    /// tắt. Lựa chọn đã lưu thì giữ nguyên (cả bật lẫn tắt), nên người đã bật từ các bản trước không bị đổi.
    #[test]
    fn the_tray_option_starts_off_but_a_saved_choice_is_kept() {
        assert!(!LocalConfig::default().min_to_tray);
        assert!(!LocalConfig::load(&temp_path("tray-none")).min_to_tray, "chưa có file");

        let path = temp_path("tray-keys");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        for (content, want, what) in [
            (r#"{"lang": "EN"}"#, false, "file không có khoá min_to_tray"),
            ("không phải JSON", false, "file hỏng"),
            (r#"{"min_to_tray": "true"}"#, false, "khoá sai kiểu"),
            (r#"{"min_to_tray": true}"#, true, "đã lưu bật"),
            (r#"{"min_to_tray": false}"#, false, "đã lưu tắt"),
        ] {
            fs::write(&path, content).unwrap();
            assert_eq!(LocalConfig::load(&path).min_to_tray, want, "{what}");
        }
        // File cũ của bản Python cạnh file .exe cũng theo đúng quy tắc đó.
        let legacy = temp_path("tray-legacy");
        fs::create_dir_all(legacy.parent().unwrap()).unwrap();
        fs::write(&legacy, r#"{"min_to_tray": true}"#).unwrap();
        let missing = temp_path("tray-legacy-new");
        assert!(LocalConfig::load_with_legacy(&missing, Some(&legacy)).min_to_tray);
        assert!(!LocalConfig::load_with_legacy(&missing, None).min_to_tray);
    }

    #[test]
    fn token_is_not_written_without_user() {
        let path = temp_path("notoken");
        let cfg = LocalConfig { user: String::new(), token: "secret".into(), ..LocalConfig::default() };
        cfg.save(&path).unwrap();
        let loaded = LocalConfig::load(&path);
        assert_eq!(loaded.token, "");
        assert_eq!(loaded.user, "");
        let text = fs::read_to_string(&path).unwrap();
        assert!(!text.contains(&codec::encode_data("secret").unwrap()));
    }

    #[test]
    fn reads_file_written_by_python() {
        // Nội dung do save_license() của bản Python tạo ra.
        let path = temp_path("python");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            &path,
            r#"{
    "user": "ORoWExMRDQUEHzM2SwAdCA==",
    "token": "LQ==",
    "lang": "EN",
    "theme": "light",
    "min_to_tray": false
}"#,
        )
        .unwrap();
        let cfg = LocalConfig::load(&path);
        assert_eq!(cfg.user, "user@example.com");
        assert_eq!(cfg.token, "a");
        assert_eq!(cfg.lang, Lang::En);
        assert_eq!(cfg.theme, Theme::Light);
        assert!(!cfg.min_to_tray);
    }

    #[test]
    fn legacy_file_is_used_only_when_new_one_is_missing() {
        let new_path = temp_path("legacy-new");
        let old_path = temp_path("legacy-old");
        fs::create_dir_all(old_path.parent().unwrap()).unwrap();
        fs::write(&old_path, r#"{"lang": "CN"}"#).unwrap();
        assert_eq!(LocalConfig::load_with_legacy(&new_path, Some(&old_path)).lang, Lang::Cn);

        fs::create_dir_all(new_path.parent().unwrap()).unwrap();
        fs::write(&new_path, r#"{"lang": "EN"}"#).unwrap();
        assert_eq!(LocalConfig::load_with_legacy(&new_path, Some(&old_path)).lang, Lang::En);
    }
}
