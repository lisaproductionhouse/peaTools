# PeaTools (GPUI)

Bộ công cụ desktop cho Windows: NLE Convert (CapCut ↔ FCP7/Premiere), Preset (LR ↔ C1), C1 → XMP Mix,
Tạo list, Lọc & Sao chép, Dọn dẹp và Dung lượng.

## Build và chạy

Cần Rust 1.100 trở lên và Visual Studio Build Tools (MSVC, Windows SDK).

```
cargo run              # bản debug
cargo build --release  # target\release\peatools.exe
cargo test --workspace
```

## Cấu trúc

- `src/ui`, `src/state.rs`: giao diện GPUI.
- `src/services`: hợp đồng `Backend` / `Processor` và phần nối vào lõi (`live/`).
- `crates/peatools-core`: máy chủ, phiên đăng nhập, logic các công cụ, tích hợp Windows (không có giao diện).
- `assets`: icon của file `.exe` (`PeaTools.ico`) và của khay (`tray-32.rgba`, ảnh 32×32 RGBA thô). Đổi icon thì
  thay cả hai.

## Dữ liệu trên máy

- Cấu hình: `%APPDATA%\PeaMark\peamark_config.json` (dùng chung với bản egui, giữ được đăng nhập đã nhớ).
- Nhật ký lỗi: `%APPDATA%\PeaMark\peatools.log`.

Bản debug có thể trỏ sang máy chủ thử bằng biến môi trường `PEATOOLS_API_BASE`.
