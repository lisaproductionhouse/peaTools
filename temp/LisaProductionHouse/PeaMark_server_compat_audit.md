# Đối chiếu PeaTools (Rust) với hệ thống peamark.com mới

Cập nhật 2026-12-02 · PeaTools 0.0.1 · nguồn đối chiếu: `ROUTING_ARCHITECTURE.md` (bản mới, chủ dự án gửi 2026-12-01), `PeaMark_v74_client_api_contract.md`, `Schema v5_instructions.md` và mã nguồn `peamark-core` (`api.rs`, `service.rs`, `session.rs`, `models.rs`, `consts.rs`).

## Giới hạn của lần đối chiếu này
- Đây là đối chiếu trên giấy (tài liệu ↔ mã nguồn). Chưa gọi được máy chủ thật: công cụ tải web từ chối `https://peamark.com/app-api/app_config.json` và môi trường làm việc không ra được internet. Hành vi thật của PHP chỉ dựa vào tài liệu và các lần thử của chủ dự án.
- Chủ dự án đã build và chạy thử trên Windows (2026-12-01, màn hình thu phóng 125%): đăng nhập, số dư (666 Gold / 883 Xu), banner, trang Dung lượng đều đúng. Chưa biết đã thử công cụ nào có trừ phí.
- `ROUTING_ARCHITECTURE.md` mô tả cách Apache/PHP định tuyến, **không** mô tả JSON của API. Tên khoá JSON vẫn là phần "kế thừa từ v73, chưa đối chiếu với PHP" như đã ghi trong hợp đồng API.

## Client gọi những gì
| Địa chỉ dưới `https://peamark.com/app-api/` | Khi nào | Timeout | Có trong danh sách `app-api` của tài liệu mới |
| --- | --- | --- | --- |
| `login.php` (POST) | đăng nhập; tự đăng nhập bằng token; mỗi 60 giây (chỉ `lang`); đổi ngôn ngữ | 15 / 5 / 3 giây | có |
| `app_config.json` (GET) | mỗi 60 giây | 5 giây | có |
| `deduct_balance.php` | Dung lượng, Dọn dẹp, Tạo list khi giá > 0 | 10 giây | có |
| `log_usage.php` | sau mỗi thao tác (`tool_name`: `C1 to XMP`, `Build List`, `LR to C1`, `NLE Convert`, …) | 10 giây | có |
| `lr_xmp_to_c1.php` | LR → C1 | 15 giây | **không có** |
| `c1_to_xmp.php` | C1 → XMP | 180 giây | **không có** |
| `capcut_to_fcp7.php`, `fcp7_to_capcut.php` | NLE Convert | 180 giây | **không có** |
| `https://www.peamark.com/app-api/peamark.php` (mở trình duyệt) | trang nâng cấp, chỉ khi `update_url` trong `app_config.json` rỗng | — | **không có** |

Client không bao giờ gọi `account.php`, `user.php`, `download.php` (có trong danh sách của tài liệu mới). `jwt_auth.php`, `db_connect.php` là file include, không phải endpoint.

## Khớp với tài liệu mới
1. `app-api/` là thư mục hệ thống, `.htaccess` không rewrite nó (mục 3.2): các lời gọi đi thẳng vào file thật.
2. Header `Authorization` được giữ lại ngay đầu `peamark/.htaccess` (mục 3.2): `Authorization: Bearer <JWT>` tới được PHP. Khớp với việc đồng bộ 60 giây chạy được trong lần thử của chủ dự án.
3. Máy chủ nén gzip JSON (mục 5). Client dùng `ureq` 3.5.2 với tính năng `gzip` (mặc định) nên tự gửi `Accept-Encoding: gzip` và giải nén.
4. Tài liệu không mô tả chuyển hướng nào cho `/app-api` (http→https, www↔không www). Client gọi thẳng `https://peamark.com`.
5. Schema v5: `gold_balance`, `coin_balance` là `INT UNSIGNED`; `coin_expires_at` là `DATETIME` hoặc NULL, tức `coin_expiry` là chuỗi `YYYY-MM-DD HH:MM:SS` hoặc `null` (client bắt buộc khoá này có mặt, giá trị `null` thì được). `usage_logs.tool_name` tối đa 64 ký tự và `action_details` là JSON; client gửi `details` là chuỗi JSON hợp lệ (mã hoá như `json.dumps`).

## Chưa xác nhận được (không đoán)
1. **Bốn endpoint chuyển đổi và `peamark.php`** không có trong danh sách `app-api` của tài liệu (danh sách này giống bản mà hợp đồng API đã ghi nhận ngày 2026-11-21, khi đó chủ dự án xác nhận chúng nằm trong `app-api`). Đây là các công cụ trừ phí, nên là chỗ rủi ro nhất nếu đã đổi tên hoặc chuyển chỗ.
2. **Địa chỉ trang tải/nâng cấp**: tài liệu có `download.php` và `download_stats` có dòng `peaTools`, nhưng không có `peamark.php`. Client dùng `update_url` trong `app_config.json`, chỉ rơi về `peamark.php` (host `www.`) khi `update_url` rỗng.
3. **Tên khoá JSON** chưa kiểm với PHP, trừ những gì đã thấy chạy thật: `login.php` (`gold`, `coin`), `app_config.json` (`notifications`, ảnh nền banner). Chưa biết đã thử: `deduct_balance.php` (`new_gold`, `new_coin`, `gold_deducted`, `coin_deducted`), `log_usage.php`, bốn endpoint chuyển đổi, `coin_expiry` và `auth_token` (chức năng Ghi nhớ).
4. **Thông điệp khi token hết hạn / đăng nhập nơi khác**: client chỉ tự đăng xuất khi `message` đúng bằng `"Invalid token"`. `jwt_auth.php` mới có thể trả chữ khác.
5. **Định danh đăng nhập**: Schema cho phép `users.email` NULL (tài khoản chỉ có `username`); client chỉ gửi khoá `email`.
6. **Thông báo**: client đọc `notifications[]` với các khoá `is_active` (bắt buộc đúng), `text`, `link`, `bg_image`, `bg_color`, `text_color`, `style`, `duration`, `delay`. Bảng `admin_notifications` có `title`, `body`, `target`, `status`, `scheduled_at`; chưa rõ `app_config.json` vẫn là file tĩnh hay được sinh từ bảng này.
7. **Trang đăng ký**: nút Đăng ký và nút tên người dùng cùng mở `ACCOUNT_URL` (`https://peamark.com/settings`); chưa biết có địa chỉ đăng ký riêng không.
8. **Phía server (từ hợp đồng API)**: mỗi 60 giây client gọi `login.php` để làm mới số dư, nếu mỗi lần đó cập nhật `users.last_login_at` thì ghi bảng `users` rất thường xuyên; client chưa gửi `hwid` (cột `users.hwid` có sẵn).

## Lỗi giao diện tìm ra từ ảnh chụp Windows (đã sửa)
- **Hiện tượng** (cửa sổ mặc định 1120×740, Windows 125%): thẻ tài khoản ở đáy thanh bên bị cắt ở mép phải, nút ĐĂNG XUẤT chạy ra tận mép, nút đổi sáng/tối cạnh ô VI/EN/中文 bị cắt.
- **Nguyên nhân**: email dài (cắt theo 22 ký tự, vẫn rộng hơn chỗ trong thẻ) làm dòng tên rộng hơn thẻ; `egui` nới luôn bề rộng còn lại của vùng chứa (`Region::expand_to_include_rect`), nên nút Đăng xuất và hàng chọn ngôn ngữ (đo `available_width()` sau đó) bị đẩy ra ngoài. Số dư rất lớn (dòng Gold/Xu dài) gây đúng lỗi này kể cả với email ngắn.
- **Cách sửa** (`ui/sidebar.rs`): mọi chữ trong thẻ dùng `Label::truncate()` (cắt "…" theo bề rộng thật, rê chuột vẫn thấy email đầy đủ); hàng chọn ngôn ngữ tính bề rộng từ giá trị lấy trước khi vẽ thẻ; bỏ hàm `ellipsize` (đếm ký tự). Bài kiểm thử `sidebar_content_stays_inside_the_panel` vẽ thanh bên với 4 email (đến 53 ký tự, có dấu), số dư lớn nhất, 3 ngôn ngữ, hai chiều cao cửa sổ và trạng thái khách, rồi kiểm tra mọi hình vẽ nằm trong hai lề; bài này thất bại trên mã cũ và qua trên mã mới. Toàn bộ: fmt sạch, clippy sạch (mặc định và `check-windows`), 255 test core + 127 test app đều qua.
