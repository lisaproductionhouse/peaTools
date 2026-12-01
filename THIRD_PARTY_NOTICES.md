# Thành phần của bên thứ ba

Các font dưới đây được nhúng thẳng vào tệp chạy `PeaTools.exe`. Toàn văn giấy phép nằm trong
`crates/peamark-app/assets/fonts/` và `crates/peamark-app/assets/licenses/`; khi phát hành bản cài đặt cần đính kèm
thư mục này (hoặc tệp này cùng các giấy phép) cùng với chương trình.

## Be Vietnam Pro (font giao diện chính)

- Tệp: `crates/peamark-app/assets/fonts/BeVietnamPro-Regular.ttf`, `BeVietnamPro-SemiBold.ttf`.
- Tác giả: The Be Vietnam Pro Project Authors, https://github.com/bettergui/BeVietnamPro
- Giấy phép: SIL Open Font License 1.1 (toàn văn ở `crates/peamark-app/assets/fonts/BeVietnamPro-OFL.txt`).
- Lý do dùng: font đi kèm egui thiếu nhiều chữ Việt có dấu dựng sẵn (ạ, ợ, ế, ệ, ố, ụ…).
- Nguồn tải: https://github.com/google/fonts/tree/main/ofl/bevietnampro

## Font đi kèm thư viện egui (crate `epaint_default_fonts` 0.37)

Crate này (và egui) phát hành theo giấy phép MIT hoặc Apache-2.0. Các font trong đó giữ giấy phép riêng:

| Font | Dùng để | Giấy phép | Toàn văn |
| --- | --- | --- | --- |
| Noto Emoji (`NotoEmoji-Regular`) | biểu tượng đơn sắc trên thanh bên (🔒 ⚡ 🌙 …) | SIL OFL 1.1 | `assets/licenses/NotoEmoji-OFL.txt` |
| emoji-icon-font (John Slegers) | biểu tượng đơn sắc bổ sung | MIT | `assets/licenses/emoji-icon-font-MIT.txt` |
| egui-icons (tập con của emoji-icon-font) | 5 logo hệ điều hành của egui | MIT | `assets/licenses/egui-icons-README.txt` |
| Ubuntu-Light | font dự phòng | Ubuntu Font Licence 1.0 | `assets/licenses/Ubuntu-Light-UFL.txt` |
| Hack Regular | ký hiệu dự phòng (ví dụ mũi tên "→") | MIT (Hack, Source Foundry); phần gốc DejaVu thuộc phạm vi công cộng; phần gốc Bitstream Vera theo Bitstream Vera License | `assets/licenses/Hack-LICENSE.txt` |

## Font hệ thống

Chữ Hán (tiếng Trung) không được nhúng: chương trình dùng font có sẵn của Windows (ví dụ Microsoft YaHei) qua
tính năng `system_fonts` của eframe.

## Thư viện Rust

Các thư viện Rust (egui/eframe, ureq, serde…) có giấy phép riêng của từng crate (phần lớn MIT hoặc Apache-2.0). Danh sách
đầy đủ xem bằng `cargo tree` hoặc `cargo about` / `cargo license`.

Thư viện có yêu cầu giữ nguyên thông báo bản quyền khi phát hành bản chạy:

| Thư viện | Dùng để | Giấy phép | Toàn văn |
| --- | --- | --- | --- |
| `rfd` 0.18 (© 2022 Bartłomiej Maryńczak) | hộp thoại chọn thư mục/file kiểu Windows (Bước 2) | MIT | `assets/licenses/rfd-MIT.txt` |

## Biểu tượng ứng dụng

`crates/peamark-app/assets/PeaTools.ico` (hạt đậu vàng) là hình do chủ dự án PeaTools cung cấp, không phải thành phần
của bên thứ ba. Tệp được nhúng vào `PeaTools.exe` bằng `build.rs` (thư viện `embed-resource`, giấy phép MIT) và vào mã
chương trình để vẽ cửa sổ, khay hệ thống và logo thanh bên.
