//! Trạng thái phiên làm việc và các quy tắc nghiệp vụ gắn với nó.
//!
//! Tương ứng các thuộc tính và phương thức của `PeaMarkApp` bên Python: `check_local_license`, `save_license`,
//! `do_login_inline`, `do_logout`, `_apply_account_result`, `_apply_deduction_result`, `check_login_and_redirect`
//! và phần xử lý `app_config.json` của `sync_app_data`.
//!
//! `Session` KHÔNG gọi mạng (xem `service`). Kết quả từ server được đưa vào qua các hàm `finish_login`,
//! `apply_balance_sync`, `apply_deduction`, `apply_app_config`, nên mọi quy tắc đều kiểm thử được mà không cần máy chủ.

use std::{collections::BTreeMap, path::PathBuf};

use chrono::{NaiveDate, NaiveDateTime};
use serde_json::Value;

use crate::{
    config::{LocalConfig, Theme},
    consts::{APP_VERSION, DEFAULT_COSTS, WEB_LINK},
    i18n::Lang,
    models::{Notification, parse_notifications},
    pycompat, version,
};

// ---------------------------------------------------------------------------------------------------------------
// Giá tool
// ---------------------------------------------------------------------------------------------------------------

/// `tool_costs` và `tool_costs_mode` của bản Python. Khoá lạ từ server cũng được giữ lại (như `dict.update`).
#[derive(Clone, Debug, PartialEq)]
pub struct Costs {
    costs: BTreeMap<String, f64>,
    modes: BTreeMap<String, String>,
}

impl Default for Costs {
    fn default() -> Self {
        Costs {
            costs: DEFAULT_COSTS.iter().map(|(k, v)| (k.to_string(), *v)).collect(),
            modes: DEFAULT_COSTS.iter().map(|(k, _)| (k.to_string(), "mixed".to_string())).collect(),
        }
    }
}

/// `dict.update(x)` của Python chỉ nhận object (hoặc danh sách cặp). JSON `[]` là no-op: PHP `json_encode` của mảng
/// rỗng ra `[]` chứ không phải `{}`, nên trường hợp này có thật.
fn is_dict_like(v: &Value) -> bool {
    match v {
        Value::Object(_) => true,
        Value::Array(a) => a.is_empty(),
        _ => false,
    }
}

impl Costs {
    /// `self.tool_costs.get(key, 0)`.
    pub fn cost(&self, key: &str) -> f64 {
        self.costs.get(key).copied().unwrap_or(0.0)
    }

    /// `self.tool_costs_mode.get(key, "mixed")`: "mixed" (Gold hoặc Xu) hay "gold" (chỉ Gold).
    pub fn mode(&self, key: &str) -> &str {
        self.modes.get(key).map(String::as_str).unwrap_or("mixed")
    }

    /// `process_deduction_api` chỉ trừ tiền khi giá > 0.
    pub fn is_paid(&self, key: &str) -> bool {
        self.cost(key) > 0.0
    }

    fn merge_costs(&mut self, v: &Value) -> bool {
        if !is_dict_like(v) {
            return false;
        }
        if let Value::Object(o) = v {
            for (k, val) in o {
                if let Some(f) = pycompat::to_float(val) {
                    self.costs.insert(k.clone(), f);
                }
            }
        }
        true
    }

    fn merge_modes(&mut self, v: &Value) -> bool {
        if !is_dict_like(v) {
            return false;
        }
        if let Value::Object(o) = v {
            for (k, val) in o {
                if let Value::String(s) = val {
                    self.modes.insert(k.clone(), s.clone());
                }
            }
        }
        true
    }
}

/// Số hiển thị trong nhãn giá: 5.0 -> "5", 1.5 -> "1.5".
pub fn format_cost_number(c: f64) -> String {
    if c.fract() == 0.0 && c.abs() < 1e15 { format!("{}", c as i64) } else { format!("{c}") }
}

/// Nhãn giá của bản Python (`_apply_language_to_ui`, bước 2), không kèm biểu tượng ⚡ (giao diện mới tự vẽ biểu tượng):
/// VI "5 Gold/Xu", EN "Cost: 5 Gold/Coin", CN "费用: 5".
pub fn cost_label(lang: Lang, cost: f64, mode: &str) -> String {
    let n = format_cost_number(cost);
    let mixed = mode == "mixed";
    match lang {
        Lang::Vi => format!("{n} {}", if mixed { "Gold/Xu" } else { "Gold" }),
        Lang::En => format!("Cost: {n} {}", if mixed { "Gold/Coin" } else { "Gold" }),
        Lang::Cn => format!("费用: {n}"),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Tài khoản
// ---------------------------------------------------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Account {
    pub gold: i64,
    pub coin: i64,
    /// `YYYY-MM-DD HH:MM:SS` như server gửi; `None` khi coin không có hạn (`coin_expires_at` NULL).
    pub coin_expiry: Option<String>,
}

impl Account {
    /// `_apply_account_result`: `gold`, `coin`, `coin_expiry` đều bắt buộc có mặt và `gold`/`coin` phải đổi được sang số
    /// nguyên (Python: `int(res["gold"])`); thiếu hay sai thì không áp gì cả (`None`).
    pub fn from_response(res: &Value) -> Option<Account> {
        let gold = pycompat::to_int(res.get("gold")?)?;
        let coin = pycompat::to_int(res.get("coin")?)?;
        let coin_expiry = match res.get("coin_expiry")? {
            Value::String(s) if !s.is_empty() => Some(s.clone()),
            _ => None,
        };
        Some(Account { gold, coin, coin_expiry })
    }
}

/// Kết quả trừ tiền (`deduct_balance.php` và các endpoint chuyển đổi), `_apply_deduction_result`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Deduction {
    /// `None` nếu server không gửi (giữ số dư cũ).
    pub new_gold: Option<i64>,
    pub new_coin: Option<i64>,
    /// Số vừa trừ, thiếu thì 0. Được gửi tiếp lên `log_usage.php`.
    pub gold_deducted: i64,
    pub coin_deducted: i64,
}

impl Deduction {
    pub fn from_response(res: &Value) -> Deduction {
        let int = |key: &str| res.get(key).and_then(pycompat::to_int);
        Deduction {
            new_gold: int("new_gold"),
            new_coin: int("new_coin"),
            gold_deducted: int("gold_deducted").unwrap_or(0),
            coin_deducted: int("coin_deducted").unwrap_or(0),
        }
    }
}

/// Cách hiển thị coin (`update_global_user_ui`).
#[derive(Clone, Debug, PartialEq)]
pub struct CoinView {
    /// Số coin còn dùng được; 0 nếu không có hoặc đã hết hạn.
    pub coin: i64,
    /// Số ngày còn lại (làm tròn xuống); `None` nếu coin không có hạn.
    pub days_left: Option<i64>,
    /// Hạn dùng đúng như server gửi, để hiện ở tab Cài đặt; `None` nếu không có.
    pub expiry_text: Option<String>,
}

/// `datetime.fromisoformat` cho các dạng server có thể gửi (`YYYY-MM-DD HH:MM:SS` là dạng chuẩn).
fn parse_iso_datetime(s: &str) -> Option<NaiveDateTime> {
    let s = s.trim();
    for fmt in ["%Y-%m-%d %H:%M:%S%.f", "%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%d %H:%M", "%Y-%m-%dT%H:%M"] {
        if let Ok(dt) = NaiveDateTime::parse_from_str(s, fmt) {
            return Some(dt);
        }
    }
    NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()?.and_hms_opt(0, 0, 0)
}

/// `(expiry - now).days` của Python: làm tròn XUỐNG (đã hết hạn nửa ngày thì ra -1, không phải 0).
fn floor_days(expiry: NaiveDateTime, now: NaiveDateTime) -> i64 {
    let micros = (expiry - now).num_microseconds().unwrap_or(i64::MAX);
    micros.div_euclid(86_400_000_000)
}

pub fn coin_view(coin: i64, expiry: Option<&str>, now: NaiveDateTime) -> CoinView {
    if coin <= 0 {
        return CoinView { coin: 0, days_left: None, expiry_text: None };
    }
    let Some(raw) = expiry.filter(|s| !s.is_empty()) else {
        return CoinView { coin, days_left: None, expiry_text: None };
    };
    match parse_iso_datetime(raw) {
        Some(dt) => {
            let days = floor_days(dt, now);
            if days >= 0 {
                CoinView { coin, days_left: Some(days), expiry_text: Some(raw.to_string()) }
            } else {
                // coin đã hết hạn
                CoinView { coin: 0, days_left: None, expiry_text: None }
            }
        }
        // Python sẽ ném lỗi ở đây; bản Rust vẫn hiện số coin, chỉ thiếu số ngày.
        None => CoinView { coin, days_left: None, expiry_text: Some(raw.to_string()) },
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Đăng nhập
// ---------------------------------------------------------------------------------------------------------------

/// Một lần gọi `login.php` để đăng nhập (mật khẩu hoặc token đã nhớ).
#[derive(Clone, Debug, PartialEq)]
pub struct LoginRequest {
    pub email: String,
    /// `None`: tự đăng nhập bằng token đã nhớ (payload chỉ có `email` và `lang`).
    pub password: Option<String>,
    pub lang: Lang,
    /// JWT hiện có, gắn vào header `Authorization` nếu không rỗng (kể cả khi đăng nhập bằng mật khẩu, như Python).
    pub bearer: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum LoginOutcome {
    LoggedIn,
    /// Server trả `status` khác "success". Thông tin đã nhớ bị xoá (kể cả khi đang tự đăng nhập bằng token).
    Rejected {
        message: Option<String>,
    },
    /// `status` là "success" nhưng thiếu hoặc sai khoá số dư: Python rơi vào `except` và báo "Server connection failed".
    BadResponse,
}

#[derive(Clone, Debug, PartialEq)]
pub enum BalanceSync {
    Updated,
    /// Server báo `Invalid token` (hết hạn hoặc đăng nhập nơi khác): đã tự đăng xuất.
    LoggedOut,
    Ignored,
}

/// Lý do `check_login_and_redirect` không cho chạy tool.
#[derive(Clone, Debug, PartialEq)]
pub enum RunBlocked {
    UpdateRequired { url: String },
    LoginRequired,
}

/// Kết quả xử lý `app_config.json` (`sync_app_data`, luồng 1).
#[derive(Clone, Debug, PartialEq)]
pub enum ConfigOutcome {
    /// Có bản mới hơn: app bị khoá. `first_time` là lần đầu trong phiên chạy này.
    UpdateRequired { url: String, first_time: bool },
    /// Không có bản mới: danh sách thông báo đang bật.
    Notifications(Vec<Notification>),
    /// Cấu hình sai dạng giữa chừng: bỏ qua im lặng như `except Exception: pass` của Python.
    Aborted,
}

/// `float(latest_version) > float(APP_VERSION)`. `Err` nghĩa là Python sẽ ném lỗi (bỏ qua cả luồng 1).
fn check_update(obj: &serde_json::Map<String, Value>) -> Result<Option<String>, ()> {
    let latest = match obj.get("latest_version") {
        None => return Ok(None), // mặc định là chính APP_VERSION
        Some(v) => version::version_text(v).ok_or(())?,
    };
    match version::is_newer(&latest, APP_VERSION) {
        None => Err(()),
        Some(false) => Ok(None),
        Some(true) => {
            let url = obj.get("update_url").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or(WEB_LINK);
            Ok(Some(url.to_string()))
        }
    }
}

/// Cấu hình này có khiến app bị khoá cập nhật không? Luồng đồng bộ dùng để quyết định có bỏ qua bước lấy số dư hay
/// không ("Có update thì dừng luôn, ko làm gì nữa").
pub fn update_required(cfg: &Value) -> Option<String> {
    let obj = cfg.as_object()?;
    for key in ["costs", "costs_mode"] {
        if let Some(v) = obj.get(key)
            && !is_dict_like(v)
        {
            return None;
        }
    }
    check_update(obj).ok().flatten()
}

// ---------------------------------------------------------------------------------------------------------------
// Session
// ---------------------------------------------------------------------------------------------------------------

pub struct Session {
    config_path: PathBuf,
    lang: Lang,
    theme: Theme,
    min_to_tray: bool,
    /// Email đã nhớ (chỉ có giá trị khi người dùng tick "Ghi nhớ").
    saved_user: String,
    /// JWT đang dùng (header `Authorization`). Chỉ được ghi ra đĩa khi `saved_user` không rỗng.
    saved_token: String,
    logged_in_user: Option<String>,
    account: Account,
    costs: Costs,
    must_update: bool,
    update_url: String,
}

impl Session {
    /// `check_local_license`: đọc config (hoặc file cũ của bản Python nếu có), lỗi thì dùng mặc định.
    pub fn load(config_path: PathBuf, legacy: Option<PathBuf>) -> Session {
        let cfg = LocalConfig::load_with_legacy(&config_path, legacy.as_deref());
        Session {
            config_path,
            lang: cfg.lang,
            theme: cfg.theme,
            min_to_tray: cfg.min_to_tray,
            saved_user: cfg.user,
            saved_token: cfg.token,
            logged_in_user: None,
            account: Account::default(),
            costs: Costs::default(),
            must_update: false,
            update_url: WEB_LINK.to_string(),
        }
    }

    pub fn lang(&self) -> Lang {
        self.lang
    }
    pub fn theme(&self) -> Theme {
        self.theme
    }
    pub fn min_to_tray(&self) -> bool {
        self.min_to_tray
    }
    pub fn saved_user(&self) -> &str {
        &self.saved_user
    }
    /// JWT hiện tại ("" nếu chưa có), dùng cho header `Authorization`.
    pub fn token(&self) -> &str {
        &self.saved_token
    }
    pub fn logged_in_user(&self) -> Option<&str> {
        self.logged_in_user.as_deref()
    }
    pub fn is_logged_in(&self) -> bool {
        self.logged_in_user.is_some()
    }
    pub fn account(&self) -> &Account {
        &self.account
    }
    pub fn costs(&self) -> &Costs {
        &self.costs
    }
    pub fn must_update(&self) -> bool {
        self.must_update
    }
    pub fn update_url(&self) -> &str {
        &self.update_url
    }
    pub fn coin_view(&self, now: NaiveDateTime) -> CoinView {
        coin_view(self.account.coin, self.account.coin_expiry.as_deref(), now)
    }

    /// `save_license(saved_user, saved_token, lang)`: ghi lỗi thì chỉ in ra (như Python), không làm hỏng phiên.
    fn save(&self) -> bool {
        let cfg = LocalConfig {
            user: self.saved_user.clone(),
            token: self.saved_token.clone(),
            lang: self.lang,
            theme: self.theme,
            min_to_tray: self.min_to_tray,
        };
        match cfg.save(&self.config_path) {
            Ok(()) => true,
            Err(e) => {
                crate::diag::log(format!("Lỗi lưu config: {e}"));
                false
            }
        }
    }

    /// `change_language`: lưu config. Trả về `true` nếu cần báo ngôn ngữ mới lên server (đã đăng nhập và có token).
    pub fn set_lang(&mut self, lang: Lang) -> bool {
        self.lang = lang;
        self.save();
        self.logged_in_user.is_some() && !self.saved_token.is_empty()
    }

    /// `toggle_and_save_theme`.
    pub fn toggle_theme(&mut self) -> Theme {
        self.theme = self.theme.toggled();
        self.save();
        self.theme
    }

    pub fn set_min_to_tray(&mut self, on: bool) {
        self.min_to_tray = on;
        self.save();
    }

    /// Lúc khởi động: có email và token đã nhớ thì tự đăng nhập (`do_login_inline(is_token=True)`).
    pub fn autologin_request(&self) -> Option<LoginRequest> {
        if self.saved_user.is_empty() || self.saved_token.is_empty() {
            return None;
        }
        Some(LoginRequest {
            email: self.saved_user.clone(),
            password: None,
            lang: self.lang,
            bearer: self.saved_token.clone(),
        })
    }

    /// Bấm nút Đăng nhập. Email và mật khẩu bị `strip()`; thiếu một trong hai thì `None` (giao diện hiện `msg_login_fail`).
    pub fn password_login_request(&self, email: &str, password: &str) -> Option<LoginRequest> {
        let (email, password) = (email.trim(), password.trim());
        if email.is_empty() || password.is_empty() {
            return None;
        }
        Some(LoginRequest {
            email: email.to_string(),
            password: Some(password.to_string()),
            lang: self.lang,
            bearer: self.saved_token.clone(),
        })
    }

    /// Xử lý phản hồi của `login.php` (phần sau `api_post` trong `do_login_inline`).
    ///
    /// `remember` là ô "Ghi nhớ". Lỗi mạng/HTTP 5xx không đi qua đây: khi đó không đổi gì (thông tin đã nhớ được giữ).
    pub fn finish_login(&mut self, req: &LoginRequest, remember: bool, res: &Value) -> LoginOutcome {
        if !res.is_object() {
            return LoginOutcome::BadResponse;
        }
        if res.get("status").and_then(Value::as_str) == Some("success") {
            let Some(account) = Account::from_response(res) else {
                return LoginOutcome::BadResponse;
            };
            self.account = account;
            self.logged_in_user = Some(req.email.clone());

            // `self.saved_token = res.get("auth_token", self.saved_token)`
            match res.get("auth_token") {
                Some(Value::String(s)) => self.saved_token = s.clone(),
                Some(Value::Null) => self.saved_token.clear(),
                _ => {}
            }
            // Chỉ khi tick "Ghi nhớ" thì email mới được nhớ, và token chỉ ra đĩa khi có email.
            self.saved_user = if remember { req.email.clone() } else { String::new() };
            self.save();
            LoginOutcome::LoggedIn
        } else {
            let message = res.get("message").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string);
            self.saved_user.clear();
            self.saved_token.clear();
            self.save();
            LoginOutcome::Rejected { message }
        }
    }

    /// `do_logout`: không gọi server.
    pub fn logout(&mut self) {
        self.logged_in_user = None;
        self.account = Account::default();
        self.saved_user.clear();
        self.saved_token.clear();
        self.save();
    }

    /// Luồng 2 của `sync_app_data`: kết quả `login.php {lang}` định kỳ.
    ///
    /// `request_token` là token đã dùng cho request. Nếu từ lúc gửi tới lúc nhận phiên đã đổi (đăng xuất, đăng nhập lại)
    /// thì bỏ qua, để một phản hồi cũ không ghi đè số dư của phiên mới.
    pub fn apply_balance_sync(&mut self, request_token: &str, res: &Value) -> BalanceSync {
        if self.logged_in_user.is_none() || self.saved_token != request_token {
            return BalanceSync::Ignored;
        }
        if res.get("status").and_then(Value::as_str) == Some("success") {
            match Account::from_response(res) {
                Some(account) => {
                    self.account = account;
                    BalanceSync::Updated
                }
                None => BalanceSync::Ignored,
            }
        } else if res.get("message").and_then(Value::as_str) == Some("Invalid token") {
            // Token hết hạn hoặc đăng nhập nơi khác -> văng tài khoản.
            self.logout();
            BalanceSync::LoggedOut
        } else {
            BalanceSync::Ignored
        }
    }

    /// `_apply_deduction_result`: cập nhật số dư mới.
    pub fn apply_deduction(&mut self, d: &Deduction) {
        if let Some(g) = d.new_gold {
            self.account.gold = g;
        }
        if let Some(c) = d.new_coin {
            self.account.coin = c;
        }
    }

    /// `check_login_and_redirect`: có cho chạy tool không? Bản mới bắt buộc được kiểm tra trước đăng nhập.
    pub fn check_can_run(&self) -> Result<(), RunBlocked> {
        if self.must_update {
            return Err(RunBlocked::UpdateRequired { url: self.update_url.clone() });
        }
        if self.logged_in_user.is_none() {
            return Err(RunBlocked::LoginRequired);
        }
        Ok(())
    }

    /// Luồng 1 của `sync_app_data`: áp `app_config.json` (bảng giá, giá theo loại tiền, khoá cập nhật, thông báo).
    ///
    /// Thứ tự đúng như Python: giá cập nhật TRƯỚC, rồi mới kiểm tra phiên bản. Khi khoá, khoá này giữ tới hết phiên
    /// chạy (Python không bao giờ gỡ `must_update`).
    pub fn apply_app_config(&mut self, cfg: &Value) -> ConfigOutcome {
        let Some(obj) = cfg.as_object() else {
            return ConfigOutcome::Aborted;
        };
        if let Some(v) = obj.get("costs")
            && !self.costs.merge_costs(v)
        {
            return ConfigOutcome::Aborted;
        }
        if let Some(v) = obj.get("costs_mode")
            && !self.costs.merge_modes(v)
        {
            return ConfigOutcome::Aborted;
        }
        match check_update(obj) {
            Err(()) => ConfigOutcome::Aborted,
            Ok(Some(url)) => {
                let first_time = !self.must_update;
                self.must_update = true;
                self.update_url = url.clone();
                ConfigOutcome::UpdateRequired { url, first_time }
            }
            Ok(None) => {
                let list = obj.get("notifications").map(parse_notifications).unwrap_or_default();
                ConfigOutcome::Notifications(list)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use serde_json::json;

    use super::*;
    use crate::config::LocalConfig;

    fn temp_path(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("peamark-session-{}-{}", std::process::id(), name));
        let _ = fs::remove_dir_all(&dir);
        dir.join("peamark_config.json")
    }

    fn fresh(name: &str) -> (Session, PathBuf) {
        let p = temp_path(name);
        (Session::load(p.clone(), None), p)
    }

    fn now() -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 11, 23).unwrap().and_hms_opt(8, 0, 0).unwrap()
    }

    fn ok_login() -> Value {
        json!({"status": "success", "gold": 12, "coin": 3, "coin_expiry": "2026-12-01 00:00:00", "auth_token": "jwt.new"})
    }

    // ---- giá ----

    #[test]
    fn default_costs_match_python() {
        let c = Costs::default();
        assert_eq!(c.cost("nle"), 5.0);
        assert_eq!(c.cost("lr_c1"), 1.0);
        assert_eq!(c.cost("opt"), 0.0);
        assert_eq!(c.cost("unknown"), 0.0);
        assert_eq!(c.mode("opt"), "mixed");
        assert_eq!(c.mode("unknown"), "mixed");
        assert!(c.is_paid("nle"));
        assert!(!c.is_paid("opt"));
    }

    #[test]
    fn cost_labels_match_python_format() {
        assert_eq!(cost_label(Lang::Vi, 5.0, "mixed"), "5 Gold/Xu");
        assert_eq!(cost_label(Lang::Vi, 1.5, "gold"), "1.5 Gold");
        assert_eq!(cost_label(Lang::En, 5.0, "mixed"), "Cost: 5 Gold/Coin");
        assert_eq!(cost_label(Lang::En, 2.0, "gold"), "Cost: 2 Gold");
        assert_eq!(cost_label(Lang::Cn, 5.0, "mixed"), "费用: 5");
    }

    // ---- phiên bản và cấu hình ----

    #[test]
    fn config_updates_costs_modes_and_returns_active_notifications() {
        let (mut s, _) = fresh("cfg1");
        let cfg = json!({
            "costs": {"nle": 8, "opt": "2", "extra": 1.5, "bad": "abc"},
            "costs_mode": {"nle": "gold", "opt": 7},
            "latest_version": "0.0.1",
            "notifications": [{"is_active": 1, "text": "hi"}, {"is_active": 0, "text": "no"}]
        });
        match s.apply_app_config(&cfg) {
            ConfigOutcome::Notifications(list) => {
                assert_eq!(list.len(), 1);
                assert_eq!(list[0].text, "hi");
            }
            other => panic!("unexpected: {other:?}"),
        }
        assert_eq!(s.costs().cost("nle"), 8.0);
        assert_eq!(s.costs().cost("opt"), 2.0); // chuỗi số vẫn đọc được như float("2")
        assert_eq!(s.costs().cost("extra"), 1.5); // khoá lạ vẫn được giữ
        assert_eq!(s.costs().cost("bad"), 0.0); // không đọc được thì bỏ qua
        assert_eq!(s.costs().cost("lr_c1"), 1.0); // khoá không có trong cấu hình giữ nguyên
        assert_eq!(s.costs().mode("nle"), "gold");
        assert_eq!(s.costs().mode("opt"), "mixed"); // giá trị không phải chuỗi bị bỏ qua
        assert!(!s.must_update());
    }

    #[test]
    fn newer_version_locks_the_app_and_stays_locked() {
        let (mut s, _) = fresh("lock");
        // 0.0.1 là bản đang chạy; server báo "1.00" (bản Python) nên bị khoá, đúng như người dùng đã chấp nhận.
        let cfg = json!({"latest_version": "1.00", "update_url": "https://example.com/dl", "costs": {"nle": 9}});
        assert_eq!(
            s.apply_app_config(&cfg),
            ConfigOutcome::UpdateRequired { url: "https://example.com/dl".into(), first_time: true }
        );
        assert!(s.must_update());
        assert_eq!(s.update_url(), "https://example.com/dl");
        assert_eq!(s.costs().cost("nle"), 9.0, "giá được cập nhật trước khi kiểm tra phiên bản");

        // Lần đồng bộ sau vẫn báo khoá nhưng không còn là lần đầu.
        assert_eq!(
            s.apply_app_config(&cfg),
            ConfigOutcome::UpdateRequired { url: "https://example.com/dl".into(), first_time: false }
        );
        // Server hạ latest_version xuống bằng bản đang chạy: Python không gỡ khoá.
        assert!(matches!(
            s.apply_app_config(&json!({"latest_version": "0.0.1", "notifications": []})),
            ConfigOutcome::Notifications(_)
        ));
        assert!(s.must_update());
    }

    #[test]
    fn missing_update_url_falls_back_to_web_link() {
        let (mut s, _) = fresh("weburl");
        s.apply_app_config(&json!({"latest_version": 2.5}));
        assert_eq!(s.update_url(), WEB_LINK);
        let (mut s2, _) = fresh("weburl2");
        s2.apply_app_config(&json!({"latest_version": "9.9", "update_url": ""}));
        assert_eq!(s2.update_url(), WEB_LINK);
    }

    #[test]
    fn not_newer_or_missing_version_is_not_a_lock() {
        let (mut s, _) = fresh("nolock");
        assert!(matches!(s.apply_app_config(&json!({"latest_version": "0.0.1"})), ConfigOutcome::Notifications(_)));
        assert!(matches!(s.apply_app_config(&json!({"latest_version": "0.0.0"})), ConfigOutcome::Notifications(_)));
        assert!(matches!(s.apply_app_config(&json!({})), ConfigOutcome::Notifications(_)));
        assert!(!s.must_update());
    }

    #[test]
    fn malformed_config_is_aborted_silently() {
        let (mut s, _) = fresh("abort");
        assert_eq!(s.apply_app_config(&json!([1, 2])), ConfigOutcome::Aborted);
        assert_eq!(s.apply_app_config(&json!({"costs": 5})), ConfigOutcome::Aborted);
        assert_eq!(s.apply_app_config(&json!({"costs_mode": null})), ConfigOutcome::Aborted);
        assert_eq!(s.apply_app_config(&json!({"latest_version": "abc"})), ConfigOutcome::Aborted);
        assert_eq!(s.apply_app_config(&json!({"latest_version": null})), ConfigOutcome::Aborted);
        assert!(!s.must_update());
        // `[]` (PHP json_encode của mảng rỗng) là no-op chứ không phải lỗi.
        assert!(matches!(s.apply_app_config(&json!({"costs": [], "costs_mode": []})), ConfigOutcome::Notifications(_)));
    }

    #[test]
    fn update_required_predicate_matches_apply() {
        assert_eq!(update_required(&json!({"latest_version": "1.00"})), Some(WEB_LINK.to_string()));
        assert_eq!(update_required(&json!({"latest_version": "1.00", "update_url": "u"})), Some("u".to_string()));
        assert_eq!(update_required(&json!({"latest_version": "0.0.1"})), None);
        assert_eq!(update_required(&json!({"latest_version": "abc"})), None);
        // costs sai dạng thì Python dừng trước khi kiểm tra phiên bản
        assert_eq!(update_required(&json!({"costs": 1, "latest_version": "1.00"})), None);
        assert_eq!(update_required(&json!("x")), None);
    }

    // ---- đăng nhập ----

    #[test]
    fn password_login_request_is_trimmed_and_validated() {
        let (s, _) = fresh("req1");
        assert!(s.password_login_request("", "x").is_none());
        assert!(s.password_login_request("a@b.c", "   ").is_none());
        let r = s.password_login_request("  a@b.c ", " pw ").unwrap();
        assert_eq!(r.email, "a@b.c");
        assert_eq!(r.password.as_deref(), Some("pw"));
        assert_eq!(r.bearer, "");
    }

    #[test]
    fn login_with_remember_persists_user_and_token() {
        let (mut s, path) = fresh("remember");
        let req = s.password_login_request("user@example.com", "pw").unwrap();
        assert_eq!(s.finish_login(&req, true, &ok_login()), LoginOutcome::LoggedIn);

        assert_eq!(s.logged_in_user(), Some("user@example.com"));
        assert_eq!(s.account(), &Account { gold: 12, coin: 3, coin_expiry: Some("2026-12-01 00:00:00".into()) });
        assert_eq!(s.token(), "jwt.new");

        let disk = LocalConfig::load(&path);
        assert_eq!(disk.user, "user@example.com");
        assert_eq!(disk.token, "jwt.new");

        // Khởi động lại: có đủ email + token nên tự đăng nhập bằng token.
        let s2 = Session::load(path, None);
        let auto = s2.autologin_request().unwrap();
        assert_eq!(auto.email, "user@example.com");
        assert_eq!(auto.password, None);
        assert_eq!(auto.bearer, "jwt.new");
    }

    #[test]
    fn login_without_remember_keeps_token_only_in_memory() {
        let (mut s, path) = fresh("noremember");
        let req = s.password_login_request("user@example.com", "pw").unwrap();
        s.finish_login(&req, false, &ok_login());
        assert_eq!(s.token(), "jwt.new", "JWT vẫn nằm trong RAM để gọi API");
        let disk = LocalConfig::load(&path);
        assert_eq!((disk.user.as_str(), disk.token.as_str()), ("", ""));
        assert!(Session::load(path, None).autologin_request().is_none());
    }

    #[test]
    fn login_response_without_new_token_keeps_old_one() {
        let (mut s, path) = fresh("keeptoken");
        // Giả lập đã có thông tin nhớ từ trước.
        LocalConfig { user: "u@x.com".into(), token: "old.jwt".into(), ..LocalConfig::default() }.save(&path).unwrap();
        let mut s2 = Session::load(path, None);
        let req = s2.autologin_request().unwrap();
        let res = json!({"status": "success", "gold": 1, "coin": 0, "coin_expiry": null});
        assert_eq!(s2.finish_login(&req, true, &res), LoginOutcome::LoggedIn);
        assert_eq!(s2.token(), "old.jwt");
        assert_eq!(s2.account().coin_expiry, None);
        let _ = &mut s;
    }

    #[test]
    fn rejected_login_wipes_saved_credentials() {
        let (_, path) = fresh("rejected");
        LocalConfig { user: "u@x.com".into(), token: "old.jwt".into(), ..LocalConfig::default() }.save(&path).unwrap();
        let mut s = Session::load(path.clone(), None);
        let req = s.autologin_request().unwrap();
        let out = s.finish_login(&req, true, &json!({"status": "error", "message": "Invalid token"}));
        assert_eq!(out, LoginOutcome::Rejected { message: Some("Invalid token".into()) });
        assert!(!s.is_logged_in());
        assert_eq!(s.token(), "");
        let disk = LocalConfig::load(&path);
        assert_eq!((disk.user.as_str(), disk.token.as_str()), ("", ""));

        // Không có message thì để giao diện dùng thông báo mặc định.
        let mut s2 = Session::load(path, None);
        let req = s2.password_login_request("a@b.c", "x").unwrap();
        assert_eq!(s2.finish_login(&req, false, &json!({"status": "nope"})), LoginOutcome::Rejected { message: None });
    }

    #[test]
    fn success_without_balance_keys_is_a_bad_response_and_changes_nothing() {
        let (mut s, path) = fresh("bad");
        let req = s.password_login_request("a@b.c", "x").unwrap();
        for res in [
            json!({"status": "success", "gold": 1, "coin": 2}), // thiếu coin_expiry
            json!({"status": "success", "gold": "x", "coin": 2, "coin_expiry": null}),
            json!({"status": "success"}),
            json!(["not", "an", "object"]),
        ] {
            assert_eq!(s.finish_login(&req, true, &res), LoginOutcome::BadResponse);
        }
        assert!(!s.is_logged_in());
        assert!(!path.exists(), "không được ghi config khi phản hồi hỏng");
    }

    #[test]
    fn logout_clears_everything_and_persists() {
        let (mut s, path) = fresh("logout");
        let req = s.password_login_request("a@b.c", "x").unwrap();
        s.finish_login(&req, true, &ok_login());
        s.logout();
        assert!(!s.is_logged_in());
        assert_eq!(s.account(), &Account::default());
        assert_eq!(s.token(), "");
        assert_eq!(s.saved_user(), "");
        let disk = LocalConfig::load(&path);
        assert_eq!((disk.user.as_str(), disk.token.as_str()), ("", ""));
    }

    // ---- đồng bộ số dư ----

    #[test]
    fn balance_sync_updates_or_logs_out() {
        let (mut s, _) = fresh("bal");
        let req = s.password_login_request("a@b.c", "x").unwrap();
        s.finish_login(&req, true, &ok_login());

        let upd = json!({"status": "success", "gold": 99, "coin": 0, "coin_expiry": null});
        assert_eq!(s.apply_balance_sync("jwt.new", &upd), BalanceSync::Updated);
        assert_eq!(s.account().gold, 99);

        // Lỗi khác "Invalid token" thì bỏ qua.
        assert_eq!(
            s.apply_balance_sync("jwt.new", &json!({"status": "error", "message": "boom"})),
            BalanceSync::Ignored
        );
        assert!(s.is_logged_in());
        // Thiếu khoá thì không áp gì cả.
        assert_eq!(s.apply_balance_sync("jwt.new", &json!({"status": "success", "gold": 5})), BalanceSync::Ignored);
        assert_eq!(s.account().gold, 99);

        // "Invalid token" -> tự đăng xuất
        assert_eq!(
            s.apply_balance_sync("jwt.new", &json!({"status": "error", "message": "Invalid token"})),
            BalanceSync::LoggedOut
        );
        assert!(!s.is_logged_in());
        assert_eq!(s.token(), "");
    }

    #[test]
    fn stale_balance_sync_is_ignored() {
        let (mut s, _) = fresh("stale");
        let req = s.password_login_request("a@b.c", "x").unwrap();
        s.finish_login(&req, true, &ok_login());
        // Phản hồi của request dùng token cũ (đã đổi phiên) không được đụng vào phiên hiện tại.
        let upd = json!({"status": "success", "gold": 1, "coin": 1, "coin_expiry": null});
        assert_eq!(s.apply_balance_sync("some.other.token", &upd), BalanceSync::Ignored);
        assert_eq!(s.account().gold, 12);
        assert_eq!(
            s.apply_balance_sync("some.other.token", &json!({"status": "error", "message": "Invalid token"})),
            BalanceSync::Ignored
        );
        assert!(s.is_logged_in());
        // Chưa đăng nhập thì bỏ qua hoàn toàn.
        s.logout();
        assert_eq!(s.apply_balance_sync("", &upd), BalanceSync::Ignored);
    }

    // ---- trừ tiền ----

    #[test]
    fn deduction_parses_and_applies() {
        let d =
            Deduction::from_response(&json!({"status": "success", "new_gold": 7, "new_coin": "2", "gold_deducted": 1}));
        assert_eq!(d, Deduction { new_gold: Some(7), new_coin: Some(2), gold_deducted: 1, coin_deducted: 0 });

        let (mut s, _) = fresh("deduct");
        let req = s.password_login_request("a@b.c", "x").unwrap();
        s.finish_login(&req, true, &ok_login());
        s.apply_deduction(&d);
        assert_eq!((s.account().gold, s.account().coin), (7, 2));

        // Thiếu khoá thì giữ số dư cũ và số trừ = 0.
        let empty = Deduction::from_response(&json!({"status": "success"}));
        assert_eq!(empty, Deduction::default());
        s.apply_deduction(&empty);
        assert_eq!((s.account().gold, s.account().coin), (7, 2));
    }

    // ---- chặn chạy tool ----

    #[test]
    fn check_can_run_orders_update_before_login() {
        let (mut s, _) = fresh("run");
        assert_eq!(s.check_can_run(), Err(RunBlocked::LoginRequired));
        let req = s.password_login_request("a@b.c", "x").unwrap();
        s.finish_login(&req, true, &ok_login());
        assert_eq!(s.check_can_run(), Ok(()));
        s.apply_app_config(&json!({"latest_version": "5.0", "update_url": "https://u"}));
        assert_eq!(s.check_can_run(), Err(RunBlocked::UpdateRequired { url: "https://u".into() }));
        s.logout();
        assert_eq!(s.check_can_run(), Err(RunBlocked::UpdateRequired { url: "https://u".into() }));
    }

    // ---- ngôn ngữ, theme, tray ----

    #[test]
    fn language_theme_and_tray_are_persisted() {
        let (mut s, path) = fresh("prefs");
        assert!(!s.min_to_tray(), "chưa có config: Traybar mặc định tắt");
        assert!(!s.set_lang(Lang::En), "chưa đăng nhập thì không báo server");
        assert_eq!(s.toggle_theme(), Theme::Light);
        s.set_min_to_tray(true);
        let disk = LocalConfig::load(&path);
        assert_eq!((disk.lang, disk.theme, disk.min_to_tray), (Lang::En, Theme::Light, true));
        s.set_min_to_tray(false);
        assert!(!LocalConfig::load(&path).min_to_tray);

        let req = s.password_login_request("a@b.c", "x").unwrap();
        s.finish_login(&req, true, &ok_login());
        assert!(s.set_lang(Lang::Cn), "đã đăng nhập và có token thì báo server");
    }

    // ---- hiển thị coin ----

    #[test]
    fn coin_view_follows_python_rules() {
        let n = now();
        // Không có coin: ẩn.
        assert_eq!(
            coin_view(0, Some("2030-01-01 00:00:00"), n),
            CoinView { coin: 0, days_left: None, expiry_text: None }
        );
        // Không hạn dùng (None hoặc rỗng).
        assert_eq!(coin_view(5, None, n), CoinView { coin: 5, days_left: None, expiry_text: None });
        assert_eq!(coin_view(5, Some(""), n), CoinView { coin: 5, days_left: None, expiry_text: None });
        // Còn 8 ngày 16 giờ -> 8 ngày
        assert_eq!(
            coin_view(5, Some("2026-12-02 00:00:00"), n),
            CoinView { coin: 5, days_left: Some(8), expiry_text: Some("2026-12-02 00:00:00".into()) }
        );
        // Còn 0.5 ngày -> 0 ngày (vẫn dùng được)
        assert_eq!(coin_view(5, Some("2026-11-23 20:00:00"), n).days_left, Some(0));
        // Hết hạn nửa ngày trước: Python ra -1 (làm tròn xuống) nên coin hết hạn; không được làm tròn về 0.
        assert_eq!(
            coin_view(5, Some("2026-11-22 20:00:00"), n),
            CoinView { coin: 0, days_left: None, expiry_text: None }
        );
        // Chỉ có ngày
        assert_eq!(coin_view(5, Some("2026-11-25"), n).days_left, Some(1));
        // Dạng ISO có chữ T và phần lẻ giây
        assert_eq!(coin_view(5, Some("2026-11-25T10:00:00.250"), n).days_left, Some(2));
        // Không đọc được: vẫn hiện coin, thiếu số ngày
        assert_eq!(
            coin_view(5, Some("hôm nay"), n),
            CoinView { coin: 5, days_left: None, expiry_text: Some("hôm nay".into()) }
        );
    }
}
