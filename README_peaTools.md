# PeaMark Desktop

**Bộ công cụ cho nhiếp ảnh gia và người dựng video — chạy trực tiếp trên Windows.**

`Phiên bản 0.1.0 (Beta)` · Windows 10/11 · [peamark.com](https://peamark.com)

---

## Giới thiệu

PeaMark Desktop gom các công cụ của **PeaMark Tools** vào một ứng dụng Windows độc lập: chuyển preset Lightroom sang Capture One, chuyển project giữa Premiere/DaVinci/Final Cut và CapCut, lọc đúng file RAW theo danh sách ảnh khách chọn, dọn file thừa, chọn file vừa khít dung lượng ổ lưu trữ, và chuẩn bị kịch bản cho máy nhắc chữ.

Ứng dụng dùng **chung tài khoản và chung giao diện với bản web**, nhưng làm việc trực tiếp với thư mục trên máy bạn — không cần mở trình duyệt, không cần cài Python.

## Phù hợp với ai?

- **Nhiếp ảnh gia, studio ảnh** — lọc đúng RAW theo ảnh khách chọn, dọn bản thừa, gom file cho vừa ổ lưu trữ.
- **Người dựng video** — chuyển project qua lại giữa Premiere/DaVinci/Final Cut và CapCut.
- **Retoucher** — mang preset Lightroom sang Capture One.
- **Người quay video** — soạn và đánh dấu kịch bản cho máy nhắc chữ.

## Các công cụ

| Công cụ | Dùng để |
|---|---|
| **Peacue** | Soạn kịch bản máy nhắc chữ: nạp từ Google Doc, file `.txt` hoặc dán trực tiếp; đánh dấu màu |
| **NLE Convert** | Chuyển project giữa XML (Premiere / DaVinci / Final Cut) và CapCut, cả hai chiều |
| **LR → C1** | Chuyển preset Lightroom (`.xmp`, `.lrtemplate`) sang style Capture One (`.costyle`) |
| **Lọc File** | Tạo danh sách file RAW và lọc ra đúng RAW tương ứng với ảnh khách đã chọn |
| **Dọn Dẹp** | Tìm và dọn sidecar lẻ, ảnh không phải RAW đã có bản gốc, ảnh trùng |
| **Dung lượng** | Chọn tổ hợp file/thư mục vừa khít một giới hạn dung lượng |

### Peacue — Máy nhắc chữ (Teleprompter)

Nạp kịch bản, lưu ngay trên máy và đánh dấu những chỗ cần nhấn khi đọc.

1. Chọn cách nạp văn bản: **Google Doc Link**, **Tải file văn bản** hoặc **Dán nội dung**.
2. Lưu văn bản — dữ liệu nằm trong ứng dụng, trên máy bạn.
3. Dùng công cụ đánh dấu để tô màu (hoặc bỏ tô) các đoạn cần chú ý.

> Với Google Doc, hãy bật chia sẻ **"Bất kỳ ai có liên kết đều có thể xem"** để ứng dụng đọc được nội dung.

### NLE Convert — Premiere / DaVinci / Final Cut ⟷ CapCut

Hai chiều chuyển đổi, mỗi chiều là một công cụ riêng:

- **FCP7 (Premiere) → CapCut** — chọn file `.xml` xuất từ Premiere/DaVinci/Final Cut. Nếu thiếu file media, hộp thoại *relink* cho phép chọn lại để chuyển đổi tiếp. Kết quả là project CapCut.
- **CapCut → FCP7 (Premiere)** — chọn thư mục project CapCut để xuất ra `.xml` dùng được trong Premiere/DaVinci/Final Cut. Ứng dụng đọc thêm timecode từ file media khi có.

Chuyển đổi tính phí theo lượt; mức phí hiển thị ngay trong công cụ.

### LR → C1 — Lightroom Preset → Capture One Style

1. Chọn file Lightroom `.xmp` hoặc `.lrtemplate` (ứng dụng tự nhận diện định dạng).
2. Bấm chuyển đổi — file được gửi lên máy chủ PeaMark để xử lý.
3. Nhận về file `.costyle` để dùng trong Capture One.

### Lọc File — Lọc RAW theo ảnh khách chọn

Chọn **Thư mục RAW gốc** (ứng dụng chỉ đọc tên file, không đọc nội dung), sau đó:

- **Tạo danh sách file (`.txt`)** theo các định dạng bạn chọn.
- **Lọc RAW thông minh** — tìm RAW tương ứng từ một trong ba nguồn tham chiếu:
  1. thư mục ảnh tham chiếu (ảnh khách đã chọn),
  2. file `.txt` chứa danh sách tên,
  3. tự quét ảnh JPG/PNG đã chọn ngay trong thư mục RAW gốc.
- Kết quả hiển thị thống kê **Tổng RAW / Khớp / Lỗi-Trùng** và xuất hai file: `RAW_Can_Giu.txt` (RAW cần giữ) và `Danh_sach_kiem_tra_lai.txt` (không tìm thấy hoặc bị trùng tên).

### Dọn Dẹp — Dọn file thừa trong thư mục

Chọn thư mục (quét cả thư mục con) và một trong ba chế độ:

| Chế độ | Tìm gì |
|---|---|
| **Sidecar lẻ** | File `.xmp`, `.xml`, `.edl`, `.thm`, `.acr` không còn file gốc đi kèm |
| **Ảnh NON-RAW** | Ảnh JPG/PNG/TIFF/PSD/WEBP/DNG đã có RAW hoặc video gốc cùng tên — chọn định dạng muốn giữ lại |
| **Ảnh trùng** | File ảnh trùng lặp (cùng thư mục, cùng dung lượng) — giữ lại một bản |

Tuỳ chọn cho chế độ ảnh trùng: **giữ file được sửa gần nhất** và **đổi tên file giữ lại** để bỏ đuôi thừa (`_1`, `_copy`…).

**Trên bản desktop, file không bị xoá thẳng** mà được **dời vào thư mục con `To_Delete`** ngay trong thư mục gốc — bạn có thể kiểm tra lại và hoàn tác bằng cách dời file trở lại.

### Dung lượng — Chọn file vừa khít một giới hạn

Dùng khi cần gom file vào ổ/đĩa có dung lượng cố định (mặc định 14.8 GB).

1. Chọn một hoặc nhiều thư mục nguồn (**Thêm thư mục**).
2. Chọn loại muốn đưa vào: **Folder**, **Video**, **RAW**, **Ảnh**.
3. Nhập giới hạn dung lượng và dung lượng đã dùng.
4. Chọn chế độ:
   - **Tổ hợp** — tìm tổ hợp file sát giới hạn nhất.
   - **Lần lượt** — lấy theo thứ tự tên cho đến khi đầy.
5. Bấm **Quét & Tính Toán**. File đi kèm (`.xmp`, `.xml`, `.edl`, `.thm`, `.acr`) luôn được gom cùng file chính.
6. Sao chép danh sách tên, hoặc **sao chép trực tiếp các file đã chọn** sang thư mục đích.

## Bản desktop có gì hơn bản web?

| | Bản web | Bản desktop |
|---|---|---|
| Chọn thư mục | Chọn thư mục thật chỉ có trên trình duyệt Chromium (Chrome, Edge) | Hộp thoại chọn thư mục của Windows (Dọn Dẹp, Dung lượng) |
| Dọn Dẹp | Xoá vĩnh viễn file tìm thấy | Dời vào `To_Delete`, có thể hoàn tác |
| Dung lượng | Sao chép danh sách tên file vào clipboard | Thêm **sao chép file trực tiếp** (kể cả thư mục) sang nơi đích |
| Quét thư mục lớn | Chạy bằng JavaScript trong trình duyệt | Chạy bằng Rust (native) trong Dọn Dẹp và Dung lượng |
| Đăng nhập | Theo phiên web | Lưu phiên, tự đăng nhập lại ở lần mở sau |
| Cài đặt | Không cần | Ứng dụng độc lập — không cần trình duyệt, không cần Python |

## Tài khoản, Gold và Xu

- Đăng nhập bằng **tài khoản PeaMark** (email và mật khẩu) — cùng tài khoản đang dùng trên web.
- Thanh trên cùng hiển thị email, số **Gold** và **Xu** hiện có, cùng nút **Đăng xuất**.
- Gold và Xu là số dư dùng để trả phí cho các công cụ tính phí; **Xu có thời hạn sử dụng**.
- Công cụ nào tính phí sẽ có nhãn Gold ngay cạnh tên tab (hoặc trong công cụ). Mức phí do hệ thống cấu hình và có thể thay đổi.
- Ứng dụng nhớ phiên đăng nhập nên bạn không phải gõ lại mật khẩu mỗi lần mở.

## Bắt đầu nhanh

1. Cài đặt: chạy bộ cài (`.exe` hoặc `.msi`) do PeaMark cung cấp.
2. Mở **PeaMark** và đăng nhập.
3. Chọn công cụ ở thanh tab.
4. Chọn thư mục hoặc file cần xử lý, rồi bấm chạy.

## Dữ liệu của bạn được xử lý thế nào?

| Công cụ | Dữ liệu rời khỏi máy |
|---|---|
| **Peacue** | Không. Văn bản lưu cục bộ trong ứng dụng. (Nạp từ Google Doc: ứng dụng tải nội dung tài liệu từ `docs.google.com`.) |
| **NLE Convert** | Gửi lên máy chủ PeaMark: nội dung file XML / project CapCut (có thể chứa đường dẫn tới media), thiết lập chuyển đổi và bảng timecode. **Không gửi file video/audio gốc.** |
| **LR → C1** | Gửi file `.xmp` / `.lrtemplate` bạn chọn lên máy chủ để chuyển đổi, nhận về `.costyle`. |
| **Lọc File** | Không gửi file hay ảnh; chỉ đọc tên file trên máy. |
| **Dọn Dẹp** | Xử lý hoàn toàn trên máy. |
| **Dung lượng** | Xử lý hoàn toàn trên máy. |

Ngoài ra:

- Với một số công cụ, ứng dụng gửi về máy chủ một bản ghi **thống kê lượt dùng** (tên công cụ, số lượng file, thiết lập…) — không gồm nội dung file.
- Khi đăng nhập, email và mật khẩu được gửi tới `peamark.com` qua HTTPS. Ứng dụng chỉ lưu **token đăng nhập** trên máy, không lưu mật khẩu.

## Yêu cầu hệ thống

- Windows 10 hoặc 11.
- Microsoft Edge **WebView2 Runtime** (đã có sẵn trên Windows 11 và hầu hết Windows 10 đã cập nhật).
- Kết nối Internet để đăng nhập và dùng các công cụ cần máy chủ (NLE Convert, LR → C1).

## Lưu ý khi dùng bản Beta

- Cần **đăng nhập** mới vào được ứng dụng (bản web cho xem trước một số tab khi chưa đăng nhập).
- **Peacue:** nút **Xem** (mở máy nhắc chữ) được thiết kế cho bản web — trên bản desktop, tính năng này đang được hoàn thiện.
- **Lọc File** và **NLE Convert** đang trong quá trình kiểm thử trên bản desktop.
- **Dự kiến bổ sung:** khay hệ thống, tự khởi động cùng Windows, chỉ cho phép chạy một cửa sổ, thanh tiêu đề theo giao diện sáng/tối.

---

## Dành cho nhà phát triển

**Công nghệ:** Tauri 2 (Rust) · React 18 · TypeScript · Vite. Giao diện dùng chung hệ CSS thiết kế (design tokens) với PeaMark web.

```
src/                   Giao diện (React/TypeScript)
  pages/               ToolsPage.tsx, LoginPage.tsx
  context/             AuthContext (đăng nhập), I18nContext (ngôn ngữ)
  lib/fsAdapter.ts     Lớp truy cập file qua Tauri (chọn thư mục, quét, copy, dời, đổi tên)
  styles/              CSS theo tầng: tokens → typography → utilities → … → desktop-overrides
src-tauri/             Backend Rust
  src/commands/        fs_ops.rs — quét thư mục, copy, dời file, đổi tên
  capabilities/        default.json — quyền cho plugin dialog, fs, http
```

**Chạy thử và đóng gói** (cần Node.js và Rust):

```bash
npm install
npm run tauri dev      # chạy chế độ phát triển
npm run tauri build    # đóng gói bộ cài Windows
```

**Ghi chú:**

- Yêu cầu mạng đi qua plugin HTTP của Tauri và chỉ được phép tới `peamark.com` và `docs.google.com` (khai báo trong `capabilities/default.json`).
- Mọi điều chỉnh CSS riêng cho desktop nằm trong `styles/desktop-overrides.css`, các file CSS gốc của web được giữ nguyên.
- Khi phát hành, nên **ký số** (code signing) cho bộ cài để Windows SmartScreen không cảnh báo nhà phát hành không xác định.
