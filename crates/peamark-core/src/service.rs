//! Các lời gọi server của `PeaTools.py`, mỗi hàm một endpoint với đúng payload, header và timeout của bản Python.
//!
//! Mọi hàm ở đây là HÀM CHẶN (blocking): giao diện phải gọi chúng từ luồng nền. Hàm không đụng tới `Session`;
//! kết quả được luồng giao diện áp vào `Session` bằng các hàm `apply_*`/`finish_*`.

use std::time::Duration;

use serde_json::Value;

use crate::{
    api::{ApiClient, ApiError},
    consts::{API_BASE, timeout},
    i18n::Lang,
    pycompat,
    session::{Deduction, LoginRequest, update_required},
    tools::nle::NleMode,
};

fn secs(n: u64) -> Duration {
    Duration::from_secs(n)
}

#[derive(Clone)]
pub struct Service {
    api: ApiClient,
}

/// Dữ liệu một lần đồng bộ nền (`sync_app_data`): chụp tại thời điểm bắt đầu.
#[derive(Clone, Debug)]
pub struct SyncRequest {
    pub token: String,
    pub lang: Lang,
    /// Đã đăng nhập (có `logged_in_user`) lúc bắt đầu đồng bộ.
    pub logged_in: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SyncEvent {
    /// Nội dung `app_config.json`.
    Config(Value),
    /// Phản hồi `login.php {lang}`, kèm token đã dùng để gửi (xem `Session::apply_balance_sync`).
    Balance { token: String, response: Value },
}

/// Lý do trừ phí thất bại (`process_deduction_api`). Giao diện hiện hộp thoại "Thanh toán thất bại" hoặc "Lỗi kết nối".
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PayError {
    /// Server từ chối (`status` khác "success"), kèm `message` của server nếu có (không có thì hiện "Lỗi không xác định!").
    Rejected(Option<String>),
    /// Lỗi mạng, lỗi server (5xx) hoặc phản hồi không đọc được; kèm mô tả lỗi.
    Connection(String),
}

impl Service {
    pub fn new() -> Service {
        Service { api: ApiClient::new(API_BASE) }
    }

    pub fn with_api(api: ApiClient) -> Service {
        Service { api }
    }

    pub fn api(&self) -> &ApiClient {
        &self.api
    }

    /// `login.php` khi bấm Đăng nhập hoặc tự đăng nhập bằng token (timeout mặc định 15 giây).
    ///
    /// Payload giữ đúng thứ tự khoá của Python: `email`, [`password`], `lang`.
    pub fn login(&self, req: &LoginRequest) -> Result<Value, ApiError> {
        let mut form: Vec<(&str, &str)> = vec![("email", req.email.as_str())];
        if let Some(pw) = &req.password {
            form.push(("password", pw.as_str()));
        }
        form.push(("lang", req.lang.code()));
        self.api.post("login.php", &form, &req.bearer, secs(timeout::DEFAULT))
    }

    /// GET `app_config.json` (timeout 5 giây).
    pub fn fetch_config(&self) -> Result<Value, ApiError> {
        self.api.get_json("app_config.json", secs(timeout::SYNC))
    }

    /// `login.php {lang}` mỗi 60 giây để làm mới số dư (timeout 5 giây).
    pub fn fetch_balance(&self, token: &str, lang: Lang) -> Result<Value, ApiError> {
        self.api.post("login.php", &[("lang", lang.code())], token, secs(timeout::SYNC))
    }

    /// `_sync_language_to_server`: báo ngôn ngữ mới (timeout 3 giây); phản hồi không được dùng.
    pub fn report_language(&self, token: &str, lang: Lang) -> Result<Value, ApiError> {
        self.api.post("login.php", &[("lang", lang.code())], token, secs(timeout::LANG))
    }

    /// `deduct_balance.php {tool_key}` (timeout 10 giây).
    pub fn deduct(&self, token: &str, tool_key: &str) -> Result<Value, ApiError> {
        self.api.post("deduct_balance.php", &[("tool_key", tool_key)], token, secs(timeout::DEDUCT))
    }

    /// `lr_xmp_to_c1.php {file_data, filename}`. Timeout mặc định 15 giây: bản Python không truyền timeout riêng cho
    /// endpoint này. Server trừ phí ngay trong request, kết quả đọc bằng `tools::convert::check_response`.
    pub fn convert_lr(&self, token: &str, filename: &str, file_data: &str) -> Result<Value, ApiError> {
        self.api.post(
            "lr_xmp_to_c1.php",
            &[("file_data", file_data), ("filename", filename)],
            token,
            secs(timeout::DEFAULT),
        )
    }

    /// `c1_to_xmp.php {batch_json}` (timeout 180 giây): một request cho cả lô, trừ phí một lần.
    pub fn convert_c1_batch(&self, token: &str, batch_json: &str) -> Result<Value, ApiError> {
        self.api.post("c1_to_xmp.php", &[("batch_json", batch_json)], token, secs(timeout::CONVERT))
    }

    /// `{mode}.php {mode, file_data}` của NLE Convert (timeout 180 giây): `capcut_to_fcp7.php` nhận project CapCut kèm
    /// timecode, `fcp7_to_capcut.php` nhận file XML. Server trừ phí ngay trong request; kết quả đọc bằng
    /// `tools::nle::check_response`.
    pub fn convert_nle(&self, token: &str, mode: NleMode, file_data: &str) -> Result<Value, ApiError> {
        let endpoint = format!("{}.php", mode.code());
        self.api.post(&endpoint, &[("mode", mode.code()), ("file_data", file_data)], token, secs(timeout::CONVERT))
    }

    /// `process_deduction_api` sau khi nơi gọi đã kiểm tra giá > 0 và đăng nhập: trừ phí một lần chạy công cụ.
    ///
    /// Thành công trả số dư mới và số vừa trừ (để gửi tiếp lên `log_usage.php`); số dư chỉ được áp vào `Session` ở luồng
    /// giao diện (`Session::apply_deduction`).
    pub fn charge(&self, token: &str, tool_key: &str) -> Result<Deduction, PayError> {
        match self.deduct(token, tool_key) {
            Ok(res) if res.get("status").and_then(Value::as_str) == Some("success") => {
                Ok(Deduction::from_response(&res))
            }
            Ok(res) => Err(PayError::Rejected(res.get("message").map(|m| match m {
                Value::String(text) => text.clone(),
                other => other.to_string(),
            }))),
            Err(e) => Err(PayError::Connection(e.to_string())),
        }
    }

    /// `log_usage.php` (timeout 10 giây). `details` được mã hoá như `json.dumps` của Python (lưu vào
    /// `usage_logs.action_details`).
    pub fn log_usage(
        &self,
        token: &str,
        tool_name: &str,
        details: &Value,
        gold_deducted: i64,
        coin_deducted: i64,
    ) -> Result<Value, ApiError> {
        let details = pycompat::json_dumps(details);
        let gold = gold_deducted.to_string();
        let coin = coin_deducted.to_string();
        self.api.post(
            "log_usage.php",
            &[
                ("tool_name", tool_name),
                ("details", details.as_str()),
                ("gold_deducted", gold.as_str()),
                ("coin_deducted", coin.as_str()),
            ],
            token,
            secs(timeout::DEDUCT),
        )
    }

    /// Tải ảnh nền của banner (timeout 5 giây, `User-Agent: Mozilla/5.0`).
    pub fn fetch_image(&self, url: &str) -> Result<Vec<u8>, ApiError> {
        self.api.get_bytes(url, secs(timeout::BANNER_IMAGE))
    }

    /// Một vòng `_sync()` của `sync_app_data`, gồm hai luồng chạy nối tiếp:
    ///
    /// 1. Lấy `app_config.json`. Lỗi mạng thì bỏ qua im lặng. Nếu cấu hình báo có bản mới thì DỪNG LUÔN
    ///    (không lấy số dư).
    /// 2. Nếu đã đăng nhập và có token: gọi `login.php {lang}` để lấy số dư.
    ///
    /// Mỗi kết quả được đưa ra qua `emit` ngay khi có, để giao diện cập nhật sớm.
    pub fn run_sync(&self, req: &SyncRequest, mut emit: impl FnMut(SyncEvent)) {
        if let Ok(cfg) = self.fetch_config() {
            let locked = update_required(&cfg).is_some();
            emit(SyncEvent::Config(cfg));
            if locked {
                return;
            }
        }
        if req.logged_in
            && !req.token.is_empty()
            && let Ok(response) = self.fetch_balance(&req.token, req.lang)
        {
            emit(SyncEvent::Balance { token: req.token.clone(), response });
        }
    }
}

impl Default for Service {
    fn default() -> Self {
        Service::new()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{
        consts::{UA_API, UA_SHORT},
        testutil::{MockServer, Reply},
    };

    fn service(server: &MockServer) -> Service {
        Service::with_api(ApiClient::new_no_proxy(&server.base))
    }

    #[test]
    fn password_login_sends_email_password_lang_in_python_order() {
        let server = MockServer::start(|_| Reply::json(200, r#"{"status": "success"}"#));
        let req = LoginRequest {
            email: "a+b@x.com".into(),
            password: Some("p w".into()),
            lang: Lang::En,
            bearer: String::new(),
        };
        service(&server).login(&req).unwrap();
        let r = &server.requests()[0];
        assert_eq!(r.path, "/login.php");
        assert_eq!(r.body, "email=a%2Bb%40x.com&password=p+w&lang=EN");
        assert_eq!(r.header("authorization"), None);
        assert_eq!(r.header("user-agent"), Some(UA_API));
    }

    #[test]
    fn token_login_sends_only_email_and_lang_with_bearer() {
        let server = MockServer::start(|_| Reply::json(200, "{}"));
        let req = LoginRequest { email: "u@x.com".into(), password: None, lang: Lang::Vi, bearer: "jwt".into() };
        service(&server).login(&req).unwrap();
        let r = &server.requests()[0];
        assert_eq!(r.body, "email=u%40x.com&lang=VI");
        assert_eq!(r.header("authorization"), Some("Bearer jwt"));
    }

    #[test]
    fn deduct_balance_payload() {
        let server = MockServer::start(|_| Reply::json(200, "{}"));
        service(&server).deduct("tok", "lr_c1").unwrap();
        let r = &server.requests()[0];
        assert_eq!(r.path, "/deduct_balance.php");
        assert_eq!(r.body, "tool_key=lr_c1");
        assert_eq!(r.header("authorization"), Some("Bearer tok"));
    }

    #[test]
    fn nle_conversion_posts_mode_and_file_data_to_the_endpoint_of_that_mode() {
        let server = MockServer::start(|_| Reply::json(200, r#"{"status": "success"}"#));
        let svc = service(&server);
        svc.convert_nle("tok", NleMode::CapCutToFcp7, r#"{"a": "é"}"#).unwrap();
        svc.convert_nle("tok", NleMode::Fcp7ToCapCut, "<xmeml/>").unwrap();
        let reqs = server.requests();
        assert_eq!(reqs[0].path, "/capcut_to_fcp7.php");
        assert_eq!(reqs[0].body, "mode=capcut_to_fcp7&file_data=%7B%22a%22%3A+%22%C3%A9%22%7D");
        assert_eq!(reqs[1].path, "/fcp7_to_capcut.php");
        assert_eq!(reqs[1].body, "mode=fcp7_to_capcut&file_data=%3Cxmeml%2F%3E");
        assert!(reqs.iter().all(|r| r.header("authorization") == Some("Bearer tok")));
    }

    #[test]
    fn charge_returns_the_deduction_on_success() {
        let server = MockServer::start(|_| {
            Reply::json(
                200,
                r#"{"status": "success", "new_gold": 9, "new_coin": 4, "gold_deducted": 1, "coin_deducted": 0}"#,
            )
        });
        let d = service(&server).charge("tok", "opt").unwrap();
        assert_eq!(d, Deduction { new_gold: Some(9), new_coin: Some(4), gold_deducted: 1, coin_deducted: 0 });
        let r = &server.requests()[0];
        assert_eq!((r.path.as_str(), r.body.as_str()), ("/deduct_balance.php", "tool_key=opt"));
    }

    #[test]
    fn charge_reports_server_rejection_with_its_message() {
        let server = MockServer::start(|_| Reply::json(200, r#"{"status": "error", "message": "Không đủ số dư"}"#));
        assert_eq!(service(&server).charge("tok", "opt"), Err(PayError::Rejected(Some("Không đủ số dư".into()))));

        // HTTP 4xx có thân JSON vẫn là phản hồi của server; thiếu "message" thì để giao diện hiện lỗi chung
        let server = MockServer::start(|_| Reply::json(402, r#"{"status": "error"}"#));
        assert_eq!(service(&server).charge("tok", "opt"), Err(PayError::Rejected(None)));
        let server = MockServer::start(|_| Reply::json(200, "{}"));
        assert_eq!(service(&server).charge("tok", "opt"), Err(PayError::Rejected(None)));
    }

    #[test]
    fn charge_reports_connection_failures() {
        let server = MockServer::start(|_| Reply::json(500, "boom"));
        assert!(matches!(service(&server).charge("tok", "opt"), Err(PayError::Connection(_))));
        let dead = Service::with_api(ApiClient::new_no_proxy("http://127.0.0.1:1"));
        assert!(matches!(dead.charge("tok", "opt"), Err(PayError::Connection(_))));
    }

    #[test]
    fn log_usage_payload_uses_python_json_dumps() {
        let server = MockServer::start(|_| Reply::json(200, "{}"));
        service(&server).log_usage("tok", "Build List", &json!({"extensions": [".JPG", ".ARW"]}), 1, 0).unwrap();
        let r = &server.requests()[0];
        assert_eq!(r.path, "/log_usage.php");
        // details = '{"extensions": [".JPG", ".ARW"]}' (có khoảng trắng sau dấu phẩy và dấu hai chấm)
        assert_eq!(
            r.body,
            "tool_name=Build+List&details=%7B%22extensions%22%3A+%5B%22.JPG%22%2C+%22.ARW%22%5D%7D&gold_deducted=1&coin_deducted=0"
        );
    }

    #[test]
    fn report_language_and_balance_send_only_lang() {
        let server = MockServer::start(|_| Reply::json(200, "{}"));
        let svc = service(&server);
        svc.report_language("tok", Lang::Cn).unwrap();
        svc.fetch_balance("tok", Lang::Vi).unwrap();
        let reqs = server.requests();
        assert_eq!(reqs[0].body, "lang=CN");
        assert_eq!(reqs[1].body, "lang=VI");
        assert!(reqs.iter().all(|r| r.path == "/login.php" && r.header("authorization") == Some("Bearer tok")));
    }

    #[test]
    fn sync_fetches_config_then_balance() {
        let server = MockServer::start(|r| match r.path.as_str() {
            "/app_config.json" => Reply::json(200, r#"{"latest_version": "0.0.1", "costs": {"nle": 7}}"#),
            "/login.php" => Reply::json(200, r#"{"status": "success", "gold": 3, "coin": 0, "coin_expiry": null}"#),
            _ => Reply::json(404, "{}"),
        });
        let mut events = Vec::new();
        let req = SyncRequest { token: "tok".into(), lang: Lang::En, logged_in: true };
        service(&server).run_sync(&req, |e| events.push(e));

        assert_eq!(events.len(), 2);
        assert!(matches!(&events[0], SyncEvent::Config(c) if c["costs"]["nle"] == 7));
        match &events[1] {
            SyncEvent::Balance { token, response } => {
                assert_eq!(token, "tok");
                assert_eq!(response["gold"], 3);
            }
            other => panic!("unexpected {other:?}"),
        }
        let reqs = server.requests();
        assert_eq!(reqs[0].method, "GET");
        assert_eq!(reqs[0].header("user-agent"), Some(UA_SHORT));
        assert_eq!(reqs[1].body, "lang=EN");
    }

    #[test]
    fn sync_stops_after_config_when_update_is_available() {
        let server = MockServer::start(|r| match r.path.as_str() {
            "/app_config.json" => Reply::json(200, r#"{"latest_version": "9.9"}"#),
            _ => Reply::json(200, "{}"),
        });
        let mut events = Vec::new();
        let req = SyncRequest { token: "tok".into(), lang: Lang::Vi, logged_in: true };
        service(&server).run_sync(&req, |e| events.push(e));
        assert_eq!(events.len(), 1);
        assert!(server.requests_to("/login.php").is_empty(), "có bản mới thì không lấy số dư");
    }

    #[test]
    fn sync_skips_balance_when_logged_out_and_survives_config_failure() {
        let server = MockServer::start(|r| match r.path.as_str() {
            "/app_config.json" => Reply::json(500, "boom"),
            _ => Reply::json(200, r#"{"status": "success", "gold": 1, "coin": 0, "coin_expiry": null}"#),
        });
        let svc = service(&server);

        // Chưa đăng nhập: lấy cấu hình hỏng, không có gì để phát ra, không gọi login.php.
        let mut events = Vec::new();
        svc.run_sync(&SyncRequest { token: String::new(), lang: Lang::Vi, logged_in: false }, |e| events.push(e));
        assert!(events.is_empty());
        assert!(server.requests_to("/login.php").is_empty());

        // Đã đăng nhập: cấu hình lỗi vẫn không chặn việc lấy số dư (luồng 2 độc lập).
        svc.run_sync(&SyncRequest { token: "tok".into(), lang: Lang::Vi, logged_in: true }, |e| events.push(e));
        assert_eq!(events.len(), 1);
        assert!(matches!(events[0], SyncEvent::Balance { .. }));
    }

    #[test]
    fn fetch_image_returns_bytes() {
        let server = MockServer::start(|_| Reply::json(200, "PNGDATA"));
        let bytes = service(&server).fetch_image(&format!("{}/banner.png", server.base)).unwrap();
        assert_eq!(bytes, b"PNGDATA");
        assert_eq!(server.requests()[0].header("user-agent"), Some(UA_SHORT));
    }
}
