//! Lớp gọi API `app-api` (tương đương `api_post` của bản Python).
//!
//! Quy ước giữ nguyên:
//! - POST `application/x-www-form-urlencoded` (UTF-8) tới `{base}/{endpoint}`.
//! - JWT đi trong header `Authorization: Bearer ...`; mọi request POST mang `User-Agent` kiểu trình duyệt.
//! - HTTP 4xx (vd. 401 "Invalid token") vẫn mang body `{"status": "error", "message": ...}` nên được trả về như
//!   một phản hồi bình thường; HTTP 5xx, lỗi mạng, timeout và body không phải JSON thì trả lỗi cho nơi gọi.

use std::{fmt, time::Duration};

use serde_json::Value;

use crate::{
    consts::{UA_API, UA_SHORT},
    pycompat,
};

/// Giới hạn đọc body. Phản hồi của `c1_to_xmp.php` có thể rất lớn (nhiều file XMP trong một lô).
const MAX_BODY_BYTES: u64 = 512 * 1024 * 1024;

#[derive(Debug)]
pub enum ApiError {
    /// Máy chủ trả mã HTTP lỗi mà body không phải JSON dùng được (hoặc mã 5xx).
    Http(u16),
    /// Không kết nối được, hết thời gian chờ, TLS lỗi...
    Network(String),
    /// Phản hồi 2xx nhưng không phải JSON hợp lệ.
    Decode(String),
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ApiError::Http(code) => write!(f, "HTTP Error {code}"),
            ApiError::Network(e) => write!(f, "{e}"),
            ApiError::Decode(e) => write!(f, "Phản hồi không phải JSON hợp lệ: {e}"),
        }
    }
}

impl std::error::Error for ApiError {}

#[derive(Clone)]
pub struct ApiClient {
    agent: ureq::Agent,
    base: String,
}

impl ApiClient {
    /// Dùng proxy theo biến môi trường và (trên Windows) theo cài đặt proxy của hệ thống, giống `urllib`.
    pub fn new(base: impl Into<String>) -> ApiClient {
        Self::build(base.into(), true)
    }

    /// Không dùng proxy (phục vụ test với máy chủ giả trên 127.0.0.1).
    pub fn new_no_proxy(base: impl Into<String>) -> ApiClient {
        Self::build(base.into(), false)
    }

    fn build(base: String, use_system_proxy: bool) -> ApiClient {
        let mut cfg = ureq::Agent::config_builder().http_status_as_error(false);
        if !use_system_proxy {
            cfg = cfg.proxy(None);
        }
        let agent: ureq::Agent = cfg.build().into();
        ApiClient { agent, base: base.trim_end_matches('/').to_string() }
    }

    pub fn base(&self) -> &str {
        &self.base
    }

    /// `api_post(endpoint, payload, headers, timeout)`. `token` rỗng thì không gửi header `Authorization`.
    pub fn post(
        &self,
        endpoint: &str,
        form: &[(&str, &str)],
        token: &str,
        timeout: Duration,
    ) -> Result<Value, ApiError> {
        let url = format!("{}/{}", self.base, endpoint);
        let body = pycompat::form_urlencode(form);

        let mut req = self
            .agent
            .post(url.as_str())
            .header("User-Agent", UA_API)
            .content_type("application/x-www-form-urlencoded");
        if !token.is_empty() {
            req = req.header("Authorization", format!("Bearer {token}"));
        }
        // Giống `urlopen(timeout=...)`: timeout áp cho từng thao tác kết nối/đọc/ghi chứ không phải tổng thời gian,
        // nên lô lớn (timeout 180 giây) không bị cắt giữa chừng khi đường truyền chậm.
        let resp = req
            .config()
            .timeout_resolve(Some(timeout))
            .timeout_connect(Some(timeout))
            .timeout_per_read(Some(timeout))
            .timeout_per_write(Some(timeout))
            .build()
            .send(body)
            .map_err(|e| ApiError::Network(e.to_string()))?;

        let status = resp.status().as_u16();
        let bytes = read_body(resp)?;
        interpret_post(status, &bytes)
    }

    /// GET một file JSON công khai (vd. `app_config.json`) kèm `User-Agent` ngắn như bản Python.
    pub fn get_json(&self, path: &str, timeout: Duration) -> Result<Value, ApiError> {
        let url = format!("{}/{}", self.base, path);
        let (status, bytes) = self.get(&url, UA_SHORT, timeout)?;
        if !(200..300).contains(&status) {
            return Err(ApiError::Http(status));
        }
        parse_json(&bytes)
    }

    /// GET nhị phân từ URL tuyệt đối (ảnh nền banner...). Mã khác 2xx là lỗi.
    pub fn get_bytes(&self, url: &str, timeout: Duration) -> Result<Vec<u8>, ApiError> {
        let (status, bytes) = self.get(url, UA_SHORT, timeout)?;
        if !(200..300).contains(&status) {
            return Err(ApiError::Http(status));
        }
        Ok(bytes)
    }

    fn get(&self, url: &str, user_agent: &str, timeout: Duration) -> Result<(u16, Vec<u8>), ApiError> {
        let resp = self
            .agent
            .get(url)
            .header("User-Agent", user_agent)
            .config()
            .timeout_resolve(Some(timeout))
            .timeout_connect(Some(timeout))
            .timeout_per_read(Some(timeout))
            .timeout_per_write(Some(timeout))
            .build()
            .call()
            .map_err(|e| ApiError::Network(e.to_string()))?;
        let status = resp.status().as_u16();
        Ok((status, read_body(resp)?))
    }
}

fn read_body(resp: ureq::http::Response<ureq::Body>) -> Result<Vec<u8>, ApiError> {
    let mut body = resp.into_body();
    body.with_config().limit(MAX_BODY_BYTES).read_to_vec().map_err(|e| ApiError::Network(e.to_string()))
}

fn parse_json(bytes: &[u8]) -> Result<Value, ApiError> {
    let text = std::str::from_utf8(bytes).map_err(|e| ApiError::Decode(e.to_string()))?;
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

/// Quy tắc của `api_post`: 2xx -> phải là JSON; 5xx -> lỗi; 4xx (và mã khác) -> nếu body là JSON thì trả về, không thì lỗi.
fn interpret_post(status: u16, bytes: &[u8]) -> Result<Value, ApiError> {
    if (200..300).contains(&status) {
        return parse_json(bytes);
    }
    if status >= 500 {
        return Err(ApiError::Http(status));
    }
    parse_json(bytes).map_err(|_| ApiError::Http(status))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use serde_json::json;

    use super::*;
    use crate::testutil::{MockServer, Reply};

    const T: Duration = Duration::from_secs(5);

    #[test]
    fn post_sends_form_user_agent_and_bearer() {
        let server = MockServer::start(|_| Reply::json(200, r#"{"status": "success"}"#));
        let api = ApiClient::new_no_proxy(&server.base);

        let res = api.post("login.php", &[("email", "a+b@x.com"), ("lang", "VI")], "tok.en", T).unwrap();
        assert_eq!(res["status"], "success");

        let reqs = server.requests();
        assert_eq!(reqs.len(), 1);
        let r = &reqs[0];
        assert_eq!(r.method, "POST");
        assert_eq!(r.path, "/login.php");
        assert_eq!(r.header("user-agent"), Some(UA_API));
        assert_eq!(r.header("authorization"), Some("Bearer tok.en"));
        assert_eq!(r.header("content-type"), Some("application/x-www-form-urlencoded"));
        assert_eq!(r.body, "email=a%2Bb%40x.com&lang=VI");
    }

    #[test]
    fn post_without_token_has_no_authorization_header() {
        let server = MockServer::start(|_| Reply::json(200, "{}"));
        let api = ApiClient::new_no_proxy(&server.base);
        api.post("login.php", &[("lang", "EN")], "", T).unwrap();
        assert_eq!(server.requests()[0].header("authorization"), None);
    }

    #[test]
    fn http_4xx_with_json_body_is_a_normal_response() {
        let server = MockServer::start(|_| Reply::json(401, r#"{"status": "error", "message": "Invalid token"}"#));
        let api = ApiClient::new_no_proxy(&server.base);
        let res = api.post("login.php", &[], "t", T).unwrap();
        assert_eq!(res["message"], "Invalid token");
    }

    #[test]
    fn http_4xx_without_json_body_is_an_error() {
        let server = MockServer::start(|_| Reply::json(404, "<html>Not found</html>"));
        let api = ApiClient::new_no_proxy(&server.base);
        assert!(matches!(api.post("x.php", &[], "", T), Err(ApiError::Http(404))));
    }

    #[test]
    fn http_5xx_is_an_error_even_with_json_body() {
        let server = MockServer::start(|_| Reply::json(500, r#"{"status": "error", "message": "boom"}"#));
        let api = ApiClient::new_no_proxy(&server.base);
        assert!(matches!(api.post("x.php", &[], "", T), Err(ApiError::Http(500))));
    }

    #[test]
    fn non_json_success_body_is_a_decode_error() {
        let server = MockServer::start(|_| Reply::json(200, "<b>Warning</b>: PHP notice"));
        let api = ApiClient::new_no_proxy(&server.base);
        assert!(matches!(api.post("x.php", &[], "", T), Err(ApiError::Decode(_))));
    }

    #[test]
    fn refused_connection_is_a_network_error() {
        // Mượn một cổng trống rồi đóng lại.
        let port = {
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            l.local_addr().unwrap().port()
        };
        let api = ApiClient::new_no_proxy(format!("http://127.0.0.1:{port}"));
        assert!(matches!(api.post("x.php", &[], "", T), Err(ApiError::Network(_))));
    }

    #[test]
    fn get_json_uses_short_user_agent() {
        let server = MockServer::start(|_| Reply::json(200, r#"{"latest_version": "0.0.1"}"#));
        let api = ApiClient::new_no_proxy(&server.base);
        let v = api.get_json("app_config.json", T).unwrap();
        assert_eq!(v, json!({"latest_version": "0.0.1"}));
        let r = &server.requests()[0];
        assert_eq!(r.method, "GET");
        assert_eq!(r.path, "/app_config.json");
        assert_eq!(r.header("user-agent"), Some(UA_SHORT));
    }

    #[test]
    fn get_json_rejects_error_status() {
        let server = MockServer::start(|_| Reply::json(403, r#"{"a": 1}"#));
        let api = ApiClient::new_no_proxy(&server.base);
        assert!(matches!(api.get_json("app_config.json", T), Err(ApiError::Http(403))));
    }
}
