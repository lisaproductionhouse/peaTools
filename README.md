# PeaTools (bản Rust) — v0.0.1

Bản viết lại `PeaTools.py` (Python/CustomTkinter, v1.00) sang Rust cho Windows. Giao diện dùng **egui/eframe**
(vẽ bằng GPU, một tệp `.exe`, không cần cài thêm gì). Toàn bộ luồng nghiệp vụ và luồng kết nối máy chủ PHP
(`https://peamark.com/app-api`) giữ nguyên như bản Python.

## Build trên Windows

1. Cài Rust: https://rustup.rs (chọn toolchain `stable-x86_64-pc-windows-msvc`).
2. Cài **Visual Studio Build Tools** (workload "Desktop development with C++", gồm cả Windows SDK) nếu rustup chưa tự
   yêu cầu. Windows SDK cung cấp `rc.exe`, dùng để nhúng biểu tượng và thông tin phiên bản vào `PeaTools.exe`.
3. Trong thư mục này:

```powershell
cargo run --release -p peatools     # chạy thử
cargo build --release               # tạo target\release\PeaTools.exe (LTO mỏng, build nhanh vừa phải)
cargo build --profile dist          # tạo target\dist\PeaTools.exe (LTO đầy đủ: nhỏ và nhanh nhất, build lâu hơn) — bản gửi đi
cargo test --workspace              # chạy toàn bộ test (không cần mạng)
```

Bản build mặc định cần `VCRUNTIME140.dll` (Microsoft Visual C++ Redistributable), có sẵn trên hầu hết máy Windows 10/11
nhưng máy mới cài sạch có thể chưa có. Muốn `PeaTools.exe` chạy được ở mọi máy mà không cần cài thêm gì, build bản gửi đi
với thư viện C tĩnh (chưa bật sẵn trong dự án vì chưa thử được trên Windows; nếu `cargo` báo lỗi liên kết khi bật thì
báo lại):

```powershell
$env:RUSTFLAGS = "-C target-feature=+crt-static"
cargo build --profile dist
```

**Nhật ký lỗi**: ứng dụng ghi `%APPDATA%\PeaMark\peatools.log` (cạnh `peamark_config.json`) — mỗi lần mở một dòng
"PeaTools 0.0.1 khởi động", và các lỗi vốn chỉ in ra console ở bản Python (không tạo được khay, ghi Registry lỗi, ghi log
sử dụng lên server lỗi, lưu cấu hình lỗi, panic…). Bản phát hành không có cửa sổ console nên khi gặp sự cố hãy gửi file này
(chỉ có nội dung thông báo lỗi, không có mật khẩu hay token; quá 256 KiB thì được đổi tên thành `peatools.log.old`).

Thiếu `rc.exe` thì chương trình vẫn biên dịch và chạy được, nhưng `PeaTools.exe` không có biểu tượng và `cargo` in một
dòng `warning: PeaTools: không nhúng được biểu tượng/manifest vào .exe …`.

Nếu `cargo build` báo lỗi, hãy gửi nguyên văn lỗi để mình sửa (phần mã chỉ chạy trên Windows — khay hệ thống,
khởi động cùng Windows, khoá một bản chạy, hộp chọn thư mục, nhúng tài nguyên — chưa được biên dịch thử ở môi trường
Linux của mình, trừ phần kiểm tra kiểu bằng `cargo check -p peatools --features check-windows`).

## Cấu trúc

| Thư mục | Nội dung |
| --- | --- |
| `crates/peamark-core` | Thư viện không có giao diện: mã hoá cấu hình, gọi API PHP, phiên đăng nhập, đồng bộ số dư/cấu hình, đa ngôn ngữ, nhật ký chẩn đoán (`diag`), phép tính tương thích Python (`quote_plus`, `json.dumps`, …) và logic của các công cụ (`tools/space`, `tools/clean`, `tools/filter` (Tạo list), `tools/transfer` (Lọc file), `tools/convert`, `tools/preset`, `tools/c1sync`, `tools/nle`, `tools/pytext`). |
| `crates/peamark-app` | Ứng dụng egui (gói `peatools`, tệp chạy `PeaTools.exe`): thanh bên, đăng nhập, cài đặt, banner, hộp thoại, khay hệ thống, bảy trang công cụ theo thứ tự trên thanh bên: NLE Convert, Preset, C1 → XMP Mix, Tạo list, Lọc file, Dọn dẹp, Dung lượng (mở app là vào tab đầu tiên), việc chạy nền (`worker.rs`, `tools/`), cỡ và vị trí cửa sổ lúc mở (`window.rs`) và phần Windows (`platform/`: Explorer, hộp chọn thư mục/file, khay, biểu tượng, vùng làm việc của màn hình). |
| `crates/peamark-app/assets` | `PeaTools.ico` (biểu tượng do chủ dự án cung cấp; `build.rs` nhúng vào `.exe`, `platform/icon.rs` dùng lại cho cửa sổ, khay và logo thanh bên), `PeaTools.manifest` (nhận biết DPI từng màn hình, Windows 8–11), font và giấy phép. |

Một số tên bên trong vẫn là "PeaMark" như bản Python, có chủ ý, để người đang dùng bản cũ không mất dữ liệu: tệp cấu hình
`peamark_config.json` (bản Rust lưu ở `%APPDATA%\PeaMark\`, nếu chưa có thì đọc tệp của bản Python nằm cạnh `.exe` nên
không phải đăng nhập lại) và giá trị `PeaMark` trong khoá Run của "Khởi động cùng Windows" (bật ở bản nào cũng thay đúng
mục khởi động của bản kia). Mutex "chạy một bản" của bản Rust có tên riêng (`Global\PeaMark_RS_App_Mutex`) để hai bản
chạy song song được khi đối chiếu. Các tên này đổi được bất cứ lúc nào nếu bạn muốn.

## Tiến độ theo bước

| Bước | Nội dung | Trạng thái |
| --- | --- | --- |
| 1 | Khung ứng dụng, đăng nhập/đăng xuất, đồng bộ 60 giây, khoá cập nhật, banner, Sáng/Tối, VI/EN/CN, khay hệ thống | xong |
| 2 | Tab Dung lượng, Dọn dẹp, Lọc file (kèm trừ phí/ghi log sử dụng đúng luồng PHP) | xong |
| 2c | Tách "Tạo list" khỏi "Lọc file" thành tab riêng (nằm ngay trên Lọc file), mỗi tab có bộ đuôi file và log riêng, và đưa NLE Convert lên đầu thanh bên | xong |
| 2d | Tab Tạo list: chọn kiểu ngăn cách giữa các tên file (4 kiểu, mặc định mỗi file một hàng; từ 2l gộp lại còn 2 kiểu), nút TẠO LIST đổi tên thành XUẤT .TXT và thêm nút SAO CHÉP (chép danh sách vào clipboard); kiểm tra danh sách xuất ra nạp lại được làm danh sách lọc của tab Lọc file | xong |
| 2e | Tab Lọc file, nút THEO TXT: hiện hộp chọn file `.txt` ngay khi bấm nút (trước khi tạo `Selects` và quét RAW); huỷ thì không làm gì | xong, nút đã gỡ ở 2k |
| 2f | NLE Convert: timecode/fps đọc thẳng từ metadata `NonRealTimeMeta` nhúng trong file video khi không có sidecar (theo `ToolsPage.tsx`), bỏ `ffprobe` và KLV; ghi nhận SAO CHÉP vẫn tính phí | xong |
| 2g | Tab Lọc file, nút THEO THƯ MỤC: hiện hộp chọn thư mục ảnh khách ngay khi bấm nút (trước khi tạo `Selects` và quét RAW); huỷ thì không làm gì | xong, nút đã gỡ ở 2k |
| 2h | Tab Tạo list và Lọc file: mỗi tab có thư mục riêng (trước đó dùng chung một ô); từ 2k tab Lọc file dùng "thư mục nguồn" của Lọc & Sao chép | xong |
| 2i | NLE Convert (CapCut → FCP7): log từng clip video (timecode, fps, nguồn đọc được hoặc lý do phải dùng mặc định); đối chiếu bộ đọc metadata nhúng với một clip Sony A7C thật (có và không có sidecar) | xong |
| 2j | Tab Lọc file có thêm chế độ **Lọc & Sao chép** (học theo màn "Quản lý & Sao chép File RAW" của RAW Preset Toolkit, `tools/transfer`): thư mục nguồn, danh sách lọc tuỳ chọn (file `.txt` hoặc thư mục), kiểu khớp (100% cả tên lẫn đuôi / chỉ trùng tên), chọn đuôi file cần quét cùng ô đuôi khác, Sao chép hoặc Di chuyển, xử lý trùng tên (Ghi đè / Bỏ qua / Đổi tên giữ cả hai), kéo-thả thư mục và `.txt` vào cửa sổ. Khác màn gốc: không có ô thư mục đích, hộp chọn thư mục lưu chỉ hiện khi bấm BẮT ĐẦU | xong (chờ thử tay trên Windows, xem Bước 2) |
| 2k | Gỡ hẳn chế độ cũ **Lọc RAW → Selects** (ba nút THEO THƯ MỤC / THEO TXT / TỰ ĐỘNG QUÉT, thanh chọn chế độ, hộp xác nhận, báo cáo `Danh_sach_kiem_tra_lai.txt` và toàn bộ phần xử lý của chúng): nó chỉ là tập con của Lọc & Sao chép nên tab Lọc file chỉ còn **một luồng duy nhất**. Hàng "Đuôi file cần quét" đổi thành: ô **Tất cả** (không phân biệt đuôi, quét mọi file, chỉ điều kiện lọc quyết định) ngay trước `.arw` `.cr2` `.cr3` `.nef` `.raf` `.dng`, rồi ô **Đuôi khác** (gợi ý `jpg, png, mp4`; đuôi `.rw2` của Panasonic và các đuôi hãng khác gõ vào đây). Ô "Gồm cả thư mục con" chuyển xuống dưới ô thư mục nguồn. Bộ đuôi và gợi ý này đã đổi ở 2m | xong (chờ thử tay trên Windows, xem Bước 2) |
| 2l | Tab Tạo list: (1) gộp 4 kiểu định dạng danh sách cũ (mỗi file một hàng, dấu phẩy, dấu chấm phẩy, khoảng trắng) thành **2 kiểu**: **Dấu phân cách** (mặc định; ô nhập đi liền cho gõ ký tự hay chuỗi bất kỳ, mặc định dấu phẩy `,` không kèm khoảng trắng, ô trống bị từ chối trước khi trừ phí) và **Xuống dòng**; (2) thêm chế độ **Cây thư mục** bên cạnh **Danh sách file**: vẽ cây các file khớp đuôi (cả thư mục con, kiểu lệnh `tree`) ra `<tên thư mục>_tree.txt` hoặc chép vào clipboard, tính phí và ghi log y hệt danh sách file | xong (chờ thử tay trên Windows, xem Bước 2) |
| 2m | Hai tab Tạo list và Lọc file dùng **chung một hàng "Đuôi file cần quét"** (cùng một hàm vẽ và một kiểu dữ liệu, nên không thể lệch nhau): ô **Tất cả** đứng đầu (không phân biệt đuôi, chỉ theo điều kiện lọc hay thư mục), rồi `.arw` `.cr3` `.dng` `.jpeg` `.mp4` `.nef` `.png`, rồi ô **Đuôi khác** (gợi ý `cr2, mov, .txt`). Bỏ ô `.cr2` và `.raf` (cần thì gõ vào Đuôi khác); `.jpeg` chỉ khớp đúng `.jpeg`, muốn lấy `.jpg` thì gõ `jpg` ở Đuôi khác. Tab Tạo list có thêm **Tất cả** (liệt kê mọi file thường, bỏ file rác và hai file do chính công cụ này xuất). Hàng **Kiểu xuất** (Danh sách file / Cây thư mục) chuyển sang bên trái, vào thẻ "Thư mục dự án" ngay dưới ô thư mục. Giữ nguyên định dạng danh sách của 2l (Dấu phân cách mặc định `,` hoặc Xuống dòng, làm mờ khi chọn Cây thư mục) | xong (chờ thử tay trên Windows, xem Bước 2) |
| 2n | Ba chỉnh sửa: (1) **Dọn dẹp**: nút dời file rác đổi tên thành **DỜI VÀO TRASH** và thư mục đích đổi từ `To_Delete` thành `Trash` cho đồng bộ (cả nhãn nút, gợi ý, ghi chú trong mã và test; thư mục `To_Delete` đã có sẵn trên đĩa không bị đụng tới); (2) **Dung lượng**: thanh chọn cách tính đảo thứ tự thành **Lần lượt** (đứng trước, được chọn sẵn mỗi lần mở app) rồi **Tổ hợp**; (3) **Cài đặt**: gom bố cục gọn thành một cột, hai thẻ cùng bề rộng, cột nhãn thẳng hàng, dòng phiên bản gộp vào cuối thẻ tuỳ chọn, và **Thu nhỏ xuống Traybar khi bấm tắt** mặc định TẮT (chỉ áp dụng khi chưa có lựa chọn đã lưu) | xong (chờ thử tay trên Windows, xem Bước 1 và Bước 2) |
| 2b | Tên **PeaTools**, biểu tượng `PeaTools.ico` (cửa sổ, khay, thanh bên, `.exe`), `ACCOUNT_URL` = `https://peamark.com/settings` | xong |
| 3 | LR → C1 (`lr_xmp_to_c1.php`), C1 → XMP (`c1_to_xmp.php`, ba chế độ, sao lưu `backup_…`) | xong (cấu trúc tab đã đổi ở 3c) |
| 3b | C1 → XMP tính ngay trên máy theo logic của peaSuite (`tools/preset`, `tools/c1sync`): sửa đúng từng thuộc tính trong `.cos`/`.xmp` (giữ nguyên mọi byte khác), `AL` ưu tiên hơn `DL`, đặt tên `.xmp` theo đuôi RAW, thêm ô Rotation, sao lưu cả file `.xmp` có sẵn ở chế độ C1 → LR, kẹp giá trị trong khoảng hợp lệ, không ra `+-0` hay số lẻ thừa. White Balance của C1 → LR vẫn do server tính | xong (chờ thử trên server thật, xem Bước 3) |
| 3c | Gọn lại hai tab. **Preset** (đổi tên từ "LR → C1") gom ba chế độ chuyển đổi thuần túy LR → C1, C1 → C1 và LR → LR, cả ba chỉ cần chọn thư mục nguồn (không dùng file XMP mẫu): LR → C1 chuyển cả thư mục (mỗi file `.xmp` / `.lrtemplate` một request, server trừ phí từng file, `.costyle` ghi cạnh file nguồn, sao lưu `.costyle` bị ghi đè); C1 → C1 và LR → LR sửa tại chỗ như trước. **C1 → XMP Mix** (đổi tên từ "C1 → XMP") bỏ thanh chọn chế độ, chỉ còn một luồng: lấy thông số từ `.cos` + bù trừ rồi ghi vào bản sao của file XMP mẫu. Phần đọc/ghi `.cos`, bù trừ thông số và sao lưu `backup_…` giữ nguyên | xong (chờ thử tay, xem Bước 3) |
| 4 | NLE Convert (`capcut_to_fcp7.php`, `fcp7_to_capcut.php`): quét project CapCut, timecode/fps từ sidecar Sony hoặc metadata nhúng trong file video, relink file media, lưu XML / xuất project CapCut | xong |
| 5–6 | Release/dist profile, cửa sổ tự vừa màn hình nhỏ, nhật ký chẩn đoán và hộp báo lỗi nghiêm trọng, rà khay/khởi động cùng Windows/chạy một bản | xong (phần chỉ chạy trên Windows chưa thử; còn kiểm thử thủ công cuối) |

## Việc cần kiểm tra bằng tay trên Windows (Bước 1)

- Đăng nhập thật, tắt/mở lại ứng dụng với "Ghi nhớ" (tự đăng nhập), đăng xuất.
- Thu nhỏ xuống khay (từ v8 mặc định TẮT, nên phải tick ô "Thu nhỏ xuống Traybar khi bấm tắt" ở Cài đặt trước): biểu tượng
  khay, bấm trái để mở lại, menu chuột phải (Mở / Thoát).
- **Traybar mặc định TẮT (v8)**: máy chưa có file cấu hình (cài mới) hoặc file không có khoá `min_to_tray` thì ô "Thu nhỏ
  xuống Traybar khi bấm tắt" không được tick và bấm X là thoát hẳn. Máy đã lưu lựa chọn từ trước thì giữ nguyên lựa chọn đó:
  bản trước mặc định bật và luôn ghi giá trị này ra file, nên máy từng đăng nhập hay đổi ngôn ngữ/giao diện ở bản trước vẫn
  thấy ô được tick. Muốn thử mặc định mới trên máy đó, bỏ tick ô này một lần, hoặc xoá
  `%APPDATA%\PeaMark\peamark_config.json` (sẽ phải đăng nhập lại).
- **Trang Cài đặt (gom gọn ở v8)**: một cột duy nhất, hai thẻ cùng bề rộng (tối đa 640 điểm khi đã đăng nhập, 460 khi chưa)
  và cùng cột nhãn. Thẻ **Tài khoản**: tiêu đề và nút ĐĂNG XUẤT ở góc phải, bên dưới là bảng Email / Gold / Xu / Xu hết hạn
  vào (email quá dài thì bị cắt bằng dấu … ở mép thẻ, rê chuột để xem đủ). Thẻ tuỳ chọn: **Ngôn ngữ** và **Giao diện** (hai
  thanh chọn cùng bề rộng), **Hệ thống** (hai ô tick xếp dưới một nhãn: Khởi động cùng Windows, Thu nhỏ xuống Traybar khi
  bấm tắt), rồi một đường kẻ và dòng "Phiên bản … · Đồng bộ lần cuối: …" nằm ngay cuối thẻ này (không còn là dòng riêng
  bên ngoài). Đã đăng nhập thì cả trang vừa khung cửa sổ nhỏ nhất 900×620, không phải cuộn; chưa đăng nhập thì thẻ đăng nhập
  đứng trên cùng cột đó và trang có thể cuộn. Thử tay: đổi ngôn ngữ và giao diện, kéo cửa sổ từ 1120×740 xuống 900×620 ở cả
  ba ngôn ngữ, và đăng nhập bằng một tài khoản có email dài.
- "Khởi động cùng Windows" (ghi/xoá khoá `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`).
- Mở bản thứ hai: phải hiện thông báo "đã chạy" và thoát.
- Chuyển sang ngôn ngữ 中文: chữ Hán phải hiện (dùng font hệ thống, ví dụ Microsoft YaHei).
- Thanh tiêu đề theo chế độ Sáng/Tối, co giãn cửa sổ tới 900×620.

## Việc cần kiểm tra bằng tay trên Windows (Bước 2)

Logic và luồng gọi server của ba công cụ đã có test tự động (máy chủ giả, thư mục tạm). Các phần dưới đây chỉ chạy
được trên Windows nên cần thử bằng tay, tốt nhất trên một thư mục ảnh mẫu (đã sao lưu):

- **Hộp chọn thư mục/file** (nút 📁 ở các ô đường dẫn, nút 📄 chọn file `.txt` làm danh sách lọc, và hộp chọn thư mục lưu khi
  bấm BẮT ĐẦU): hộp hiện đúng tiêu đề, hộp chọn thư mục mở sẵn ở thư mục đang nhập (ở tab Tạo list và Lọc file là thư mục
  của chính tab đó; hộp chọn thư mục lưu mở sẵn ở nơi lưu lần trước), hộp chọn file `.txt` chỉ liệt kê file `.txt`, bấm
  Huỷ thì giữ nguyên.
- **Dung lượng → "MỞ EXPLORER & CHỌN"**: cửa sổ thu nhỏ, Explorer mở đúng thư mục và chọn đúng các file đã tính; với nhiều
  thư mục thì mở lần lượt; ở thư mục cuối hiện hộp Properties (Alt+Enter) để xem tổng dung lượng. Bản Python giả lập
  phím; bản Rust dùng API của Explorer (`SHOpenFolderAndSelectItems`) nên cần xem có khác biệt nào không.
- **Dung lượng → cách tính (v8)**: mở app thì thanh chọn có **Lần lượt** bên trái và được chọn sẵn (chữ đậm, nền màu),
  **Tổ hợp** bên phải; lựa chọn không được nhớ giữa các lần mở app (lần nào mở cũng là Lần lượt). Lần lượt chọn từ trên xuống
  dưới cho tới khi hết hạn mức; Tổ hợp là thuật toán nhét đầy nhất như trước. `details` của log sử dụng ghi
  `"sequential_mode": true` khi đang ở Lần lượt (mặc định) và `false` khi đã bấm sang Tổ hợp.
- **Dọn dẹp**: QUÉT → DỜI VÀO TRASH (file sang thư mục con `Trash` nằm cạnh file; bản trước gọi là `To_Delete`, nay đổi
  cho đồng bộ với tên nút) và XÓA VĨNH VIỄN (hỏi xác nhận, Esc = Không). Thư mục `To_Delete` đã có sẵn trên đĩa từ các
  lần dời trước không bị đụng tới và vẫn được quét như thư mục thường; muốn dọn thì tự đổi tên hay xoá nó.
- **Tạo list** (tab riêng, trên Lọc file): liệt kê các file trong thư mục dự án của tab Tạo list theo các đuôi file đã chọn
  ở tab đó (hoặc **Tất cả**), rồi **XUẤT .TXT** (ghi file `.txt` vào thư mục dự án, nút TẠO LIST cũ) hoặc **SAO CHÉP** (chép
  thẳng vào clipboard, không ghi file). Trang đi từ đầu vào tới nút bấm: thẻ **Thư mục dự án** (ô thư mục và hàng **Kiểu
  xuất** ngay dưới, cùng cột bên trái), rồi thẻ tạo danh sách (hàng đuôi file, hàng **Định dạng danh sách**, hai nút). Hai nút
  dùng chung một **cách xuất**:
  - Hàng **Kiểu xuất** (nằm trong thẻ Thư mục dự án, dưới ô thư mục, để chọn cách xuất ngay chỗ chọn thư mục đầu vào):
    **Danh sách file** (mặc định) hoặc **Cây thư mục**.
  - **Hàng đuôi file**: giống hệt hàng của tab Lọc file (xem mục Lọc file bên dưới): ô **Tất cả**, `.arw` `.cr3` `.dng`
    `.jpeg` `.mp4` `.nef` `.png` và ô **Đuôi khác**. Lúc mở app không ô nào được tick và ô Đuôi khác có sẵn `jpg` (nên vẫn
    liệt kê `.JPG` như các bản trước, vì `.jpeg` không gộp `.jpg`); chữ gợi ý `cr2, mov, .txt` hiện khi xoá ô đó.
  - Hàng **Định dạng danh sách** (chỉ dùng cho Danh sách file, nên ở chế độ Cây thư mục cả hàng bị làm mờ): **Dấu phân
    cách** (mặc định) hoặc **Xuống dòng**. Bốn kiểu cũ (mỗi file một hàng, dấu phẩy, dấu chấm phẩy, khoảng trắng) đã gộp
    thành hai kiểu này. "Dấu phân cách" có một ô nhập đi liền: gõ ký tự hay chuỗi bất kỳ để đặt giữa hai tên file (mặc
    định dấu phẩy `,` không kèm khoảng trắng; muốn dấu chấm phẩy thì gõ `;`, muốn khoảng trắng thì gõ một dấu cách, muốn
    `, ` thì gõ cả dấu cách), cả danh sách nằm trên một hàng và không có dấu phân cách thừa ở đầu hay cuối. "Xuống dòng"
    là mỗi file một hàng (như bản Python; `\r\n` trên Windows). Ô nhập **không được để trống** (các tên sẽ dính vào nhau):
    bấm nút khi ô trống thì log báo "Chưa nhập dấu phân cách!" và dừng trước khi trừ phí. Khi chọn "Xuống dòng" ô nhập mờ
    đi nhưng chữ đã gõ vẫn được giữ để quay lại.
  - **Danh sách file** chỉ gồm các **file thường** nằm thẳng trong thư mục dự án (như bản Python, không đi vào thư mục con;
    thư mục tên giống file ảnh như `Album.JPG` và file `._*` do macOS tạo không còn lọt vào danh sách) và được ghi vào
    `<tên thư mục>.txt`.
  - **Cây thư mục** vẽ cấu trúc kiểu lệnh `tree` (`├── `, `└── `, `│   `), dòng đầu là tên thư mục, và **đi vào cả thư
    mục con**: chỉ có các file khớp đuôi đã chọn và những thư mục dẫn tới chúng (thư mục không có file khớp nào, kể cả thư
    mục rỗng, không xuất hiện); thư mục đứng trước file, mỗi nhóm xếp theo chữ cái không phân biệt hoa thường. Không đi
    vào symlink hay junction trỏ tới thư mục (tránh vòng lặp); thư mục con không đọc được thì bỏ qua. Ghi vào
    `<tên thư mục>_tree.txt` (không đè lên `<tên thư mục>.txt`), không dùng dấu phân cách. Số file ở dòng báo của SAO CHÉP
    là số file của cả cây (kể cả file ở thư mục con).
  - **Tất cả** (không phân biệt đuôi): danh sách file gồm mọi file thường nằm thẳng trong thư mục, cây thư mục gồm mọi file
    của mọi thư mục con. Chỉ cần bật ô Tất cả là chạy được (các ô tick và ô Đuôi khác mờ đi, giữ nguyên lựa chọn để tắt
    Tất cả là dùng lại). Không có trong danh sách: file rác của hệ điều hành (`._*`, `.DS_Store`, `Thumbs.db`, `desktop.ini`,
    file tạm `.peatmp`) và hai file do chính công cụ này xuất ở thư mục gốc (`<tên thư mục>.txt`, `<tên thư mục>_tree.txt`),
    nên xuất đi xuất lại không làm danh sách phình ra; hai file đó cũng bị bỏ ở mọi bộ đuôi khác, kể cả khi chọn `.txt`. Log
    sử dụng ghi `details` là `{"extensions": ["*"]}`. Thư mục không có file nào để liệt kê thì log báo "Thư mục không có
    file nào để liệt kê." (vẫn bị tính phí như mọi lần Tạo list không ra gì).

  Nội dung chép vào clipboard giống hệt nội dung file xuất ra. Hai nút này là hai nút duy nhất của hai tab file tính phí
  (`tools`) và ghi log sử dụng ("Build List", `details` là đúng bộ đuôi của tab này), ở cả hai chế độ: **SAO CHÉP tính phí
  và ghi log y hệt XUẤT .TXT** (chủ dự án đã chốt: "sao chép vẫn tính"), kể cả việc tính phí ngay cả khi không có file nào
  khớp (như bản Python, lúc đó không chép gì, không ghi file và không ghi log sử dụng). Cách xuất chỉ nhớ trong lúc app
  chạy (như các ô tick đuôi file), mở lại là về "Danh sách file" + "Dấu phân cách" + `,`. File `.txt` ghi UTF-8 không BOM:
  Notepad của Windows 10 (1903 trở lên) và Windows 11 đọc đúng; Notepad quá cũ có thể hiện ký tự lạ ở các nét khung của cây.
- **Tạo list → danh sách lọc** (tab Lọc file): danh sách ở chế độ **Xuống dòng**, hoặc **Dấu phân cách** là dấu phẩy, dấu
  chấm phẩy hay khoảng trắng (kể cả có thêm khoảng trắng sau dấu như `, ` hay `; `), nạp lại được làm danh sách lọc và ra
  cùng một kết quả, không phải sửa bộ đọc: xuống dòng, dấu phẩy, dấu chấm phẩy đều là chỗ ngắt; danh sách một hàng cách
  nhau bởi khoảng trắng đọc được nhờ luật "tên có khoảng trắng giữ nguyên, chỉ tách theo khoảng trắng khi cả tên chẳng khớp
  file nào" (mục "Lọc file" bên dưới). **Giới hạn:** bộ đọc không tách được các dấu phân cách khác (`|`, `-`...; riêng `/` và
  `\` còn bị coi là đường dẫn), nên danh sách kiểu đó chỉ để đọc hay dán đi nơi khác, không nạp lại làm danh sách lọc được
  (tooltip của ô nhập có nhắc); cây thư mục cũng không dùng làm danh sách lọc. Có test tự động cho năm kiểu nạp lại được
  (`,` `, ` `;` khoảng trắng và xuống dòng), qua XUẤT .TXT lẫn qua SAO CHÉP rồi dán vào file `.txt`.
- **SAO CHÉP vào clipboard**: bấm rồi dán (Ctrl+V) vào Notepad hay Excel. Trên Windows, "Xuống dòng" và Cây thư mục dán ra
  từng hàng (xuống dòng `\r\n`, giống file xuất ra); "Dấu phân cách" dán ra đúng một hàng. Phần chuyển lệnh chép sang
  clipboard của hệ điều hành chỉ chạy được trên Windows nên chưa thử thật: test tự động kiểm tra app đã ra lệnh chép đúng chữ.
- **Lọc file** (một luồng duy nhất, không có thanh chọn chế độ): chọn thư mục nguồn → (tuỳ chọn) danh sách lọc → chọn đuôi
  file cần quét → Sao chép/Di chuyển và cách xử lý trùng tên → **▶ BẮT ĐẦU**. Không có ô thư mục
  đích: bấm BẮT ĐẦU thì app kiểm tra đầu vào trước (đã đăng nhập, thư mục nguồn có thật, có ít nhất một đuôi file, danh sách
  có thật và đọc được; file `.txt` rỗng hay không phải văn bản báo lỗi ngay) rồi **mới mở hộp chọn thư mục lưu** (mở sẵn ở
  nơi lưu lần trước, lần đầu là thư mục chứa thư mục nguồn). Huỷ hộp chọn là dừng im lặng; thư mục lưu trùng thư mục
  nguồn bị từ chối; thư mục lưu nằm trong thư mục nguồn thì không bị quét lại. Miễn phí (không trừ phí, không ghi log sử
  dụng), không có nút huỷ giữa chừng. Cụ thể:
  - Mặc định an toàn: **Sao chép**, **Bỏ qua** khi trùng tên (màn gốc mặc định Ghi đè), khớp 100% cả tên lẫn đuôi, "Tất cả"
    tắt và bốn đuôi RAW phổ biến `.arw` `.cr3` `.dng` `.nef` được tick, gồm cả thư mục con. File luôn được lưu
    **phẳng** vào thư mục lưu (không giữ cấu trúc thư mục con).
  - **Hàng "Đuôi file cần quét"** (dùng chung với tab Tạo list), từ trái sang phải: ô **Tất cả**, `.arw` `.cr3` `.dng` `.jpeg`
    `.mp4` `.nef` `.png`, nhãn "Đuôi khác:" và ô nhập (gợi ý `cr2, mov, .txt`; nhận `cr2, .txt`, `jpg; xmp`, `*.jpg` hay cách
    nhau bởi khoảng trắng). Các đuôi không có ô như `.cr2`, `.raf`, `.rw2` của Panasonic, `.jpg`... gõ vào ô này. **Ô `.jpeg`
    chỉ khớp đúng đuôi `.jpeg`** (không gộp `.jpg`); file `.jpg` thì gõ `jpg` vào Đuôi khác (tooltip của ô có nhắc). Chọn
    **Tất cả** nghĩa là không phân biệt đuôi: quét mọi file trong thư mục
    nguồn, chỉ danh sách lọc (nếu có) quyết định file nào được lấy; các ô đuôi và ô nhập tay mờ đi nhưng giữ nguyên lựa chọn
    để tắt "Tất cả" là dùng lại. Chỉ file rác của hệ điều hành không được quét (`._*`, `.DS_Store`, `Thumbs.db`,
    `desktop.ini`, file tạm `.peatmp`). **Lưu ý:** "Tất cả" + **Di chuyển** + không có danh sách là di chuyển **mọi file** của
    thư mục nguồn sang nơi lưu; nên thử với Sao chép trước. Thư mục nguồn không có file nào để quét thì báo riêng "Thư mục
    nguồn không có file nào để quét".
  - Danh sách lọc là file `.txt`/`.csv` (tách theo xuống dòng, dấu phẩy, chấm phẩy, tab; bỏ dấu nháy và đường dẫn nếu dán
    từ "Copy as path"; tên có khoảng trắng giữ nguyên, chỉ tách theo khoảng trắng khi cả tên chẳng khớp file nào; đọc được
    BOM và UTF-16; có byte NUL hoặc quá 8 MiB thì báo lỗi) hoặc một **thư mục** (tên mọi file trong đó, kể cả thư mục con,
    bỏ `.DS_Store`, `Thumbs.db`, `desktop.ini`, `._*`). Danh sách không có tên nào là lỗi, không bao giờ hiểu là "không lọc".
  - Kiểu khớp chỉ có tác dụng khi có danh sách. "Khớp 100%": `DSC0001.ARW` khớp `DSC0001.arw`, không khớp `DSC0001`. "Chỉ
    trùng tên": mục `DSC0001` hay `DSC0001.JPG` đều khớp `DSC0001.ARW` (và `DSC0001.ARW.cos` của Capture One nếu đã chọn
    đuôi `.cos`); chỉ coi phần sau dấu chấm cuối là đuôi khi nó dài 1–5 ký tự chữ-số có ít nhất một chữ cái (nên `IMG.0001` không
    bị cắt thành `IMG`).
  - Dòng trạng thái ngay dưới nút BẮT ĐẦU cho thấy kết quả (dòng đầu của log: "Đã sao chép N/M file vào: …", cảnh báo hay
    lỗi) mà không cần cuộn xuống log. Log kể thêm số file bỏ qua / đổi tên / ghi đè / lỗi, từng file đó (tối đa 100 dòng) và
    các mục trong danh sách không có file (tối đa 20, kèm gợi ý đổi sang "Chỉ trùng tên" nếu đang khớp 100% mà có mục không
    có đuôi).
  - An toàn khi chép: chép vào file tạm `.<tên>.peatmp` rồi mới đổi tên (không bao giờ có file dở dang mang tên thật, ghi đè
    hỏng giữa chừng không làm mất file cũ). Di chuyển = đổi tên; khác ổ đĩa thì chép rồi xoá nguồn (xoá nguồn không được thì
    báo lỗi nhưng file đã sang đích). File bị Bỏ qua không bao giờ bị xoá khỏi nguồn. Hai file cùng tên ở hai thư mục con
    trong một lần chạy không ghi đè nhau (Ghi đè tự đổi tên, Bỏ qua bỏ file thứ hai). Tên mới khi giữ cả hai là `tên_1.đuôi`,
    `tên_2.đuôi`, …. File `._*` do macOS tạo bị bỏ qua.
  - **Kéo-thả** (thử tay trên Windows, kéo từ Explorer vào cửa sổ): file `.txt` → danh sách lọc; thư mục → thư mục nguồn
    nếu ô nguồn đang trống, hoặc ô danh sách đã có, hoặc đó chính là thư mục nguồn; ngược lại → danh sách lọc; thả cả thư mục lẫn `.txt` cùng lúc thì xếp lần
    lượt; thả file loại khác thì bỏ qua và có cảnh báo. Có lớp phủ "Thả … vào đây" khi đang kéo và thông báo nhỏ nói file đã
    vào ô nào. **Giới hạn:** winit trên Windows không báo vị trí con trỏ lúc thả nên không thể "thả vào ô nào thì vào ô đó",
    app dùng luật trên. Kéo-thả chỉ nhận khi đã đăng nhập, không đang chạy việc và không có hộp thoại; nếu app chạy với
    quyền Administrator thì Windows thường chặn kéo-thả từ Explorer (hạn chế UIPI của Windows, không phải lỗi của app).
- **Hai tab Tạo list và Lọc file mỗi tab có thư mục riêng và bộ đuôi file riêng**: ô thư mục (thư mục dự án của Tạo list,
  thư mục nguồn của Lọc file), nút 📁, các ô tick và ô nhập đuôi ở tab này không ảnh hưởng tab kia. Hàng đuôi file của hai tab là
  cùng một thành phần giao diện (cùng ô, cùng thứ tự, cùng ô Đuôi khác), chỉ có lựa chọn bên trong là của riêng từng tab. Lúc
  mở app tab Tạo list khởi đầu ở thư mục làm việc hiện tại, không tick ô nào và ô Đuôi khác có sẵn `jpg`; tab Lọc file có ô
  nguồn trống, bốn đuôi RAW `.arw` `.cr3` `.dng` `.nef` được tick và Đuôi khác để trống. Cả hai đều tắt "Tất cả". XUẤT .TXT / SAO CHÉP chỉ đọc thư mục của tab Tạo list, BẮT ĐẦU chỉ đọc thư mục nguồn của tab Lọc file. Bản Python chỉ
  có một ô thư mục và một bộ đuôi file chung vì hai việc nằm trong một tab; việc tách riêng là theo yêu cầu của chủ dự án
  (đuôi file 2026-12-03, thư mục 2026-12-06). Log cũng riêng từng tab, còn việc đang chạy ở tab này thì khoá nút của tab kia
  (chung cờ "đang chạy"). Thử tay: đổi thư mục hay đuôi file ở một tab rồi chuyển sang tab kia, thư mục và bộ đuôi của tab
  kia phải giữ nguyên.
- **Hàng đuôi file và bố cục Tạo list (v7)**: mở lần lượt tab Tạo list và tab Lọc file: hai hàng đuôi phải giống hệt nhau (Tất
  cả, `.arw` `.cr3` `.dng` `.jpeg` `.mp4` `.nef` `.png`, Đuôi khác) và nằm trên một dòng ở cửa sổ mặc định; bật Tất cả thì các
  ô còn lại mờ đi và không bấm được; rê chuột lên Tất cả và Đuôi khác phải hiện gợi ý. Ở tab Tạo list, hàng Kiểu xuất nằm
  ngay dưới ô thư mục dự án, cùng cột trái; thử Tất cả ở cả hai kiểu xuất trên một thư mục thật có thư mục con và file rác
  (`Thumbs.db`...), xuất vài lần liên tiếp: `<tên thư mục>.txt` và `<tên thư mục>_tree.txt` không được lọt vào kết quả mới.
  Gõ `jpg` vào Đuôi khác để lấy ảnh `.jpg`, tick `.jpeg` chỉ lấy ảnh `.jpeg`.
- **Trừ phí**: đặt giá cho `opt`/`clean`/`tools` trên server rồi kiểm tra số Gold/Xu giảm đúng và `log_usage` được ghi
  (với `tools`: mỗi lần bấm XUẤT .TXT hay SAO CHÉP đều trừ một lần và ghi một dòng "Build List").
- Cửa sổ nhỏ nhất (900×620): không tràn nội dung, thanh bên không đè lên mục Cài đặt; ở tab Tạo list, dòng kết quả ở đầu ô
  log (sau khi bấm XUẤT .TXT hay SAO CHÉP) và dòng "Đang xử lý…" vẫn nằm trong tầm nhìn, không phải cuộn trang, ở cả chế
  độ Danh sách file lẫn Cây thư mục.

## Việc cần kiểm tra bằng tay trên Windows (biểu tượng và tên, Bước 2b)

Phần nhúng tài nguyên (`rc.exe`), biểu tượng ở thanh tác vụ/khay và tên hiển thị không chạy được trên Linux, nên chưa
thử thật:

- **Explorer**: `target\release\PeaTools.exe` có biểu tượng hạt đậu ở mọi cỡ (Small / Medium / Large / Extra large).
  Chuột phải → Properties → Details: *File description* = PeaTools, *Product version* = 0.0.1.
- **Cửa sổ**: biểu tượng ở thanh tiêu đề, thanh tác vụ và Alt+Tab; tiêu đề cửa sổ là "PeaTools 0.0.1". Nếu thanh tác vụ
  hoặc Alt+Tab hiện biểu tượng mặc định (trắng) thì báo lại.
- **Khay hệ thống**: biểu tượng rõ nét ở 100% / 150% / 200% DPI; di chuột vào thấy "PeaTools 0.0.1"; menu có "Mở PeaTools".
- **Thanh bên**: logo hạt đậu cạnh chữ "PeaTools" và "v0.0.1", ở cả giao diện Sáng và Tối.
- **Tài khoản**: nút "Đăng ký" (khi chưa đăng nhập) và bấm vào email (khi đã đăng nhập) mở `https://peamark.com/settings`.
- **Mở bản thứ hai**: hộp thoại "đã chạy" nhắc tên PeaTools.

## Việc cần kiểm tra bằng tay trên Windows (Bước 3)

Hai tab chuyển đổi cho Capture One / Lightroom (cấu trúc từ bước 3c):

| Tab | Chế độ | Phải chọn | Cách chạy và tính phí |
| --- | --- | --- | --- |
| **Preset** | LR → C1 | thư mục nguồn | từng file `.xmp` / `.lrtemplate` của thư mục lên `lr_xmp_to_c1.php` bằng một request riêng, server trừ phí (khoá giá `lr_c1`) ngay trong request; `.costyle` ghi cạnh file nguồn |
| **Preset** | C1 → C1 | thư mục nguồn | tính ngay trên máy, sửa tại chỗ các file `.cos` (có sao lưu); phí trừ MỘT lần cho cả lô (khoá giá `c1_xmp`) |
| **Preset** | LR → LR | thư mục nguồn | như C1 → C1 nhưng trên các file `.xmp` |
| **C1 → XMP Mix** | một luồng duy nhất | thư mục `.cos`, file XMP mẫu (thư mục xuất được hỏi khi bấm bắt đầu) | lấy thông số từ `.cos` cộng bù trừ rồi ghi vào bản sao của file XMP mẫu; phí khoá `c1_xmp` |

Luồng gọi server và việc ghi/sao lưu file của cả hai tab đã có test tự động với máy chủ giả. Phần tính toán của C1 → C1,
LR → LR và C1 → XMP Mix chạy trên máy (xem "Cách các tab chạy và tính phí" ngay dưới). Cần thử bằng tay những phần chỉ có
trên Windows, trên một thư mục mẫu đã sao lưu:

- **Preset → LR → C1**: chọn một thư mục có vài file `.xmp` / `.lrtemplate` (thêm một file khác đuôi và một thư mục con để
  thử, hai thứ này bị bỏ qua; đuôi viết hoa như `.XMP` vẫn được nhận). Mỗi file thành một `<tên>_Converted.costyle` **nằm cạnh
  file nguồn**, xử lý theo thứ tự tên file; hai file cùng tên gốc (`A.lrtemplate` và `A.xmp`) không đè nhau (file đứng sau
  ra `A_xmp_Converted.costyle`). Không còn hộp "Lưu": cả lô ghi thẳng ra thư mục nguồn. Mở vài file `.costyle` bằng Capture
  One xem có nhận đúng không. Log mỗi file một dòng, hộp "Hoàn tất" nêu số file thành công trên tổng.
- **LR → C1, chạy lại trên cùng thư mục**: `.costyle` có sẵn được chép vào thư mục con `backup_<ngày>_<giờ>` NGAY TRONG thư
  mục nguồn trước khi bị ghi đè (chỉ tạo thư mục này khi thật sự có file bị ghi đè); dòng log của file đó ghi "(đã sao lưu
  file .costyle cũ)" và hộp "Hoàn tất" nêu thư mục sao lưu.
- **LR → C1, tính phí từng file**: server trừ `lr_c1` cho từng file được chuyển (file bị server từ chối không tính phí),
  số dư lấy từ phản hồi gần nhất, bảng `usage_logs` có một dòng `LR to C1` (`{"filename": "<tên file>"}`) cho MỖI file đã bị
  trừ phí. File bị server báo lỗi chỉ bị bỏ qua và ghi ở log. Phản hồi không đọc được (ví dụ trang lỗi HTML của máy chủ) hoặc
  mất mạng thì dừng cả lô ("Đã dừng sau n/tổng file vì lỗi: …"), file đã xong vẫn giữ nguyên. File không đọc được hoặc không
  phải UTF-8 bị bỏ qua và không gửi lên server. Server trả kết quả rỗng thì báo lỗi ở file đó và không ghi file.
- **LR → C1, không ghi được `.costyle`** (ví dụ thư mục chỉ đọc hay đã có một thư mục trùng tên): server đã trừ phí nên kết
  quả được giữ lại trong bộ nhớ, trang hiện dòng cảnh báo vàng và nút "LƯU LẠI KẾT QUẢ"; bấm nút đó ghi lại các file đó mà
  không gọi server và không bị trừ phí thêm (bản Python mất kết quả ở trường hợp này). Chạy một lần mới thì kết quả chưa
  lưu của lần trước bị bỏ.
- **Preset → C1 → C1 và LR → LR**: chỉ cần chọn thư mục nguồn (C1 → C1 nhận file `.cos`, LR → LR nhận file `.xmp`; file của
  kiểu kia bị bỏ qua). Thư mục `backup_<ngày>_<giờ>` được tạo ngay trong thư mục nguồn và chứa bản gốc (giữ nguyên ngày giờ
  sửa của file); bản gốc được chép TRƯỚC khi ghi đè nên không sao lưu được thì file không bị đụng tới. File nguồn bị sửa
  tại chỗ đúng các giá trị được chọn, mọi byte khác (kể cả dấu xuống dòng CRLF/LF, thụt dòng, tiêu đề XML) giữ nguyên; giá
  trị mới được ghi vào đúng khối (`AL` hoặc `DL`) đang chứa nó trong `.cos`. File không đọc được hoặc không phải UTF-8 bị
  bỏ qua nguyên vẹn (báo ở log). Ô WB (C1 → C1) và Brightness (LR → LR) bị khoá và bỏ tick. Ô Rotation chỉ có ở C1 → XMP
  Mix (chép góc xoay của `.cos` vào `tiff:Orientation` của XMP mẫu), tab Preset không có ô này.
- **Preset, mỗi chế độ chỉ hiện đúng ô của mình**: LR → C1 chỉ có thư mục nguồn và nút CHUYỂN ĐỔI; C1 → C1 và LR → LR có
  thêm thẻ thông số (tick + bù trừ) và nút BẮT ĐẦU XỬ LÝ. Không chế độ nào có ô file XMP mẫu. Giá hiện ở đầu trang theo chế
  độ đang chọn: LR → C1 hiện giá `lr_c1`, hai chế độ kia hiện giá `c1_xmp`; tab C1 → XMP Mix luôn hiện giá `c1_xmp`.
- **C1 → XMP Mix**: không còn thanh chọn chế độ. Chọn thư mục `.cos`, file XMP mẫu (hộp chọn lọc `*.xmp`), chỉnh thông số
  rồi bấm bắt đầu và chọn thư mục xuất; kiểm tra các file `.xmp` sinh ra và hộp "Hoàn tất! Đã xử lý thành công: n/tổng". Tên
  `.xmp` bỏ cả `.cos` lẫn dấu đuôi RAW mà Capture One chèn vào: `TenAnh_ARW.cos`, `TenAnh.ARW.cos` và `TenAnh.COS` đều ra
  `TenAnh.xmp`, đúng sidecar của `TenAnh.ARW` mà Lightroom đọc (bản cũ ra `TenAnh_ARW.xmp` nên Lightroom không nhận). Chỉ
  bỏ hậu tố khi nó là đuôi RAW đã biết (arw, cr2, cr3, nef, raf, dng, orf, rw2, pef, srw), nên `Chuyen_Di_2024.cos` giữ
  nguyên tên. Mở thử một file `.xmp` kết quả trong Lightroom: Exposure/Shadows/Saturation/White Balance phải đúng, các
  phần khác của mẫu (preset, metadata) không đổi. Tab này chỉ nhận file `.cos` (thư mục chỉ có `.xmp`/`.lrtemplate` báo
  không có file phù hợp).
- **C1 → XMP Mix, lô lớn có tick White Balance**: thử một thư mục vài nghìn file `.cos` (ví dụ 1500+) với XMP mẫu thật.
  Trước đây báo "Không nhận được dữ liệu batch_json"; nay phải chạy được, ví dụ 1454 file gửi khoảng 0,3 MB. Kiểm tra
  Temperature/Tint của vài file khớp bản cũ (lô nhỏ). Số dư giảm đúng một lần và `usage_logs` có đúng một dòng. Thử thêm
  một XMP mẫu không có `crs:Temperature`: app phải báo ngay, chưa gửi gì và chưa tính phí.
- **C1 → XMP Mix, ô Rotation** (mặc định tắt): tick thì góc xoay của `.cos` (0/90/180/270°) được chép vào
  `tiff:Orientation` của XMP (1/6/3/8). Thử với một ảnh dọc chụp xoay và xem Lightroom có hiện đúng chiều không.
- **C1 → XMP Mix, file `.xmp` đã có sẵn trong thư mục xuất**: bản cũ được chép vào thư mục con `backup_<ngày>_<giờ>` NGAY
  TRONG thư mục xuất trước khi ghi đè (chỉ tạo thư mục này khi thật sự có file bị ghi đè); dòng log của file đó ghi "(đã
  sao lưu file .xmp cũ)" và hộp "Hoàn tất" nêu thư mục sao lưu. Bản cũ chỉ ghi đè không sao lưu.
- **Xuống dòng của file ghi ra**: trên Windows file `.costyle`/`.xmp` MỚI dùng `\r\n` (như `open(..., "w")` của Python),
  còn nội dung gửi lên server luôn dùng `\n`; file `.cos`/`.xmp` sửa tại chỗ giữ nguyên dấu xuống dòng gốc. Nếu
  Capture One/Lightroom đọc file mà báo lỗi thì báo lại.
- **Số dư**: đặt giá cho `lr_c1` và `c1_xmp` trên server. LR → C1: số Gold/Xu giảm theo từng file và `usage_logs` có một
  dòng `LR to C1` mỗi file. C1 → C1, LR → LR và C1 → XMP Mix: giảm đúng một lần cho cả lô và `usage_logs` có đúng một dòng
  `C1 to XMP` mỗi lần chạy. Thử cả hai cách tính phí của C1 → XMP Mix (bên dưới).
- **Cửa sổ 900×620**: hai trang đều cuộn được, không có phần nào bị cắt ngang (ở C1 → XMP Mix, thư mục + template tự xếp
  cạnh nhau khi đủ rộng; ô Rotation nằm dưới lưới thông số); thanh chọn chế độ của Preset không tràn.

### Cách các tab chạy và tính phí

- **Preset → LR → C1** luôn lên server: mỗi file một request `lr_xmp_to_c1.php`, server trừ phí ngay trong request đó (không
  qua `deduct_balance.php`), rồi ứng dụng ghi `.costyle` và ghi một log sử dụng cho file đó. Số dư sau mỗi file lấy từ
  phản hồi của chính request đó.
- **Chạy hoàn toàn trên máy** (C1 → C1 và LR → LR của Preset; C1 → XMP Mix khi không tick White Balance): đọc file → trừ phí
  → tạo thư mục xuất/sao lưu → tính và ghi từng file → ghi log sử dụng một lần. Phí trừ MỘT lần cho cả lô qua
  `deduct_balance.php` với khoá giá `c1_xmp` (như Dọn dẹp, Lọc file, Dung lượng), nên **server phải chấp nhận
  `tool_key=c1_xmp` ở `deduct_balance.php`** (trước đây khoá này chỉ dùng để tra giá, còn việc trừ phí do `c1_to_xmp.php`
  làm). Nếu server từ chối, ứng dụng báo "Thanh toán thất bại", không ghi/sao lưu file nào và không ghi log sử dụng.
  Không đọc được file nguồn nào thì dừng trước khi trừ phí.
- **C1 → XMP Mix có tick White Balance** (mặc định có tick): cả lô vẫn lên `c1_to_xmp.php` trong MỘT request, server trừ
  phí NGAY trong request đó như trước, và ứng dụng CHỈ lấy Temperature/Tint từ XMP server trả về; mọi thông số khác
  (Exposure, Shadows, Saturation, Brightness, Rotation) tính ở máy. Lý do giữ server cho White Balance: `.cos` lưu White
  Balance là vector RGB, bảng quy đổi sang Kelvin/Tint của peaSuite chỉ hiệu chỉnh trên một máy ảnh và chưa kiểm chứng với
  dữ liệu Lightroom thật, còn bản quy đổi của server đã chạy thực tế. Tên file, phản hồi lỗi, nội dung rỗng hay XMP không có
  White Balance đều được kiểm tra và không bao giờ ghi ra đĩa.
- **Request White Balance được rút gọn** (`peamark-core/src/tools/wbquery.rs`): server chỉ cần vector `WhiteBalance` của
  từng `.cos` và hai thuộc tính `crs:Temperature`/`crs:Tint` của XMP mẫu, nên mỗi `.cos` chỉ gửi mục `WhiteBalance` mà
  server sẽ dùng (lớp `SL` ghi đè `AL`, `AL` ghi đè `DL`, đúng như `c1x_parse_cos`), XMP mẫu chỉ còn hai thuộc tính đó,
  chỉ bật ô White Balance và các ô bù trừ khác để 0. Lô 1454 file (`.cos` ~4,5 KB, mẫu 12,9 KB) từ 13,2 MB còn 0,3 MB, vì
  thế không còn chạm `post_max_size` mặc định 8 MB của PHP (lỗi "Không nhận được dữ liệu batch_json"). Kết quả giống hệt
  request đầy đủ (đã so từng byte các file `.xmp` ghi ra với `c1_to_xmp.php` thật). File `.cos` mà ở máy không chắc đọc
  giống server (không phải XML, có DTD, khai báo bảng mã khác UTF-8) được gửi nguyên văn. Trước khi gửi, app từ chối ngay
  (chưa gửi gì, chưa tính phí) nếu XMP mẫu không có `crs:Temperature`/`crs:Tint` hoặc thân request vượt 7 MiB
  (`MAX_BODY_BYTES`, thấp hơn mức 8 MB nói trên); khi đó hãy chia thư mục thành các phần nhỏ hơn.
- **Giả định chưa kiểm chứng với server thật** (mình không có mã `c1_to_xmp.php`): các phần chạy trên máy tính `giá trị
  trong file + bù trừ` (đúng với ý nghĩa các ô bù trừ trên giao diện); file thiếu giá trị nào thì bỏ qua giá trị đó. Khoảng
  kẹp giá trị: Exposure XMP ±5, Temperature 2000–50000, Tint ±150, Exposure `.cos` ±4, các thanh trượt khác ±100. Nếu kết
  quả C1 → XMP Mix (không White Balance) lệch bản server cũ trên cùng một file thì báo lại để chỉnh công thức/khoảng kẹp.
- Vì tính ở máy nên (giống ba công cụ Dọn dẹp/Lọc file/Dung lượng) server không còn kiểm soát được việc trừ phí của các lần
  chạy trên máy: người dùng cố ý sửa ứng dụng có thể bỏ qua bước trừ phí.

## Việc cần kiểm tra bằng tay trên Windows (Bước 4)

Luồng gọi server của NLE Convert (một request cho mỗi chiều, server trừ phí trong chính request đó, ghi log sử dụng
`NLE Convert` sau đó), việc quét project, relink, đặt tên file/thư mục và ghi kết quả đã có test tự động với máy chủ giả
và thư mục tạm. Cần thử bằng tay những phần chỉ có trên Windows, trên một project CapCut và một file XML mẫu đã sao lưu:

- **CapCut → FCP7**: nút thư mục chọn thư mục project (thư mục có `draft_content.json`); ô FPS và DF/NDF tự điền theo
  project. Sau khi chuyển đổi, hộp "Lưu" mở sẵn ở thư mục cha của project, gợi ý `<tên project>.xml` (thêm `_v2`, `_v3`… nếu
  đã có), **tự thêm đuôi `.xml`** khi gõ tên không có đuôi. Nhập file XML vào Premiere / DaVinci Resolve / FCP7 và so
  timeline (số clip, vị trí, timecode đầu) với kết quả của bản Python trên cùng project.
- **Relink** (bật sẵn): với file media không còn ở đường dẫn gốc, hộp chọn file hiện tiêu đề "Không tìm thấy: <tên file> Đường
  dẫn gốc: …"; chọn một file thì các file cùng thư mục gốc được tự tìm ở thư mục mới (không hỏi lại), bấm Huỷ thì vẫn chạy
  với đường dẫn gốc. Tắt ô "Relink đường dẫn Video" thì không hỏi gì.
- **Timecode và fps**: mỗi giá trị được tìm riêng theo thứ tự (1) file sidecar XML của camera Sony (`C0001M01.XML` cạnh
  file video), (2) với file video, tài liệu `NonRealTimeMeta` mà camera Sony ghi ngay **trong** file MP4 (đọc theo
  `ToolsPage.tsx` của trang web: 2 MiB cuối file, không thấy thì duyệt các hộp MP4 tìm hộp `uuid`; không cần `ffprobe`),
  (3) mặc định: timecode `01:00:00:00` (nguồn `default`), fps `0` (nguồn `unknown`). Nguồn gửi kèm lên server là
  `sidecar`, `sony_metadata_extractor` (nhãn của bản web), `default`, `unknown`; file không phải video thì timecode rỗng,
  nguồn `skip`. Thử với một project có clip Sony kèm sidecar, một clip Sony **không** kèm sidecar (timecode đầu clip trong
  XML phải là timecode thật của clip) và một clip không phải của Sony (timecode `01:00:00:00`, fps `0`); nếu được, chạy
  cùng project trên trang NLE Convert của web và so hai bảng `timecode_map`.
  Lưu ý: bản Python có hai nhánh đọc timecode từ KLV của file MP4 Sony và từ `ffprobe`, nhưng cả hai gọi hàm
  `_normalize_tc` không hề được định nghĩa nên chưa bao giờ chạy được (`ffprobe` chỉ lấy được fps). Theo yêu cầu của chủ
  dự án bản Rust **bỏ cả hai** và thay bằng cách đọc metadata nhúng ở trên, nên: clip Sony không kèm sidecar giờ có
  timecode thật (bản Python: `01:00:00:00`); clip không phải của Sony không còn fps từ `ffprobe` (giống bản web). Với
  clip 29.97 fps, sidecar cho fps `29.97` còn metadata nhúng cho `30` (bảng LTC được ưu tiên như bản web). Bộ đọc
  metadata nhúng đã được thử với một clip Sony ILCE-7C thật (`C6410.MP4`, 3840×2160 25p do chủ dự án gửi 2026-12-07):
  tài liệu `NonRealTimeMeta` nằm trong hộp `meta` kiểu ISO (`hdlr` "nrtm" rồi hộp `xml `) ở **cuối file**, nên bước đọc
  2 MiB cuối tìm thấy; app đọc ra `04:37:55:10` · 25 fps cả khi có lẫn không có file `C6410M01.XML` cạnh clip (file XML
  giống tài liệu nhúng, chỉ thêm một dấu xuống dòng ở cuối), và payload gửi server của hai trường hợp chỉ khác nhãn nguồn
  và đường dẫn. Kết quả này đã kiểm trên cả file gốc 8.392.844 byte, không chỉ đoạn cắt bớt dùng làm file test (đoạn cắt
  nằm trong `crates/peamark-core/tests/data`). Một điều chưa kiểm chứng được: chủ dự án báo clip đứng một mình vẫn lên sai
  timecode khi build thật; nguyên nhân chưa rõ (xem "Log từng clip" bên dưới để biết app đọc được gì trên máy đó), và chưa
  biết server dùng nhãn nguồn `sony_metadata_extractor` ra sao.
- **Log từng clip** (chỉ CapCut → FCP7): sau khi quét project, log của tab hiện đầu đề "Timecode và fps của N clip video:"
  rồi mỗi clip một dòng `<tên file> → <timecode> · <fps> fps   [timecode: <nguồn> · fps: <nguồn>]`, nguồn là "file
  sidecar XML", "metadata trong file video" hoặc "không rõ" (fps chưa biết hiện là `?`). Clip phải dùng timecode mặc định
  có dòng **màu vàng** bắt đầu bằng ⚠ kèm lý do: "không thấy file trên máy này: <đường dẫn>", "không mở được file: <lời
  của hệ điều hành>", "file không có metadata Sony NonRealTimeMeta…" hoặc "metadata Sony không có timecode bắt đầu".
  File không phải video (âm thanh, ảnh) và file lặp lại (cùng đường dẫn, như phần âm thanh tách từ clip) không có dòng. Log
  chỉ để xem: dữ liệu gửi server không đổi, và log của lần chạy trước bị xoá khi bấm CHUYỂN ĐỔI lại. Khi một clip lên sai
  timecode, đọc dòng của nó: dòng thường nghĩa là app đã gửi đúng giá trị đó lên server; dòng vàng nói rõ vì sao app không
  đọc được.
- **FCP7 → CapCut**: chọn file `.xml` (hộp chọn lọc `*.xml`, có thêm "Tất cả file"), rồi chọn thư mục xuất; trong đó có
  thư mục mới đặt theo tên timeline (bỏ ký tự lạ, thêm `_v2`… nếu trùng) chứa `draft_content.json` và
  `draft_meta_info.json`. Chép thư mục đó vào thư mục draft của CapCut và mở thử trong CapCut.
- **Bấm Huỷ ở hộp "Lưu"/chọn thư mục xuất**: trang hiện dòng cảnh báo vàng và nút "LƯU LẠI KẾT QUẢ" (không bị trừ phí thêm;
  bản Python mất kết quả ở trường hợp này). Thử luôn trường hợp thư mục đích không ghi được.
- **Số dư**: đặt giá cho `nle` trên server; số Gold/Xu phải giảm đúng một lần mỗi lần chạy và `usage_logs` có đúng một dòng
  `NLE Convert` (`{"mode": "capcut_to_fcp7"}` hoặc `{"mode": "fcp7_to_capcut"}`).
- **Hai chiều chưa hỗ trợ** (DaVinci Resolve): chọn Resolve ở một trong hai hộp thì trang chỉ hiện dòng "Sắp hỗ trợ…", không
  có nút chạy.
- **Cửa sổ 900×620**: trang NLE không bị cắt, hàng FPS/DF-NDF không tràn khỏi khung.

## Kiểm thử cuối trên Windows (Bước 5–6)

Các phần này (cỡ cửa sổ theo màn hình, khay, Registry, mutex, nhật ký) chỉ chạy thật trên Windows; phần tính toán cỡ cửa sổ
đã có test tự động. Làm sau cùng, sau khi đã qua các mục của Bước 1–4 ở trên:

- **Build**: `cargo build --release` (và `cargo build --profile dist`) không lỗi, không cảnh báo `không nhúng được biểu
  tượng/manifest`. `PeaTools.exe` chạy **không hiện cửa sổ console**. Cho mình biết kích thước file của `release` và `dist`.
- **Cửa sổ mở ra vừa màn hình**: thử ở 1366×768 (100%), 1920×1080 ở 100% / 125% / 150% và, nếu có, 4K ở 200%. Cửa sổ phải
  nằm trọn trong vùng làm việc (thanh tác vụ không che nút ở đáy), nằm giữa màn hình chính, thanh tiêu đề kéo được. Ở màn
  hình lớn cửa sổ mở với cỡ mặc định 1120×740. Kéo nhỏ dần tới 900×620 (không nhỏ hơn). Cắm hai màn hình: cửa sổ mở ở màn
  hình chính. Đổi mức thu phóng của Windows rồi mở lại: cỡ cửa sổ vẫn hợp lý.
- **Khay hệ thống**: bật "Thu nhỏ xuống Traybar khi bấm tắt", bấm X → cửa sổ ẩn, biểu tượng hiện ở khay; ở lúc đang ẩn, số dư
  và banner vẫn cập nhật (mở lại thấy số mới); bấm trái hoặc "Mở PeaTools" mở lại cửa sổ ở phía trước; "Thoát" làm biểu
  tượng biến mất khỏi khay (không còn biểu tượng "ma"). Tắt tuỳ chọn đó (mặc định là tắt) thì bấm X là thoát hẳn.
- **Khởi động cùng Windows**: bật → `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` có giá trị `PeaMark` là đường dẫn
  `PeaTools.exe` đặt trong ngoặc kép; đăng xuất/khởi động lại máy → app tự mở (như bản Python: mở cửa sổ bình thường, không
  ẩn sẵn). Tắt → giá trị bị xoá. Nếu ghi Registry lỗi thì có thông báo đỏ và `peatools.log` có dòng "Lỗi khởi động cùng
  Windows".
- **Chạy một bản duy nhất**: mở lần hai, kể cả lúc bản đầu đang ẩn dưới khay → hộp thoại báo đang chạy (đúng ngôn ngữ đã
  lưu), bản thứ hai thoát, bản đầu không bị ảnh hưởng. Chạy song song với bản Python vẫn được (mutex khác tên).
- **Nhật ký**: sau lần mở đầu có `%APPDATA%\PeaMark\peatools.log` với dòng "PeaTools 0.0.1 khởi động". Nếu app tự đóng bất
  thình lình kèm hộp thoại "PeaTools gặp lỗi không mong muốn và phải đóng" thì gửi file này (có dòng `PANIC … tại <file>:<dòng>`).

Xem thêm `THIRD_PARTY_NOTICES.md` cho giấy phép font và thư viện đi kèm.
