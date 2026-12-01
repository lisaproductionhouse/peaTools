//! Hằng số dùng chung. Giá trị lấy nguyên từ `PeaTools.py` (bản Python) để luồng server giữ nguyên.

/// Tên hiển thị của ứng dụng: PeaTools (chủ dự án xác nhận ngày 2026-11-27; bản Python hiển thị "PeaMark").
pub const APP_NAME: &str = "PeaTools";

/// Phiên bản bản Rust: lấy từ `[workspace.package] version` (hiện là 0.0.1, app chưa production).
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Gốc của mọi endpoint PHP (`{API_BASE}/login.php`, `{API_BASE}/app_config.json`, ...).
pub const API_BASE: &str = "https://peamark.com/app-api";

/// Trang tải/nâng cấp. Mở khi có bản mới mà server không gửi `update_url`.
/// Theo `PeaMark_v74_client_api_contract.md`: đã xác nhận nằm trong `app-api`.
pub const WEB_LINK: &str = "https://www.peamark.com/app-api/peamark.php";

/// Trang tài khoản (nút Đăng ký, bấm tên người dùng). Chủ dự án cung cấp ngày 2026-11-27; bản Python dùng
/// `https://www.lisastud.io.vn/taikhoan.html`, địa chỉ này đã không còn đúng (xem `PeaMark_v74_client_api_contract.md`).
pub const ACCOUNT_URL: &str = "https://peamark.com/settings";

/// Muối XOR của file cấu hình cục bộ (giữ nguyên để đọc được `peamark_config.json` của bản Python).
pub const SECRET_SALT: &str = "LisaStudio_Secret_2026";

/// User-Agent cho mọi request POST tới `app-api` (host chặn UA mặc định của Python).
pub const UA_API: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64)";

/// User-Agent ngắn dùng khi GET `app_config.json` và tải ảnh nền banner (đúng như bản Python).
pub const UA_SHORT: &str = "Mozilla/5.0";

/// Chu kỳ đồng bộ nền (cấu hình + số dư): 60 giây.
pub const SYNC_INTERVAL_SECS: u64 = 60;

/// Timeout (giây) của từng loại request, giữ đúng như bản Python.
pub mod timeout {
    /// `api_post` mặc định (đăng nhập).
    pub const DEFAULT: u64 = 15;
    /// `deduct_balance.php` và `log_usage.php`.
    pub const DEDUCT: u64 = 10;
    /// GET `app_config.json` và `login.php` đồng bộ số dư định kỳ.
    pub const SYNC: u64 = 5;
    /// Báo đổi ngôn ngữ lên server.
    pub const LANG: u64 = 3;
    /// `c1_to_xmp.php` và các endpoint NLE. (`lr_xmp_to_c1.php` dùng `DEFAULT`: Python không truyền timeout.)
    pub const CONVERT: u64 = 180;
    /// Tải ảnh nền banner.
    pub const BANNER_IMAGE: u64 = 5;
}

/// Tên file cấu hình cục bộ.
pub const CONFIG_FILE_NAME: &str = "peamark_config.json";

/// Giá tool mặc định khi chưa tải được `app_config.json`.
pub const DEFAULT_COSTS: [(&str, f64); 6] =
    [("opt", 0.0), ("clean", 0.0), ("tools", 0.0), ("lr_c1", 1.0), ("c1_xmp", 1.0), ("nle", 5.0)];
