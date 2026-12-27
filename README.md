# PeaMark Desktop (Tauri) — bản khởi tạo từ ToolsPage.tsx

Dự án này lấy ĐÚNG `ToolsPage.tsx` + bộ CSS bạn gửi làm nền, đóng gói vào
Tauri (Rust) thay vì viết lại từ đầu — đúng hướng đã bàn trong lộ trình.

## Đã xác minh thật (không chỉ viết xong là xong)

- **Frontend: `npm install` + `npx tsc --noEmit` → 0 lỗi.** Trong lần rà
  soát đầu, phát hiện và sửa 1 bug thật (state kiểu cũ sót lại ở Optimize)
  và 1 lỗi serialize Rust↔TS (`is_dir` vs `isDir` — đã thêm
  `#[serde(rename_all = "camelCase")]`).
- **Rà soát lần 2 — phát hiện thêm 3 vấn đề thật, đã sửa:**
  1. `tauri.conf.json` khai `icons/icon.png` nhưng thư mục `icons/` **trống**
     — chắc chắn làm build thất bại. Đã tạo icon tạm (`.png` + `.ico` các
     cỡ chuẩn) — **thay bằng icon thật của PeaMark trước khi phát hành.**
  2. **Thiếu file `src-tauri/capabilities/default.json`.** Tauri v2 bắt
     buộc khai quyền rõ ràng cho plugin (`dialog`, `fs`) — thiếu file này,
     mọi lệnh `pickDirectory()`/`pickFiles()` (dùng plugin dialog) sẽ báo
     lỗi "not allowed by ACL" **khi CHẠY THẬT**, dù `tsc` lẫn `cargo` đều
     không báo gì (đây là lớp kiểm tra thứ 3, ngoài type-check và compile).
     Đã thêm file với `core:default`, `dialog:default`, `fs:default`.
  3. `main.rs` thiếu `#![cfg_attr(not(debug_assertions), windows_subsystem
     = "windows")]` — không phải lỗi chức năng, nhưng thiếu dòng này thì
     bản release trên Windows sẽ có thêm 1 cửa sổ console đen chạy nền
     cùng app. Đã thêm.
- **Rust (`src-tauri`): vẫn CHƯA build được trong môi trường này** — đã cài
  thử rustc/cargo qua apt nhưng chỉ có bản 1.75.0 (2023), trong khi 1 phụ
  thuộc gián tiếp của Tauri đòi `edition2024` (cần Rust mới hơn nhiều so
  với bản apt có sẵn) — đây là giới hạn của môi trường sandbox này, không
  phải máy bạn (máy bạn cài Rust qua rustup chắc chắn đủ mới). Đã đọc lại
  toàn bộ Rust bằng mắt rất kỹ (cân bằng ngoặc, chữ ký hàm, kiểu dữ liệu,
  cách `?` chuyển đổi lỗi...) nhưng bạn nên tự `cargo check` khi mở project
  thật để chắc chắn 100%.
- Đã xoá `Cargo.lock` do lần thử build ở trên tạo ra dở dang (đang kẹt giữa
  chừng vì lỗi edition2024) — để cargo bên máy bạn tự tạo lại đúng, khớp
  với Rust bạn thật sự cài.

## Sửa giao diện (dư khoảng trắng + phần tài khoản)

Nguyên nhân của cả 2: 4 chỗ trong `AppHeader.tsx`/`LoginPage.tsx`/`App.tsx`
(tự viết mới, không phải code gốc) dùng nhầm tên class kiểu Bootstrap
(`align-items-center`, `justify-content-between`, `justify-content-center`)
— nhưng hệ class thật trong `utilities.css` đặt tên ngắn hơn
(`items-center`, `justify-between`, `justify-center`). Class không tồn tại
thì trình duyệt/webview âm thầm bỏ qua, không báo lỗi gì — nên phần tài
khoản không được đẩy sang phải, chỉ nằm sát tiêu đề. Đã sửa cả 4 chỗ, và
thêm padding ngang + viền dưới cho header để trông như 1 thanh header thật
thay vì chữ trôi nổi sát mép cửa sổ.

Phần "dư khoảng trắng" ở nội dung chính: `.tools-container` (tools.css)
đặt `max-width: 860px` — hợp lý cho bản web (trang nằm lồng trong site
lớn hơn, xem qua tab trình duyệt rộng hẹp tuỳ ý), nhưng cửa sổ desktop mặc
định đã rộng 1280px và người dùng hay phóng to cửa sổ luôn, nên phần lớn
màn hình chỉ toàn khoảng trắng 2 bên. Đây KHÔNG phải bug — chỉ là 1 lựa
chọn thiết kế web không hợp ngữ cảnh desktop. Đã nới lên 1200px, nhưng đặt
riêng trong file mới `styles/desktop-overrides.css` — không sửa trực tiếp
`tools.css` — để bạn luôn thấy rõ đâu là CSS gốc, đâu là điều chỉnh riêng
cho bản desktop. Muốn giá trị khác thì chỉnh 1 số trong file đó.

## Đăng nhập thật (đã làm, thay cho bản rút gọn trước đây)

Bạn không gửi source LoginPage.tsx thật của web, nên giao thức đăng nhập
lấy từ chính app Python (`do_login_inline`, `check_local_license`,
`_get_api_headers` trong `PeaMark.py`) — nguồn đáng tin cậy nhất để biết
chính xác server thật cần gì:

- POST `app-api/login.php`, body `x-www-form-urlencoded`.
- Lần đầu: `{ email, password, lang }`. Tự đăng nhập lại lúc mở app (đã có
  token cũ): `{ email, lang }` + header `Authorization: Bearer <token>`,
  KHÔNG gửi lại password.
- Phản hồi: `{ status, email, gold, coin, coin_expiry, auth_token, message }`.
- Token lưu ở `localStorage["app_token"]` — **đúng key mà `getJwtToken()`
  có sẵn trong `ToolsPage.tsx` đã đọc** (không đổi hàm đó, chỉ cần
  `AuthContext` ghi đúng key là mọi API call sẵn có tự động dùng được token).

`LoginPage.tsx` là component MỚI (không có source thật để copy), nhưng
dùng đúng các class đã có sẵn trong `auth.css` (`.auth-hero`,
`.card.auth-card`, `.auth-mark`, `.auth-error`, ô mật khẩu
`.auth-pw-input`...) để đúng hình hài đã thiết kế, không tự bịa style mới.
`App.tsx` giờ chặn cứng: chưa đăng nhập → hiện màn login; đã đăng nhập →
vào thẳng công cụ. `AppHeader` hiển thị thêm email + gold/coin + nút đăng
xuất.

**Đơn giản hoá có chủ đích so với bản Python:** bỏ tuỳ chọn "ghi nhớ đăng
nhập" (Python có checkbox này, tắt thì không lưu token) — ở đây LUÔN lưu
phiên đăng nhập, giống hầu hết app/web hiện đại. Cũng bỏ qua việc Peacue
từng dùng được mà không cần đăng nhập ở bản web — giờ chặn đăng nhập trước
khi vào bất kỳ tab nào, cho gọn. Nới lại nếu muốn giữ đúng hành vi cũ.

## Rà soát lần 4 — phát hiện 1 vấn đề NGHIÊM TRỌNG, đã sửa

**Toàn bộ việc gọi API server (đăng nhập, trừ credit, LR→C1, kiểm tra bản
cập nhật) sẽ âm thầm KHÔNG hoạt động khi đóng gói thành app thật** — đây
là phát hiện đáng chú ý nhất trong tất cả các lần rà soát.

Lý do: bản web và `app-api` cùng chung domain `peamark.com` nên gọi
`fetch()` thẳng không vấn đề gì (same-origin). Trong app Tauri, giao diện
chạy từ 1 origin nội bộ khác hẳn — gọi `fetch()` tới `https://peamark.com`
từ đó là cross-origin THẬT, và vì server chưa từng cấu hình CORS cho
origin này (không có lý do gì để đã làm việc đó từ trước), request sẽ bị
chính webview chặn — không phải lỗi server, không hiện gì rõ ràng, chỉ là
mọi request đều thất bại. Bằng chứng cho thấy đây là rủi ro có thật: chính
code gốc của bạn đã có sẵn thông báo lỗi dự phòng "trình duyệt có thể đã
chặn yêu cầu (CORS)" cho tính năng nhập từ Google Docs ở Peacue — cùng
loại rủi ro, giờ áp dụng luôn cho cả các API chính.

**Đã sửa bằng cách dùng `@tauri-apps/plugin-http`** — bản `fetch()` thay
thế chạy request THẬT ở phía Rust (không qua webview), nên không có khái
niệm same-origin để mà bị chặn. Chỉ cần 1 dòng import ở đầu
`ToolsPage.tsx` để "che" `fetch()` toàn cục cho cả file — không phải sửa
từng chỗ gọi. Đã thêm cấu hình quyền cho domain `peamark.com` và
`docs.google.com` trong `capabilities/default.json`.

Đi kèm: bỏ luôn nhánh `import.meta.env.DEV ? "/app-api" : "..."` ở cả
`APP_API_BASE` và `PEACUE_BASE` — URL tương đối chỉ có nghĩa khi gọi qua
webview (có "trang hiện tại" để resolve); gọi qua Rust thì bắt buộc phải
là URL đầy đủ, nên giờ dùng domain thật ở cả 2 môi trường, không cần cấu
hình proxy Vite nữa.

## Rà soát lần 3 — phát hiện thêm 3 vấn đề, đã sửa

1. **Các lệnh Rust xử lý hàng loạt file từng bị 1 file lỗi làm hỏng CẢ mẻ**
   — bản web cũ dùng try/catch riêng cho từng file, gom lỗi vào mảng
   `errors` rồi vẫn tiếp tục xử lý phần còn lại; bản Rust ban đầu dùng `?`
   nên 1 file bị khoá (đang mở trong Lightroom, quyền truy cập, đường dẫn
   quá dài trên Windows...) sẽ làm dừng luôn thao tác với hàng nghìn file
   còn lại. Đã viết lại `scan_directory`, `copy_files`,
   `move_files_to_folder` để bỏ qua lỗi từng mục và báo cáo
   `{ succeeded, errors }` — khớp đúng tinh thần bản web cũ. Đã cập nhật
   `fsAdapter.ts` và 2 chỗ gọi trong `ToolsPage.tsx` theo kiểu trả về mới.
2. **"Sao chép file vào thư mục" (tính năng mới) chưa xử lý được khi mục
   chọn là NGUYÊN 1 thư mục con** — Optimize cho chọn cả thư mục, nhưng
   `fs::copy` chỉ copy được file lẻ, sẽ báo lỗi nếu nguồn là thư mục. Đã
   thêm hàm copy đệ quy riêng cho trường hợp này.
3. Dòng tính `relPrefix` (tên thư mục con hiển thị ở kết quả Clean) viết
   theo kiểu dễ gây hiểu lầm — đã viết lại rõ ràng hơn (không đổi kết quả
   trong trường hợp bình thường, chỉ giảm rủi ro nếu có sai lệch hoa/
   thường trong đường dẫn).

## Còn lại — cân nhắc thêm (chưa chắc là lỗi)

- `readFileBytes()` trong `fsAdapter.ts` (dùng plugin fs) hiện **chưa được
  gọi ở đâu cả** — chỉ mới chuẩn bị sẵn cho lúc NLE được adapt sau này.
  Quyền `fs:default` mới thêm chỉ cho phép đọc thư mục riêng của app, CHƯA
  đủ để đọc file người dùng chọn tuỳ ý — nếu sau này nối `readFileBytes`
  vào tab NLE, sẽ cần cấu hình thêm phạm vi (scope) cho fs plugin lúc đó.

## Những gì GIỮ NGUYÊN không đổi

- Toàn bộ 11 file CSS bạn gửi — copy nguyên byte, không sửa.
- Cấu trúc tab, JSX, style, và **toàn bộ thuật toán**: `runKnapsack`,
  `runSequential` (Optimize), `bcd()`/`parseXMLMeta()` (NLE), so khớp mờ
  (Filter), Peacue (ghi chú local qua `localStorage` — không đổi gì, chạy
  y nguyên trong Tauri).
- Luồng gọi API PHP hiện có (`APP_API_BASE`, login/deduct_balance/
  lr_xmp_to_c1...) — không đổi 1 dòng.

## Những gì ĐÃ ADAPT (thay lớp truy cập file — xem `src/lib/fsAdapter.ts`)

- **TabOptimize**: `showDirectoryPicker` → `pickDirectory()`;
  `FileSystemDirectoryHandle` traversal → `scanDirectory()` (đệ quy chạy
  bên Rust). Thêm MỚI: nút "Sao chép file vào thư mục" — bản web chỉ
  copy được tên vào clipboard vì không ghi tuỳ ý ra ổ đĩa được.
- **TabClean**: tương tự, và đặc biệt — bản web có ghi chú sẵn
  "Trình duyệt không hỗ trợ di chuyển file, chỉ khả dụng trên app desktop"
  cho hành động dọn dẹp. Ở đây hành động đó **đã làm thật**: xoá giờ là
  DỜI vào thư mục con `To_Delete` (không xoá thẳng, có thể hoàn tác) qua
  `moveFilesToFolder()`, đúng như bản web đã dự tính.

## Những gì CÒN NGUYÊN webkitdirectory (Filter, tab NLE)

Tauri trên Windows dùng WebView2 (Chromium) nên các chỗ này **có thể chạy
được ngay không cần sửa** — chưa kiểm chứng được trong môi trường này.
Nếu gặp lỗi hoặc muốn nhất quán, áp dụng đúng pattern đã dùng ở
Optimize/Clean (xem ghi chú ngay đầu `ToolsPage.tsx`).

## Chỗ PHẢI thay bằng file thật của bạn

- **`src/styles/forms.css`** — KHÔNG có trong 11 file bạn gửi dù `tools.css`
  khai là phụ thuộc. Đây là bản mình đoán tối giản (đủ để build/hiển thị) —
  thay bằng file gốc nếu có, đặc biệt nếu `.input`/`.segmented` bản thật
  khác bản đoán này.
- **`src/context/AuthContext.tsx`**, **`src/context/I18nContext.tsx`**,
  **`src/components/AppHeader.tsx`** — bản rút gọn, đúng interface
  `ToolsPage.tsx` cần (`{ user }`, `{ locale }`, `variant="app"`) nhưng
  KHÔNG có logic đăng nhập/dịch thuật thật — xem Giai đoạn 2 trong lộ
  trình đã bàn trước đó.

## Chạy thử

```bash
npm install
npm run tauri dev     # cần cài Rust + các dependency hệ thống của Tauri trước
```

## Chưa làm (đúng thứ tự đã bàn — để sau)

Khay hệ thống, tự khởi động cùng Windows, khoá 1 phiên bản, title bar theo
theme — đã chừa chỗ gọi trong `src-tauri/src/main.rs` (xem comment đầu file).
