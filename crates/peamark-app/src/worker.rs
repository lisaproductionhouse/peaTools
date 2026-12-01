//! Việc chạy nền: mọi lời gọi mạng đều nằm ngoài luồng giao diện.
//!
//! Mỗi việc chạy trên một luồng riêng và gửi kết quả về qua kênh `Msg`; sau mỗi lần gửi gọi `request_repaint()` để
//! giao diện (kể cả khi cửa sổ đang ẩn dưới khay) chạy `logic()` và nhận kết quả.

use std::{
    io::Cursor,
    panic::{self, AssertUnwindSafe},
    sync::mpsc,
    thread,
};

use eframe::egui;
use peamark_core::{
    api::ApiError,
    diag,
    i18n::Lang,
    service::{Service, SyncEvent, SyncRequest},
    session::LoginRequest,
};
use serde_json::Value;

use crate::tools::{LogKind, ToolEvent, ToolId};

/// Ảnh banner lớn hơn mức này (số điểm ảnh) thì bỏ qua, tránh tốn bộ nhớ vì một ảnh bất thường.
const MAX_IMAGE_PIXELS: u64 = 40_000_000;
/// Thu nhỏ ảnh banner về tối đa chừng này điểm ảnh mỗi chiều trước khi đưa lên GPU.
const MAX_IMAGE_SIDE: u32 = 1920;

/// Kết quả một việc nền.
pub enum Msg {
    /// `login.php` khi đăng nhập (mật khẩu hoặc token đã nhớ).
    Login { req: LoginRequest, remember: bool, result: Result<Value, ApiError> },
    /// Một kết quả của vòng đồng bộ (cấu hình hoặc số dư).
    Sync(SyncEvent),
    /// Vòng đồng bộ đã xong (kể cả khi lỗi mạng).
    SyncFinished,
    /// Ảnh nền banner đã tải và giải mã.
    BannerImage { url: String, result: Result<egui::ColorImage, String> },
    /// Kết quả của việc nền thuộc một công cụ (Dung lượng, Dọn dẹp, Lọc file).
    Tool(ToolEvent),
}

#[derive(Clone)]
struct Emitter {
    tx: mpsc::Sender<Msg>,
    ctx: egui::Context,
}

impl Emitter {
    fn send(&self, msg: Msg) {
        // Bên nhận đã đóng (app đang tắt) thì bỏ qua.
        let _ = self.tx.send(msg);
        self.ctx.request_repaint();
    }
}

/// Đầu gửi kết quả của việc nền thuộc công cụ.
#[derive(Clone)]
pub struct ToolOut(Emitter);

impl ToolOut {
    pub fn send(&self, event: ToolEvent) {
        self.0.send(Msg::Tool(event));
    }

    /// `log_txt`: ghi một đoạn vào log của công cụ (`clear` xoá log cũ trước).
    pub fn log(&self, tool: ToolId, kind: LogKind, text: impl Into<String>, clear: bool) {
        self.send(ToolEvent::Log { tool, kind, text: text.into(), clear });
    }

    /// Công cụ đã chạy xong (mở lại các nút).
    pub fn idle(&self, tool: ToolId) {
        self.send(ToolEvent::Idle(tool));
    }
}

/// Nơi giao diện nhận kết quả.
pub struct Inbox {
    rx: mpsc::Receiver<Msg>,
}

impl Inbox {
    /// Lấy mọi kết quả đang chờ (không chặn).
    pub fn drain(&self) -> Vec<Msg> {
        self.rx.try_iter().collect()
    }
}

/// Bộ khởi chạy việc nền.
#[derive(Clone)]
pub struct Tasks {
    service: Service,
    out: Emitter,
}

impl Tasks {
    pub fn new(service: Service, ctx: egui::Context) -> (Tasks, Inbox) {
        let (tx, rx) = mpsc::channel();
        (Tasks { service, out: Emitter { tx, ctx } }, Inbox { rx })
    }

    fn spawn(&self, name: &str, job: impl FnOnce(&Service, &Emitter) + Send + 'static) {
        let service = self.service.clone();
        let out = self.out.clone();
        let spawned = thread::Builder::new().name(format!("peamark-{name}")).spawn(move || job(&service, &out));
        if let Err(e) = spawned {
            diag::log(format!("Không tạo được luồng nền {name}: {e}"));
        }
    }

    /// Chạy một việc của công cụ trên luồng riêng. Việc đó trừ phí, quét/di chuyển file, ghi log sử dụng và gửi kết quả
    /// qua `ToolOut`. Nếu nó panic thì công cụ vẫn được mở khoá lại và người dùng thấy lỗi, thay vì kẹt ở "đang chạy".
    pub fn run_tool(&self, tool: ToolId, job: impl FnOnce(&Service, &ToolOut) + Send + 'static) {
        self.spawn("tool", move |svc, out| {
            let out = ToolOut(out.clone());
            if panic::catch_unwind(AssertUnwindSafe(|| job(svc, &out))).is_err() {
                out.log(tool, LogKind::Error, "Internal error", false);
                out.idle(tool);
            }
        });
    }

    pub fn login(&self, req: LoginRequest, remember: bool) {
        self.spawn("login", move |svc, out| {
            let result = svc.login(&req);
            out.send(Msg::Login { req, remember, result });
        });
    }

    pub fn sync(&self, req: SyncRequest) {
        self.spawn("sync", move |svc, out| {
            svc.run_sync(&req, |event| out.send(Msg::Sync(event)));
            out.send(Msg::SyncFinished);
        });
    }

    /// `_sync_language_to_server`: lỗi mạng thì bỏ qua.
    pub fn report_language(&self, token: String, lang: Lang) {
        self.spawn("lang", move |svc, _| {
            let _ = svc.report_language(&token, lang);
        });
    }

    pub fn fetch_banner_image(&self, url: String) {
        self.spawn("banner-image", move |svc, out| {
            let result = svc.fetch_image(&url).map_err(|e| e.to_string()).and_then(|bytes| decode_banner(&bytes));
            out.send(Msg::BannerImage { url, result });
        });
    }
}

/// Giải mã ảnh banner thành `ColorImage` (RGBA), thu nhỏ nếu quá lớn.
pub fn decode_banner(bytes: &[u8]) -> Result<egui::ColorImage, String> {
    let reader = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format().map_err(|e| e.to_string())?;
    let (w, h) = reader.into_dimensions().map_err(|e| e.to_string())?;
    if (w as u64) * (h as u64) > MAX_IMAGE_PIXELS {
        return Err(format!("ảnh quá lớn: {w}x{h}"));
    }
    let mut img = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    if img.width() > MAX_IMAGE_SIDE || img.height() > MAX_IMAGE_SIDE {
        img = img.resize(MAX_IMAGE_SIDE, MAX_IMAGE_SIDE, image::imageops::FilterType::Lanczos3);
    }
    let rgba = img.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Ok(egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32) -> Vec<u8> {
        let img = image::RgbaImage::from_pixel(w, h, image::Rgba([10, 200, 30, 255]));
        let mut out = Vec::new();
        img.write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
        out
    }

    #[test]
    fn decodes_png_to_color_image() {
        let img = decode_banner(&png(8, 4)).unwrap();
        assert_eq!(img.size, [8, 4]);
        assert_eq!(img.pixels[0], egui::Color32::from_rgb(10, 200, 30));
    }

    #[test]
    fn large_images_are_downscaled_keeping_aspect() {
        let img = decode_banner(&png(4000, 200)).unwrap();
        assert_eq!(img.size[0], MAX_IMAGE_SIDE as usize);
        assert_eq!(img.size[1], 96); // 200 * 1920 / 4000
    }

    #[test]
    fn garbage_is_an_error_not_a_panic() {
        assert!(decode_banner(b"not an image").is_err());
        assert!(decode_banner(&[]).is_err());
    }
}
