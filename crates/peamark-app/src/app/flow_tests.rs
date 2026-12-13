//! Kiểm thử luồng của `PeaMarkApp` không cần cửa sổ thật:
//! - máy chủ HTTP giả (`MockServer`) đóng vai server PHP và ghi lại từng request;
//! - egui chạy không có GPU: `run_ui` cho khung hình đầy đủ, `run_logic` cho lúc cửa sổ ẩn dưới khay (đúng như eframe);
//! - các điểm tiếp xúc hệ điều hành (mở trình duyệt, khay, thoát) được thay bằng bản giả trong `Hooks`.

use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, VecDeque},
    path::PathBuf,
    rc::Rc,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

use eframe::egui::{self, Rect, ViewportCommand, ViewportEvent, ViewportId, ViewportInfo, pos2, vec2};
use peamark_core::{
    api::ApiClient,
    config::{LocalConfig, Theme},
    i18n::{Lang, tooltip, tr},
    service::Service,
    session::{Session, cost_label},
    testutil::{MockServer, Recorded, Reply},
    tools::space::ExplorerTask,
};
use serde_json::{Value, json};

use super::*;
use crate::{
    theme,
    tools::filter::FilterMode,
    ui::{SIDEBAR_PAD_X, SIDEBAR_WIDTH},
};

// ----- Máy chủ giả -----------------------------------------------------------------------------------------------

/// Nội dung các phản hồi của server; test sửa giữa chừng để mô phỏng server đổi ý.
#[derive(Clone)]
struct Script {
    config: String,
    password_login: String,
    token_login: String,
    balance: String,
    image: Vec<u8>,
    /// Phản hồi và mã trạng thái của `deduct_balance.php`.
    deduct: String,
    deduct_status: u16,
    /// Phản hồi của `log_usage.php`.
    log_usage: String,
    /// Phản hồi của `lr_xmp_to_c1.php` và `c1_to_xmp.php`. Hai endpoint này trừ phí ngay trong request chuyển đổi (không
    /// có `deduct_balance.php`) nên phản hồi mang theo số dư mới.
    lr_convert: String,
    /// Tab Preset gửi từng file Lightroom của cả thư mục thành một request riêng: file nào có tên (trường `filename` của
    /// request) trong bảng này thì nhận phản hồi riêng, các file còn lại nhận `lr_convert`.
    lr_by_file: HashMap<String, String>,
    c1x_convert: String,
    /// Phản hồi của `capcut_to_fcp7.php` và `fcp7_to_capcut.php` (hai chiều của NLE Convert, cũng trừ phí ngay trong
    /// request chuyển đổi).
    capcut_to_fcp7: String,
    fcp7_to_capcut: String,
}

fn ok_login(gold: i64) -> String {
    json!({"status": "success", "gold": gold, "coin": 3, "coin_expiry": "2099-12-01 00:00:00", "auth_token": "jwt.new"})
        .to_string()
}

/// Phản hồi `deduct_balance.php` thành công: số dư mới và số vừa trừ.
fn ok_deduct(new_gold: i64, new_coin: i64, gold_deducted: i64, coin_deducted: i64) -> String {
    json!({
        "status": "success",
        "new_gold": new_gold,
        "new_coin": new_coin,
        "gold_deducted": gold_deducted,
        "coin_deducted": coin_deducted,
    })
    .to_string()
}

/// Phản hồi `lr_xmp_to_c1.php` thành công: nội dung `.costyle` kèm số dư mới và số vừa trừ (Gold).
fn ok_lr(content: &str, new_gold: i64, gold_deducted: i64) -> String {
    json!({
        "status": "success",
        "costyle_content": content,
        "new_gold": new_gold,
        "new_coin": 3,
        "gold_deducted": gold_deducted,
        "coin_deducted": 0,
    })
    .to_string()
}

/// Phản hồi `c1_to_xmp.php` thành công: kết quả từng file (`results`) kèm số dư mới và số vừa trừ (Gold).
fn ok_batch(results: Value, new_gold: i64, gold_deducted: i64) -> String {
    json!({
        "status": "success",
        "results": results,
        "new_gold": new_gold,
        "new_coin": 3,
        "gold_deducted": gold_deducted,
        "coin_deducted": 0,
    })
    .to_string()
}

/// Phản hồi `capcut_to_fcp7.php` / `fcp7_to_capcut.php` thành công: nội dung kết quả (`result_file`) kèm số dư mới và số
/// vừa trừ (Gold).
fn ok_nle(result_file: &str, new_gold: i64, gold_deducted: i64) -> String {
    json!({
        "status": "success",
        "result_file": result_file,
        "new_gold": new_gold,
        "new_coin": 3,
        "gold_deducted": gold_deducted,
        "coin_deducted": 0,
    })
    .to_string()
}

fn png_bytes() -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(8, 4, image::Rgba([10, 20, 30, 255]));
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

impl Default for Script {
    fn default() -> Script {
        Script {
            config: json!({"latest_version": "0.0.1", "notifications": []}).to_string(),
            password_login: ok_login(12),
            token_login: ok_login(12),
            balance: ok_login(12),
            image: png_bytes(),
            deduct: ok_deduct(10, 3, 2, 0),
            deduct_status: 200,
            log_usage: r#"{"status": "success"}"#.to_string(),
            lr_convert: ok_lr("<costyle/>", 11, 1),
            lr_by_file: HashMap::new(),
            c1x_convert: ok_batch(json!([]), 11, 1),
            capcut_to_fcp7: ok_nle("<xmeml/>", 7, 5),
            fcp7_to_capcut: ok_nle(r#"{"draft_content": {}, "draft_meta_info": {}}"#, 7, 5),
        }
    }
}

fn start_server(script: &Arc<Mutex<Script>>) -> MockServer {
    let script = Arc::clone(script);
    MockServer::start(move |rec| {
        let s = script.lock().unwrap().clone();
        match (rec.method.as_str(), rec.path.as_str()) {
            ("GET", "/app_config.json") => Reply::json(200, &s.config),
            // Phân biệt ba kiểu gọi login.php theo payload (như server thật phân biệt theo trường gửi lên).
            ("POST", "/login.php") if rec.body.contains("password=") => Reply::json(200, &s.password_login),
            ("POST", "/login.php") if rec.body.contains("email=") => Reply::json(200, &s.token_login),
            ("POST", "/login.php") => Reply::json(200, &s.balance),
            ("GET", "/banner.png") => Reply::bytes(200, "image/png", s.image),
            ("POST", "/deduct_balance.php") => Reply::json(s.deduct_status, &s.deduct),
            ("POST", "/log_usage.php") => Reply::json(200, &s.log_usage),
            ("POST", "/lr_xmp_to_c1.php") => {
                let by_name = field_opt(rec, "filename").and_then(|name| s.lr_by_file.get(&name));
                Reply::json(200, by_name.unwrap_or(&s.lr_convert))
            }
            ("POST", "/c1_to_xmp.php") => Reply::json(200, &s.c1x_convert),
            ("POST", "/capcut_to_fcp7.php") => Reply::json(200, &s.capcut_to_fcp7),
            ("POST", "/fcp7_to_capcut.php") => Reply::json(200, &s.fcp7_to_capcut),
            _ => Reply::json(404, "{}"),
        }
    })
}

fn paths(reqs: &[Recorded]) -> Vec<String> {
    reqs.iter().map(|r| format!("{} {}", r.method, r.path)).collect()
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' => {
                let hex = bytes.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok());
                match hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                    Some(b) => {
                        out.push(b);
                        i += 2;
                    }
                    None => out.push(b'%'),
                }
            }
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Giá trị của một trường trong thân form-urlencoded của request, `None` nếu request không có trường đó.
fn field_opt(req: &Recorded, name: &str) -> Option<String> {
    req.body.split('&').find_map(|pair| {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        (percent_decode(k) == name).then(|| percent_decode(v))
    })
}

/// Như `field_opt` nhưng thiếu trường là lỗi của test.
fn field(req: &Recorded, name: &str) -> String {
    field_opt(req, name).unwrap_or_else(|| panic!("thiếu trường {name} trong {:?}", req.body))
}

// ----- Khung chạy app --------------------------------------------------------------------------------------------

struct Setup {
    /// (email, token) đã ghi nhớ trong config.
    saved: Option<(&'static str, &'static str)>,
    lang: Lang,
    theme: Theme,
    min_to_tray: bool,
}

impl Default for Setup {
    fn default() -> Setup {
        Setup { saved: None, lang: Lang::Vi, theme: Theme::Dark, min_to_tray: true }
    }
}

/// Các dòng "loại file" của một hộp mở/lưu: (tên, các đuôi).
type OwnedTypes = Vec<(String, Vec<String>)>;

fn owned_types(types: &[FileType<'_>]) -> OwnedTypes {
    types.iter().map(|(name, exts)| (name.to_string(), exts.iter().map(|e| e.to_string()).collect())).collect()
}

/// Một lần mở hộp chọn file.
#[derive(Clone, Debug, PartialEq)]
struct FileCall {
    title: Option<String>,
    /// Tên file điền sẵn trong hộp (`initialfile`).
    file_name: Option<String>,
    types: OwnedTypes,
}

/// Hộp chọn thư mục/file/lưu file và việc mở Explorer giả: trả lời theo kịch bản và ghi lại các lần gọi.
#[derive(Default)]
struct Picks {
    /// Câu trả lời lần lượt cho từng lần mở hộp chọn thư mục (`None` là người dùng huỷ). Hết kịch bản thì coi là huỷ.
    folders: VecDeque<Option<PathBuf>>,
    files: VecDeque<Option<PathBuf>>,
    saves: VecDeque<Option<PathBuf>>,
    /// (tiêu đề, thư mục mở sẵn).
    folder_calls: Vec<(String, String)>,
    file_calls: Vec<FileCall>,
    /// (tên file gợi ý, các loại file).
    save_calls: Vec<(String, OwnedTypes)>,
    /// Thư mục mở sẵn của từng lần mở hộp "Lưu" (cùng thứ tự với `save_calls`).
    save_dirs: Vec<String>,
    reveals: Vec<Vec<ExplorerTask>>,
    reveal_error: Option<String>,
}

struct Harness {
    app: PeaMarkApp,
    picks: Arc<Mutex<Picks>>,
    ctx: egui::Context,
    server: MockServer,
    script: Arc<Mutex<Script>>,
    config_path: PathBuf,
    opened: Rc<RefCell<Vec<String>>>,
    quits: Rc<Cell<u32>>,
    tray_shown: Rc<Cell<u32>>,
    tray_fails: Rc<Cell<bool>>,
    tray_queue: Rc<RefCell<VecDeque<TrayAction>>>,
    /// Mọi đoạn chữ app đã yêu cầu chép vào clipboard (`Context::copy_text`), theo thứ tự, lấy từ đầu ra của khung hình.
    copied: Vec<String>,
}

fn temp_config(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("peamark-app-{}-{}", std::process::id(), name));
    let _ = std::fs::remove_dir_all(&dir);
    dir.join("peamark_config.json")
}

/// Khay giả: ngoài Windows `Tray` là kiểu rỗng nên dựng được; trên Windows không dựng được khay thật trong test.
fn fake_tray() -> Result<Tray, String> {
    #[cfg(not(windows))]
    {
        Ok(Tray)
    }
    #[cfg(windows)]
    {
        Err("không tạo khay thật trong test".to_string())
    }
}

fn raw() -> egui::RawInput {
    egui::RawInput { screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1120.0, 740.0))), ..Default::default() }
}

fn raw_with_close_request() -> egui::RawInput {
    let mut raw = raw();
    let info = ViewportInfo { events: vec![ViewportEvent::Close], ..Default::default() };
    raw.viewports = std::iter::once((ViewportId::ROOT, info)).collect();
    raw
}

/// Toàn bộ chữ đã vẽ ra trong một khung hình, cách nhau bằng xuống dòng.
fn painted_text(out: &egui::FullOutput) -> String {
    fn walk(shape: &egui::epaint::Shape, acc: &mut String) {
        match shape {
            egui::epaint::Shape::Text(t) => {
                acc.push_str(t.galley.text());
                acc.push('\n');
            }
            egui::epaint::Shape::Vec(list) => list.iter().for_each(|s| walk(s, acc)),
            _ => {}
        }
    }
    let mut acc = String::new();
    for clipped in &out.shapes {
        walk(&clipped.shape, &mut acc);
    }
    acc
}

/// Khung bao của dòng chữ đã vẽ có nội dung đúng bằng `label` (dòng đầu tiên tìm thấy). Chữ nằm ngoài vùng nhìn thấy (ví
/// dụ dưới mép của vùng cuộn) không được vẽ nên không có trong kết quả.
fn painted_text_rect(out: &egui::FullOutput, label: &str) -> Option<Rect> {
    fn find(shape: &egui::epaint::Shape, label: &str) -> Option<Rect> {
        match shape {
            egui::epaint::Shape::Text(t) if t.galley.text() == label => Some(shape.visual_bounding_rect()),
            egui::epaint::Shape::Vec(list) => list.iter().find_map(|s| find(s, label)),
            _ => None,
        }
    }
    out.shapes.iter().find_map(|clipped| find(&clipped.shape, label))
}

/// Tâm của dòng chữ đã vẽ có nội dung đúng bằng `label`.
fn painted_text_center(out: &egui::FullOutput, label: &str) -> Option<egui::Pos2> {
    painted_text_rect(out, label).map(|rect| rect.center())
}

fn commands_of(out: &egui::FullOutput) -> Vec<ViewportCommand> {
    out.viewport_output.get(&ViewportId::ROOT).map(|v| v.commands.clone()).unwrap_or_default()
}

impl Harness {
    fn new(name: &str, setup: Setup, script: Script) -> Harness {
        let script = Arc::new(Mutex::new(script));
        let server = start_server(&script);
        {
            // Địa chỉ server chỉ biết sau khi khởi động: cấu hình dùng `__BASE__` làm chỗ giữ.
            let mut s = script.lock().unwrap();
            s.config = s.config.replace("__BASE__", &server.base);
        }
        let config_path = temp_config(name);
        LocalConfig {
            user: setup.saved.map(|s| s.0.to_string()).unwrap_or_default(),
            token: setup.saved.map(|s| s.1.to_string()).unwrap_or_default(),
            lang: setup.lang,
            theme: setup.theme,
            min_to_tray: setup.min_to_tray,
        }
        .save(&config_path)
        .unwrap();
        let session = Session::load(config_path.clone(), None);

        let opened = Rc::new(RefCell::new(Vec::new()));
        let quits = Rc::new(Cell::new(0));
        let tray_shown = Rc::new(Cell::new(0));
        let tray_fails = Rc::new(Cell::new(false));
        let tray_queue = Rc::new(RefCell::new(VecDeque::new()));
        let picks = Arc::new(Mutex::new(Picks::default()));
        let hooks = Hooks {
            open_url: {
                let opened = Rc::clone(&opened);
                Box::new(move |url| {
                    opened.borrow_mut().push(url.to_string());
                    Ok(())
                })
            },
            tray_show: {
                let (shown, fails) = (Rc::clone(&tray_shown), Rc::clone(&tray_fails));
                Box::new(move |_, _| {
                    if fails.get() {
                        return Err("khay không khả dụng".to_string());
                    }
                    shown.set(shown.get() + 1);
                    fake_tray()
                })
            },
            tray_poll: {
                let queue = Rc::clone(&tray_queue);
                Box::new(move || queue.borrow_mut().pop_front())
            },
            quit: {
                let quits = Rc::clone(&quits);
                Box::new(move || quits.set(quits.get() + 1))
            },
            pick_folder: {
                let picks = Arc::clone(&picks);
                Box::new(move |title, start| {
                    let mut p = picks.lock().unwrap();
                    p.folder_calls.push((title.to_string(), start.to_string()));
                    p.folders.pop_front().flatten()
                })
            },
            pick_file: {
                let picks = Arc::clone(&picks);
                Box::new(move |title, file_name, types| {
                    let mut p = picks.lock().unwrap();
                    p.file_calls.push(FileCall {
                        title: title.map(str::to_string),
                        file_name: file_name.map(str::to_string),
                        types: owned_types(types),
                    });
                    p.files.pop_front().flatten()
                })
            },
            pick_save: {
                let picks = Arc::clone(&picks);
                Box::new(move |dir, name, types| {
                    let mut p = picks.lock().unwrap();
                    p.save_dirs.push(dir.to_string());
                    p.save_calls.push((name.to_string(), owned_types(types)));
                    p.saves.pop_front().flatten()
                })
            },
            reveal: {
                let picks = Arc::clone(&picks);
                Arc::new(move |tasks| {
                    let mut p = picks.lock().unwrap();
                    p.reveals.push(tasks.to_vec());
                    p.reveal_error.clone().map_or(Ok(()), Err)
                })
            },
        };

        let ctx = egui::Context::default();
        theme::setup(&ctx);
        let service = Service::with_api(ApiClient::new_no_proxy(&server.base));
        let app = PeaMarkApp::with_service(ctx.clone(), session, service, hooks);
        Harness {
            app,
            picks,
            ctx,
            server,
            script,
            config_path,
            opened,
            quits,
            tray_shown,
            tray_fails,
            tray_queue,
            copied: Vec::new(),
        }
    }

    fn set_script(&self, edit: impl FnOnce(&mut Script)) {
        edit(&mut self.script.lock().unwrap());
    }

    /// Một khung hình đầy đủ như eframe: `logic` rồi `ui`.
    fn frame_with(&mut self, input: egui::RawInput) -> egui::FullOutput {
        let ctx = self.ctx.clone();
        let app = &mut self.app;
        let out = ctx.run_ui(input, |ui| {
            app.tick(&ui.ctx().clone());
            app.show(ui);
        });
        // Lệnh chép clipboard đi theo đầu ra của khung hình; ghi lại để test xem app đã chép gì.
        self.copied.extend(out.platform_output.commands.iter().filter_map(|command| match command {
            egui::OutputCommand::CopyText(text) => Some(text.clone()),
            _ => None,
        }));
        out
    }

    fn frame(&mut self) -> egui::FullOutput {
        self.frame_with(raw())
    }

    /// Cửa sổ đang ẩn: eframe không chạy khung hình nào, chỉ gọi `logic` qua `run_logic`.
    fn logic_only(&mut self) -> Vec<ViewportCommand> {
        let ctx = self.ctx.clone();
        let app = &mut self.app;
        let out = ctx.run_logic(&raw(), |ctx| app.tick(ctx));
        out.viewport_commands.get(&ViewportId::ROOT).cloned().unwrap_or_default()
    }

    /// Một nhịp như eframe: cửa sổ ẩn thì chỉ `logic`, hiện thì cả khung hình.
    fn step(&mut self) {
        if self.app.hidden {
            self.logic_only();
        } else {
            self.frame().drop_without_applying_deltas();
        }
    }

    /// Chạy từng nhịp cho tới khi `cond` đúng (tối đa 15 giây).
    fn pump_until(&mut self, what: &str, mut cond: impl FnMut(&PeaMarkApp) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            self.step();
            if cond(&self.app) {
                return;
            }
            assert!(Instant::now() < deadline, "hết giờ chờ: {what}");
            thread::sleep(Duration::from_millis(5));
        }
    }

    /// Như `pump_until` nhưng điều kiện xét trên các request server đã nhận.
    fn pump_until_requests(&mut self, what: &str, cond: impl Fn(&[Recorded]) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            self.step();
            if cond(&self.server.requests()) {
                return;
            }
            assert!(Instant::now() < deadline, "hết giờ chờ: {what}");
            thread::sleep(Duration::from_millis(5));
        }
    }

    /// Chờ một vòng đồng bộ chạy xong hẳn.
    fn pump_sync_done(&mut self) {
        self.pump_until("đồng bộ xong", |a| a.last_sync.is_some() && !a.sync_busy);
    }

    /// Cho các luồng nền thời gian chạy rồi kiểm tra "không có request nào thêm".
    fn settle(&mut self, ms: u64) {
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end {
            self.frame().drop_without_applying_deltas();
            thread::sleep(Duration::from_millis(5));
        }
    }

    /// Vẽ `frames` khung hình và trả chữ của khung cuối (khung đầu của Area/Modal chỉ đo kích thước).
    fn render(&mut self, frames: usize) -> String {
        let mut text = String::new();
        for _ in 0..frames {
            let out = self.frame();
            text = painted_text(&out);
            out.drop_without_applying_deltas();
        }
        text
    }

    /// Bấm chuột trái vào dòng chữ `label` đang hiện trên màn hình (nút, ô chọn...): vẽ một khung để biết chữ nằm đâu,
    /// rồi gửi một khung có di chuột, nhấn và nhả ngay giữa dòng chữ đó, như người dùng bấm thật.
    fn click_label(&mut self, label: &str) {
        let out = self.frame();
        let at = painted_text_center(&out, label).unwrap_or_else(|| panic!("không thấy chữ {label:?} để bấm"));
        out.drop_without_applying_deltas();
        let (button, modifiers) = (egui::PointerButton::Primary, egui::Modifiers::NONE);
        let mut input = raw();
        input.events = vec![
            egui::Event::PointerMoved(at),
            egui::Event::PointerButton { pos: at, button, pressed: true, modifiers },
            egui::Event::PointerButton { pos: at, button, pressed: false, modifiers },
        ];
        self.frame_with(input).drop_without_applying_deltas();
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        if let Some(dir) = self.config_path.parent() {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

const SAVED: Option<(&str, &str)> = Some(("me@example.com", "jwt.saved"));

fn saved_setup() -> Setup {
    Setup { saved: SAVED, ..Setup::default() }
}

// ----- Đăng nhập và đồng bộ --------------------------------------------------------------------------------------

#[test]
fn guest_start_fetches_config_only_and_keeps_banner_hidden() {
    let script = Script {
        config: json!({"latest_version": "0.0.1", "notifications": [{"is_active": 1, "text": "Khuyến mãi"}]})
            .to_string(),
        ..Script::default()
    };
    let mut h = Harness::new("guest", Setup::default(), script);
    h.pump_sync_done();

    assert_eq!(paths(&h.server.requests()), ["GET /app_config.json"]);
    assert!(!h.app.session.is_logged_in());
    // Có thông báo, nhưng khách chưa đăng nhập thì banner không hiện (như bản Python).
    assert!(!h.app.banner.is_empty());
    assert!(!h.app.banner_visible());
}

#[test]
fn saved_login_runs_first_then_syncs_with_the_refreshed_token() {
    let mut h = Harness::new("saved", saved_setup(), Script::default());
    h.pump_until("đăng nhập và đồng bộ", |a| {
        a.session.is_logged_in() && a.last_sync.is_some() && !a.sync_busy
    });

    let reqs = h.server.requests();
    assert_eq!(paths(&reqs), ["POST /login.php", "GET /app_config.json", "POST /login.php"]);
    // Tự đăng nhập: email + lang, Bearer là token đã lưu.
    assert_eq!(reqs[0].body, "email=me%40example.com&lang=VI");
    assert_eq!(reqs[0].header("authorization"), Some("Bearer jwt.saved"));
    // Đồng bộ số dư: chỉ gửi lang, Bearer là token MỚI do server cấp.
    assert_eq!(reqs[2].body, "lang=VI");
    assert_eq!(reqs[2].header("authorization"), Some("Bearer jwt.new"));
    assert_eq!(h.app.session.account().gold, 12);
    assert_eq!(h.app.email, "me@example.com");
    assert!(!h.app.login_busy);
    assert!(h.app.login_warn.is_none());
}

#[test]
fn password_login_success_updates_account_and_remembers_credentials() {
    let mut h = Harness::new("pw_ok", Setup::default(), Script::default());
    h.app.email = "me@example.com".into();
    h.app.password = "s3cret pw".into();
    h.app.remember = true;
    h.app.click_login();
    assert!(h.app.login_busy);
    h.pump_until("đăng nhập", |a| !a.login_busy);

    assert!(h.app.session.is_logged_in());
    assert_eq!(h.app.session.logged_in_user(), Some("me@example.com"));
    assert!(h.app.password.is_empty(), "mật khẩu phải bị xoá khỏi bộ nhớ biểu mẫu sau khi đăng nhập");
    assert!(h.app.login_warn.is_none());

    let login = h.server.requests_to("/login.php");
    assert_eq!(login[0].body, "email=me%40example.com&password=s3cret+pw&lang=VI");
    assert_eq!(login[0].header("authorization"), None);

    let saved = LocalConfig::load(&h.config_path);
    assert_eq!(saved.user, "me@example.com");
    assert_eq!(saved.token, "jwt.new");
}

#[test]
fn password_login_without_remember_saves_nothing() {
    let mut h = Harness::new("pw_noremember", Setup::default(), Script::default());
    h.app.email = "me@example.com".into();
    h.app.password = "pw".into();
    h.app.remember = false;
    h.app.click_login();
    h.pump_until("đăng nhập", |a| !a.login_busy);

    assert!(h.app.session.is_logged_in());
    let saved = LocalConfig::load(&h.config_path);
    assert_eq!(saved.user, "");
    assert_eq!(saved.token, "");
}

#[test]
fn rejected_password_shows_the_server_message() {
    let mut h = Harness::new("pw_bad", Setup::default(), Script::default());
    h.set_script(|s| s.password_login = r#"{"status": "error", "message": "Sai mật khẩu"}"#.into());
    h.app.email = "me@example.com".into();
    h.app.password = "wrong".into();
    h.app.click_login();
    h.pump_until("đăng nhập", |a| !a.login_busy);

    assert!(!h.app.session.is_logged_in());
    assert_eq!(h.app.login_warn.as_deref(), Some("Sai mật khẩu"));
    assert!(h.app.password.is_empty());
}

#[test]
fn empty_fields_warn_without_calling_the_server() {
    let mut h = Harness::new("pw_empty", Setup::default(), Script::default());
    h.pump_sync_done();
    let before = h.server.requests().len();

    h.app.email = "me@example.com".into();
    h.app.password = String::new();
    h.app.click_login();
    assert_eq!(h.app.login_warn.as_deref(), Some(tr(Lang::Vi, "msg_login_fail")));
    assert!(!h.app.login_busy);
    h.settle(100);
    assert_eq!(h.server.requests().len(), before);
}

#[test]
fn unreadable_server_reply_reports_connection_failure() {
    let mut h = Harness::new("pw_garbage", Setup::default(), Script::default());
    h.set_script(|s| s.password_login = "<html>oops</html>".into());
    h.app.email = "me@example.com".into();
    h.app.password = "pw".into();
    h.app.click_login();
    h.pump_until("đăng nhập", |a| !a.login_busy);

    assert!(!h.app.session.is_logged_in());
    assert_eq!(h.app.login_warn.as_deref(), Some(tr(Lang::Vi, "msg_server_conn_failed")));
    // Mật khẩu vẫn còn để người dùng bấm thử lại.
    assert_eq!(h.app.password, "pw");
    assert!(!h.app.autologin_failed, "không phải tự đăng nhập nên không hiện nút Thử lại");
}

#[test]
fn saved_login_failure_offers_retry_and_retry_succeeds() {
    let script = Script { token_login: "<html>down</html>".into(), ..Script::default() };
    let mut h = Harness::new("retry", saved_setup(), script);
    h.pump_until("tự đăng nhập thất bại", |a| a.autologin_failed);

    assert!(!h.app.session.is_logged_in());
    assert_eq!(h.app.login_warn.as_deref(), Some(tr(Lang::Vi, "msg_server_conn_failed")));
    // Lỗi mạng không được xoá thông tin đã nhớ: bấm Thử lại là dùng lại được.
    assert!(h.app.session.autologin_request().is_some());

    h.set_script(|s| s.token_login = ok_login(7));
    h.app.retry_saved_login();
    h.pump_until("thử lại thành công", |a| a.session.is_logged_in());
    assert!(!h.app.autologin_failed);
    assert!(h.app.login_warn.is_none());
    assert_eq!(h.app.session.account().gold, 7);
}

#[test]
fn rejected_saved_login_forgets_the_saved_credentials() {
    let script =
        Script { token_login: r#"{"status": "error", "message": "Phiên hết hạn"}"#.into(), ..Script::default() };
    let mut h = Harness::new("autologin_rejected", saved_setup(), script);
    h.pump_until("bị từ chối", |a| a.login_warn.is_some() && !a.login_busy);

    assert_eq!(h.app.login_warn.as_deref(), Some("Phiên hết hạn"));
    assert!(!h.app.session.is_logged_in());
    assert!(h.app.session.autologin_request().is_none());
    assert!(!h.app.autologin_failed);
}

#[test]
fn invalid_token_on_sync_forces_logout_with_a_notice() {
    let script = Script { balance: r#"{"status": "error", "message": "Invalid token"}"#.into(), ..Script::default() };
    let mut h = Harness::new("invalid_token", saved_setup(), script);
    h.pump_until("bị đăng xuất", |a| a.dialog.is_some());

    assert!(!h.app.session.is_logged_in());
    assert!(matches!(h.app.dialog, Some(Dialog::Info { title_key: "dlg_info", .. })));
}

#[test]
fn logout_does_not_call_the_server() {
    let mut h = Harness::new("logout", saved_setup(), Script::default());
    h.pump_until("đăng nhập và đồng bộ", |a| {
        a.session.is_logged_in() && a.last_sync.is_some() && !a.sync_busy
    });
    let before = h.server.requests().len();

    h.app.click_logout();
    assert!(!h.app.session.is_logged_in());
    assert_eq!(h.app.toast.as_ref().map(|t| t.text.as_str()), Some(tr(Lang::Vi, "msg_logout_suc")));
    h.settle(100);
    assert_eq!(h.server.requests().len(), before);
}

// ----- Khoá cập nhật ---------------------------------------------------------------------------------------------

#[test]
fn update_lock_is_announced_once_and_stops_the_balance_sync() {
    let script = Script {
        config: json!({"latest_version": "9.9", "update_url": "https://example.com/dl", "notifications": []})
            .to_string(),
        ..Script::default()
    };
    let mut h = Harness::new("lock", saved_setup(), script);
    h.pump_until("khoá cập nhật", |a| a.session.must_update() && !a.sync_busy);

    assert_eq!(h.app.dialog, Some(Dialog::UpdateAvailable));
    // Banner "có bản mới" hiện và trỏ tới đúng liên kết.
    assert!(h.app.banner_visible());
    let now = h.app.clock();
    let link = h.app.banner.tick(now).map(|c| c.notification.link.clone());
    assert_eq!(link.as_deref(), Some("https://example.com/dl"));
    // Khoá thì dừng luôn: chỉ có lần tự đăng nhập, không gọi lấy số dư.
    assert_eq!(h.server.requests_to("/login.php").len(), 1);

    // Người dùng đóng hộp thoại; các vòng đồng bộ sau không hỏi lại (bản Python hỏi lại sau mỗi 60 giây).
    h.app.dialog = None;
    h.app.next_sync = Instant::now();
    h.pump_until("vòng đồng bộ thứ hai", |a| !a.sync_busy && a.next_sync > Instant::now());
    assert_eq!(h.server.requests_to("/app_config.json").len(), 2);
    assert_eq!(h.app.dialog, None);
    assert_eq!(h.server.requests_to("/login.php").len(), 1);

    // Chạy công cụ khi đang bị khoá: chặn và mở lại hộp thoại; nút tải mở đúng liên kết.
    assert!(!h.app.guard_tool_run());
    assert_eq!(h.app.dialog, Some(Dialog::UpdateAvailable));
    h.app.open_update_page();
    assert_eq!(*h.opened.borrow(), ["https://example.com/dl"]);
}

#[test]
fn guest_is_locked_too_and_unsafe_update_links_are_not_opened() {
    let script = Script {
        config: json!({"latest_version": "9.9", "update_url": "file:///C:/Windows/System32/calc.exe"}).to_string(),
        ..Script::default()
    };
    let mut h = Harness::new("lock_guest", Setup::default(), script);
    h.pump_until("khoá cập nhật", |a| a.session.must_update());

    assert!(h.app.banner_visible(), "bị khoá thì banner hiện kể cả khi chưa đăng nhập");
    h.app.open_update_page();
    assert!(h.opened.borrow().is_empty());
    // Chặn theo thứ tự của Python: khoá cập nhật được báo trước yêu cầu đăng nhập.
    assert!(!h.app.guard_tool_run());
    assert_eq!(h.app.dialog, Some(Dialog::UpdateAvailable));
}

#[test]
fn tools_require_login_when_not_locked() {
    let mut h = Harness::new("guard_login", Setup::default(), Script::default());
    h.pump_sync_done();
    assert!(!h.app.guard_tool_run());
    assert_eq!(h.app.toast.as_ref().map(|t| t.text.as_str()), Some(tr(Lang::Vi, "msg_login_req")));
    assert_eq!(h.app.dialog, None);

    h.app.email = "me@example.com".into();
    h.app.password = "pw".into();
    h.app.click_login();
    h.pump_until("đăng nhập", |a| !a.login_busy);
    assert!(h.app.guard_tool_run());
}

// ----- Ngôn ngữ, giao diện, cài đặt -------------------------------------------------------------------------------

#[test]
fn language_change_is_saved_and_reported_only_when_logged_in() {
    // Khách: chỉ lưu config.
    let mut h = Harness::new("lang_guest", Setup::default(), Script::default());
    h.pump_sync_done();
    h.app.set_language(Lang::En);
    assert_eq!(h.app.lang(), Lang::En);
    assert_eq!(LocalConfig::load(&h.config_path).lang, Lang::En);
    h.settle(150);
    assert!(h.server.requests_to("/login.php").is_empty());

    // Đã đăng nhập: báo server bằng token hiện tại.
    let mut h = Harness::new("lang_user", saved_setup(), Script::default());
    h.pump_until("đăng nhập và đồng bộ", |a| {
        a.session.is_logged_in() && a.last_sync.is_some() && !a.sync_busy
    });
    h.app.set_language(Lang::Cn);
    h.pump_until_requests("báo ngôn ngữ", |reqs| {
        reqs.iter().any(|r| r.path == "/login.php" && r.body == "lang=CN")
    });
    let report = h.server.requests_to("/login.php").into_iter().find(|r| r.body == "lang=CN").unwrap();
    assert_eq!(report.header("authorization"), Some("Bearer jwt.new"));

    // Chọn lại đúng ngôn ngữ đang dùng thì không làm gì.
    let before = h.server.requests().len();
    h.app.set_language(Lang::Cn);
    h.settle(100);
    assert_eq!(h.server.requests().len(), before);
}

#[test]
fn theme_toggle_persists_and_switches_egui_theme() {
    let mut h = Harness::new("theme", Setup::default(), Script::default());
    assert_eq!(h.ctx.theme(), egui::Theme::Dark);
    assert!(h.app.pal.dark);

    h.app.toggle_theme();
    assert_eq!(h.app.session.theme(), Theme::Light);
    assert!(!h.app.pal.dark);
    h.frame().drop_without_applying_deltas();
    assert_eq!(h.ctx.theme(), egui::Theme::Light);
    assert_eq!(LocalConfig::load(&h.config_path).theme, Theme::Light);

    h.app.set_theme(Theme::Light); // đang sáng rồi: không đổi
    assert_eq!(h.app.session.theme(), Theme::Light);
    h.app.set_theme(Theme::Dark);
    assert_eq!(h.app.session.theme(), Theme::Dark);
}

#[test]
fn min_to_tray_setting_persists() {
    let mut h = Harness::new("min_to_tray", Setup::default(), Script::default());
    assert!(h.app.session.min_to_tray());
    h.app.set_min_to_tray(false);
    assert!(!LocalConfig::load(&h.config_path).min_to_tray);
}

// ----- Cửa sổ và khay hệ thống -----------------------------------------------------------------------------------

#[cfg(not(windows))]
#[test]
fn close_goes_to_tray_and_tray_actions_restore_or_quit() {
    let mut h = Harness::new("tray", Setup::default(), Script::default());
    h.frame().drop_without_applying_deltas();

    // Bấm nút đóng khi bật "thu nhỏ xuống khay": huỷ đóng, ẩn cửa sổ, hiện biểu tượng khay.
    let out = h.frame_with(raw_with_close_request());
    let cmds = commands_of(&out);
    out.drop_without_applying_deltas();
    assert!(h.app.hidden);
    assert_eq!(h.tray_shown.get(), 1);
    assert!(cmds.iter().any(|c| matches!(c, ViewportCommand::CancelClose)));
    assert!(cmds.iter().any(|c| matches!(c, ViewportCommand::Visible(false))));

    // Cửa sổ ẩn: không có khung hình, chỉ `logic` chạy; "Mở PeaTools" từ khay đưa cửa sổ về.
    h.tray_queue.borrow_mut().push_back(TrayAction::Open);
    let cmds = h.logic_only();
    assert!(!h.app.hidden);
    assert!(cmds.iter().any(|c| matches!(c, ViewportCommand::Visible(true))));
    assert!(cmds.iter().any(|c| matches!(c, ViewportCommand::Focus)));

    // "Thoát" từ khay.
    h.app.hidden = true;
    h.tray_queue.borrow_mut().push_back(TrayAction::Quit);
    h.logic_only();
    assert_eq!(h.quits.get(), 1);
}

#[cfg(not(windows))]
#[test]
fn background_sync_keeps_running_while_hidden() {
    let mut h = Harness::new("hidden_sync", saved_setup(), Script::default());
    h.pump_until("đồng bộ lần đầu", |a| a.session.is_logged_in() && a.last_sync.is_some() && !a.sync_busy);
    let out = h.frame_with(raw_with_close_request());
    out.drop_without_applying_deltas();
    assert!(h.app.hidden);

    // Tới hạn đồng bộ lúc đang ẩn: vẫn chạy (bản Python chạy ngầm trong khay).
    let before = h.server.requests_to("/app_config.json").len();
    h.app.next_sync = Instant::now();
    h.pump_until("đồng bộ khi ẩn", |a| !a.sync_busy && a.next_sync > Instant::now());
    assert!(h.app.hidden);
    assert_eq!(h.server.requests_to("/app_config.json").len(), before + 1);
}

#[test]
fn close_exits_normally_when_tray_is_off() {
    let mut h = Harness::new("close_plain", Setup { min_to_tray: false, ..Setup::default() }, Script::default());
    h.frame().drop_without_applying_deltas();
    let out = h.frame_with(raw_with_close_request());
    let cmds = commands_of(&out);
    out.drop_without_applying_deltas();

    assert!(!h.app.hidden);
    assert_eq!(h.tray_shown.get(), 0);
    assert!(!cmds.iter().any(|c| matches!(c, ViewportCommand::CancelClose)));
}

#[test]
fn missing_tray_falls_back_to_minimizing() {
    let mut h = Harness::new("tray_fail", Setup::default(), Script::default());
    h.tray_fails.set(true);
    h.frame().drop_without_applying_deltas();
    let out = h.frame_with(raw_with_close_request());
    let cmds = commands_of(&out);
    out.drop_without_applying_deltas();

    // Không tạo được biểu tượng khay thì không ẩn cửa sổ (nếu ẩn sẽ không còn cách mở lại).
    assert!(!h.app.hidden);
    assert!(cmds.iter().any(|c| matches!(c, ViewportCommand::CancelClose)));
    assert!(cmds.iter().any(|c| matches!(c, ViewportCommand::Minimized(true))));
    assert!(!cmds.iter().any(|c| matches!(c, ViewportCommand::Visible(false))));
}

// ----- Banner ----------------------------------------------------------------------------------------------------

fn banner_config() -> String {
    json!({
        "latest_version": "0.0.1",
        "notifications": [{
            "is_active": true, "text": "Khuyến mãi", "style": "static", "link": "https://example.com/promo",
            "bg_image": "__BASE__/banner.png", "duration": 30, "delay": 0
        }]
    })
    .to_string()
}

#[test]
fn banner_image_is_downloaded_once_and_cached() {
    let script = Script { config: banner_config(), ..Script::default() };
    let mut h = Harness::new("banner_ok", saved_setup(), script);
    let url = format!("{}/banner.png", h.server.base);
    h.pump_until("ảnh banner", |a| a.banner_textures.contains_key(&url));

    assert!(h.app.banner_visible());
    h.settle(300);
    assert_eq!(h.server.requests_to("/banner.png").len(), 1, "ảnh đã có trong bộ nhớ thì không tải lại");
}

#[test]
fn broken_banner_image_is_not_retried_in_a_loop() {
    let script = Script { config: banner_config(), image: b"day khong phai anh".to_vec(), ..Script::default() };
    let mut h = Harness::new("banner_bad", saved_setup(), script);
    let url = format!("{}/banner.png", h.server.base);
    h.pump_until("ảnh lỗi", |a| a.banner_failed.contains_key(&url));

    h.settle(300);
    assert_eq!(h.server.requests_to("/banner.png").len(), 1);
    assert!(h.app.banner_textures.is_empty());
    // Ảnh lỗi không làm mất thông báo: banner vẫn hiện bằng màu nền.
    assert!(h.app.banner_visible());
}

// ----- Vẽ giao diện ----------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
enum Scenario {
    Guest,
    LoggedIn,
    Locked,
}

impl Harness {
    fn enter(&mut self, scenario: Scenario) {
        match scenario {
            Scenario::Guest => {}
            Scenario::LoggedIn => {
                let req = self.app.session.password_login_request("me@example.com", "pw").unwrap();
                let res: Value = serde_json::from_str(&ok_login(12)).unwrap();
                self.app.session.finish_login(&req, false, &res);
            }
            Scenario::Locked => self.app.on_config(json!({"latest_version": "9.9"})),
        }
    }
}

fn assert_has(text: &str, wanted: &str, what: &str) {
    assert!(text.contains(wanted), "thiếu {what}: không thấy {wanted:?} trong:\n{text}");
}

fn assert_lacks(text: &str, unwanted: &str, what: &str) {
    assert!(!text.contains(unwanted), "không được có {what}: thấy {unwanted:?} trong:\n{text}");
}

/// Các ký tự đã vẽ mà font đã cài không có glyph (người dùng sẽ thấy ô trống hoặc ◻).
/// Chữ Hán, kana, hangul bỏ qua: chúng đến từ font hệ thống nạp theo yêu cầu, chỉ có trên máy thật.
fn missing_glyphs(ctx: &egui::Context, text: &str) -> std::collections::BTreeSet<char> {
    let is_cjk = |c: char| matches!(c as u32, 0x2E80..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFFEF);
    let mut missing = std::collections::BTreeSet::new();
    for c in text.chars().filter(|c| !c.is_whitespace() && !c.is_control() && !is_cjk(*c)) {
        for family in [theme::bold_family(), egui::FontFamily::Proportional] {
            let id = egui::FontId::new(14.0, family);
            if !ctx.fonts_mut(|f| f.has_glyph(&id, c)) {
                missing.insert(c);
            }
        }
    }
    missing
}

#[test]
fn every_page_renders_in_every_state_theme_and_language() {
    let mut count = 0;
    let mut missing = std::collections::BTreeSet::new();
    for theme in [Theme::Dark, Theme::Light] {
        for lang in Lang::ALL {
            for scenario in [Scenario::Guest, Scenario::LoggedIn, Scenario::Locked] {
                let name = format!("render-{theme:?}-{}-{scenario:?}", lang.code());
                let mut h = Harness::new(&name, Setup { lang, theme, ..Setup::default() }, Script::default());
                h.enter(scenario);
                for page in Page::TOOLS.into_iter().chain([Page::Settings]) {
                    h.app.page = page;
                    let text = h.render(3);
                    let what = format!("{theme:?}/{}/{scenario:?}/{page:?}", lang.code());
                    // egui báo trùng Id bằng chữ "🔥 Double use of ... ID" / "🔥 First use of ... ID".
                    assert_lacks(&text, "Double use of", &format!("cảnh báo trùng Id ({what})"));
                    assert_lacks(&text, "First use of", &format!("cảnh báo trùng Id ({what})"));
                    assert_has(&text, tr(lang, page.title_key()), &format!("tiêu đề ({what})"));
                    check_page(&text, lang, scenario, page, &what);
                    missing.extend(missing_glyphs(&h.ctx, &text));
                    count += 1;
                }
            }
        }
    }
    // 2 giao diện × 3 ngôn ngữ × 3 tình huống × 8 trang (bảy tab công cụ và Cài đặt).
    assert_eq!(count, 2 * 3 * 3 * 8);
    assert!(missing.is_empty(), "các ký tự không có glyph trong font đã cài: {missing:?}");
}

// ----- Thanh bên không được tràn ---------------------------------------------------------------------------------

/// Hình chữ nhật bao ngoài của mọi chữ, khối màu và hình tròn đã vẽ trong một khung hình, kèm mô tả để báo lỗi.
fn painted_extents(out: &egui::FullOutput) -> Vec<(String, Rect)> {
    use egui::epaint::Shape;
    fn walk(shape: &Shape, acc: &mut Vec<(String, Rect)>) {
        match shape {
            Shape::Vec(list) => list.iter().for_each(|s| walk(s, acc)),
            Shape::Text(t) => acc.push((format!("chữ {:?}", t.galley.text()), shape.visual_bounding_rect())),
            Shape::Rect(_) => acc.push(("khối màu".to_string(), shape.visual_bounding_rect())),
            Shape::Circle(_) => acc.push(("hình tròn".to_string(), shape.visual_bounding_rect())),
            _ => {}
        }
    }
    let mut acc = Vec::new();
    for clipped in &out.shapes {
        walk(&clipped.shape, &mut acc);
    }
    acc
}

/// Đăng nhập bằng email và số dư tuỳ ý. Lần đồng bộ nền sau đó (mỗi 60 giây) cũng nhận đúng số dư này.
fn logged_in_with(name: &str, setup: Setup, email: &str, gold: i64, coin: i64) -> Harness {
    let reply = json!({"status": "success", "gold": gold, "coin": coin, "coin_expiry": "2099-12-01 00:00:00", "auth_token": "jwt.new"});
    let text = reply.to_string();
    let script = Script { password_login: text.clone(), token_login: text.clone(), balance: text, ..Script::default() };
    let mut h = Harness::new(name, setup, script);
    let req = h.app.session.password_login_request(email, "pw").unwrap();
    h.app.session.finish_login(&req, false, &reply);
    h
}

/// Vẽ vài khung hình ở cửa sổ rộng 1120, cao `height`, trả về khung cuối.
fn render_at_height(h: &mut Harness, height: f32) -> egui::FullOutput {
    let mut last = None;
    for _ in 0..3 {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1120.0, height))),
            ..Default::default()
        };
        if let Some(previous) = last.replace(h.frame_with(input)) {
            previous.drop_without_applying_deltas();
        }
    }
    last.unwrap()
}

/// Mọi hình vẽ trong thanh bên phải nằm gọn giữa hai lề, dù email dài đến đâu hay ngôn ngữ nào. Email dài từng làm dòng
/// tên rộng hơn thẻ tài khoản; `egui` nới luôn bề rộng còn lại của vùng chứa, nên nút Đăng xuất và hàng chọn ngôn ngữ
/// (tính bề rộng sau đó) cũng bị đẩy ra ngoài mép phải và bị cắt.
#[test]
fn sidebar_content_stays_inside_the_panel() {
    let (left, right) = (f32::from(SIDEBAR_PAD_X), SIDEBAR_WIDTH - f32::from(SIDEBAR_PAD_X));
    // Hình nào bắt đầu trong vùng nội dung của thanh bên mà kết thúc quá lề phải là bị tràn. Nền của chính thanh bắt đầu
    // ở x = 0 và vùng giữa bắt đầu từ mép phải thanh bên nên không bị tính nhầm.
    let overflowing = |out: &egui::FullOutput| -> Vec<String> {
        painted_extents(out)
            .into_iter()
            .filter(|(_, r)| r.min.x >= left - 1.0 && r.min.x < SIDEBAR_WIDTH - 1.0 && r.max.x > right + 1.0)
            .map(|(what, r)| format!("{what}: x từ {:.1} đến {:.1} (lề phải {right})", r.min.x, r.max.x))
            .collect()
    };
    let emails = [
        "me@example.com",
        "LisaProductionHouse@gmail.com",
        "nguyen.van.dat.photography.studio@mail.example.com.vn",
        "Đặng.Thị.Ánh.Nguyệt@gmail.com",
    ];
    let mut checked = 0;
    for lang in Lang::ALL {
        // Số dư lớn nhất có thể (cột `INT UNSIGNED`) làm các dòng Gold/Xu dài nhất.
        for email in emails {
            let mut h = logged_in_with(
                "sidebar-overflow",
                Setup { lang, ..Setup::default() },
                email,
                4_294_967_295,
                123_456_789,
            );
            // Cao bình thường, và cao nhỏ nhất của cửa sổ (thanh bên chuyển sang bố cục gọn).
            for height in [740.0, 620.0] {
                let out = render_at_height(&mut h, height);
                assert_has(&painted_text(&out), tr(lang, "btn_logout"), &format!("nút đăng xuất ({email}, {height})"));
                let bad = overflowing(&out);
                assert!(
                    bad.is_empty(),
                    "{email} / {} / cao {height}: tràn thanh bên:\n{}",
                    lang.code(),
                    bad.join("\n")
                );
                out.drop_without_applying_deltas();
                checked += 1;
            }
        }
        // Khách: thẻ có nút Đăng ký.
        let mut h = Harness::new("sidebar-overflow-guest", Setup { lang, ..Setup::default() }, Script::default());
        let out = render_at_height(&mut h, 740.0);
        assert_has(&painted_text(&out), tr(lang, "btn_register"), "nút đăng ký");
        let bad = overflowing(&out);
        assert!(bad.is_empty(), "khách / {}: tràn thanh bên:\n{}", lang.code(), bad.join("\n"));
        out.drop_without_applying_deltas();
    }
    assert_eq!(checked, 3 * emails.len() * 2);
}

fn check_page(text: &str, lang: Lang, scenario: Scenario, page: Page, what: &str) {
    // Thanh bên luôn có đủ tám mục (bảy tab công cụ và Cài đặt).
    for p in Page::TOOLS.into_iter().chain([Page::Settings]) {
        assert_has(text, tr(lang, p.title_key()), &format!("mục thanh bên ({what})"));
    }
    match scenario {
        Scenario::Guest => {
            assert_has(text, tr(lang, "lbl_guest"), what);
            assert_has(text, tr(lang, "btn_register"), what);
            assert_lacks(text, tr(lang, "btn_logout"), what);
            if page != Page::Settings {
                assert_has(text, tr(lang, "lbl_login_hint"), what);
                assert_has(text, tr(lang, "btn_login"), what);
            }
        }
        Scenario::LoggedIn => {
            assert_has(text, "me@example.com", what);
            assert_has(text, "12 Gold", what);
            assert_has(text, tr(lang, "btn_logout"), what);
            assert_lacks(text, tr(lang, "lbl_login_hint"), what);
            match page.cost_key() {
                Some("opt" | "clean" | "tools") => assert_has(text, tr(lang, "lbl_free"), what),
                Some("lr_c1" | "c1_xmp") => assert_has(text, &format!("⚡ {}", cost_label(lang, 1.0, "mixed")), what),
                Some("nle") => assert_has(text, &format!("⚡ {}", cost_label(lang, 5.0, "mixed")), what),
                // Tab Lọc file không có khoá giá (ba nút lọc RAW miễn phí) nhưng vẫn hiện nhãn "MIỄN PHÍ".
                None if page == Page::Filter => assert_has(text, tr(lang, "lbl_free"), what),
                _ => {}
            }
            if page != Page::Settings {
                // Dòng mô tả của tab nằm dưới tiêu đề trang.
                assert_has(text, tooltip(lang, page.tooltip_key()), &format!("mô tả của trang ({what})"));
            }
            if page == Page::Settings {
                assert_has(text, tr(lang, "chk_autostart"), what);
                assert_has(text, tr(lang, "chk_tray"), what);
                assert_has(text, tr(lang, "lbl_language"), what);
                assert_has(text, &format!("{} {}", tr(lang, "lbl_version"), peamark_core::consts::APP_VERSION), what);
            } else {
                check_tool_controls(text, lang, page, what);
            }
        }
        Scenario::Locked => {
            if page != Page::Settings {
                assert_has(text, tr(lang, "title_update_required"), what);
                assert_has(text, tr(lang, "msg_update_required"), what);
                assert_has(text, tr(lang, "btn_update_now"), what);
            }
        }
    }
}

/// Điều khiển của từng trang công cụ khi đã đăng nhập.
fn check_tool_controls(text: &str, lang: Lang, page: Page, what: &str) {
    // Hai trang của nhóm file cùng có thư mục dự án và ô đuôi file; phần còn lại chỉ ở đúng một trang: kiểu ngăn cách
    // và hai nút XUẤT .TXT / SAO CHÉP ở trang Tạo list, ba nút lọc RAW ở trang Lọc file.
    // Không dùng `btn_copy_list`: bản Trung của nó ("复制") nằm sẵn trong nhãn "过滤并复制" và "复制 (Copy)" của chế độ Lọc &
    // Sao chép.
    const LIST_ONLY: [&str; 7] = [
        "f1_title",
        "lbl_list_format",
        "opt_list_lines",
        "opt_list_comma",
        "opt_list_semicolon",
        "opt_list_space",
        "btn_list",
    ];
    const FILTER_ONLY: [&str; 3] = ["f2_title", "lbl_filter_exts", "btn_sync_folder"];
    // Phần của chế độ Lọc RAW → Selects (không có ở chế độ Lọc & Sao chép của cùng trang). Không dùng `f2_title`: chữ "Lọc
    // RAW" của nó nằm sẵn trong nhãn chế độ "Lọc RAW → Selects" của thanh chế độ.
    const SELECTS_ONLY: [&str; 6] =
        ["lbl_project_dir", "lbl_custom", "lbl_filter_exts", "btn_sync_folder", "btn_sync_txt", "btn_sync_img"];
    let (labels, tips): (&[&str], &[&str]) = match page {
        Page::BuildList => (
            &[
                "lbl_project_dir",
                "lbl_custom",
                "lbl_list_format",
                "opt_list_lines",
                "opt_list_comma",
                "opt_list_semicolon",
                "opt_list_space",
                "f1_title",
                "btn_list",
                "btn_copy_list",
            ],
            &[],
        ),
        // Mặc định là Lọc & Sao chép: thanh chế độ, nguồn, danh sách lọc, kiểu khớp, đuôi file, hành động, trùng tên, nút
        // BẮT ĐẦU. Chế độ Lọc RAW → Selects (ba nút cũ) có phần kiểm tra riêng ở `check_filter_selects_controls`.
        Page::Filter => (
            &[
                "lbl_filter_mode",
                "mode_filter_transfer",
                "mode_filter_selects",
                "lbl_tr_source",
                "lbl_tr_list",
                "lbl_tr_match",
                "opt_tr_match_exact",
                "opt_tr_match_name",
                "lbl_tr_exts",
                "lbl_tr_custom_exts",
                "chk_tr_recursive",
                "lbl_tr_action",
                "opt_tr_copy",
                "opt_tr_move",
                "lbl_tr_conflict",
                "opt_tr_overwrite",
                "opt_tr_skip",
                "opt_tr_keep_both",
                "btn_tr_start",
                "lbl_tr_dest_note",
            ],
            &[],
        ),
        Page::Clean => (
            &["lbl_project_dir", "rad_sidecar", "rad_nonraw", "rad_dup", "btn_scan_clean", "btn_predel", "btn_delete"],
            &["tt_rad_sidecar"],
        ),
        Page::Space => (
            &[
                "lbl_source_dirs",
                "lbl_scan_options",
                "chk_dir",
                "chk_vid",
                "chk_raw",
                "chk_img",
                "btn_toggle_knap",
                "btn_toggle_seq",
                "lbl_minus",
                "lbl_limit",
                "btn_scan_opt",
                "btn_open_exp",
            ],
            &["tt_btn_toggle"],
        ),
        // Mặc định là LR → C1: thanh chọn chế độ, mô tả của chế độ, ô thư mục nguồn và nút chuyển đổi (chưa có thông số).
        Page::Preset => (
            &[
                "lbl_c1x_mode",
                "mode_preset_lrc1",
                "mode_preset_c1c1",
                "mode_preset_lrlr",
                "lbl_preset_lrc1",
                "lbl_preset_folder",
                "btn_convert_lr",
            ],
            &[],
        ),
        // Một luồng duy nhất (không có thanh chọn chế độ): thư mục `.cos`, file XMP mẫu, thông số và Rotation.
        Page::C1Xmp => (
            &[
                "lbl_c1x_flow",
                "lbl_c1x_folder",
                "lbl_c1x_template",
                "lbl_c1x_params",
                "chk_c1x_exposure",
                "chk_c1x_brightness",
                "chk_c1x_wb",
                "lbl_c1x_tint",
                "chk_c1x_shadows",
                "chk_c1x_saturation",
                "chk_c1x_rotation",
                "btn_c1x_convert",
            ],
            &[],
        ),
        // Mặc định là CapCut → FCP7: dòng giải thích của chiều này, FPS, DF/NDF, relink và nút chạy.
        Page::Nle => (&["lbl_nle_hint_capcut", "lbl_nle_fps", "lbl_nle_tc", "chk_nle_relink", "btn_nle_run"], &[]),
        Page::Settings => unreachable!("trang Cài đặt có phần kiểm tra riêng"),
    };
    for key in labels {
        assert_has(text, tr(lang, key), &format!("{key} ({what})"));
    }
    for key in tips {
        assert_has(text, tooltip(lang, key), &format!("{key} ({what})"));
    }
    // Tách tab là tách thật: phần của trang kia không được lọt sang đây (kể cả kiểu ngăn cách và hai nút xuất danh sách,
    // không có trên trang Lọc file).
    // Tab Preset (mặc định LR → C1) không có file XMP mẫu, thông số hay Rotation; tab C1 → XMP Mix không có thanh chọn chế độ,
    // ô thư mục nguồn của Preset hay nút CHUYỂN ĐỔI của LR → C1.
    const PRESET_FOREIGN: [&str; 5] =
        ["lbl_c1x_template", "lbl_c1x_params", "chk_c1x_exposure", "chk_c1x_rotation", "btn_c1x_convert"];
    const MIX_FOREIGN: [&str; 3] = ["lbl_c1x_mode", "lbl_preset_folder", "btn_convert_lr"];
    let foreign: Vec<&str> = match page {
        Page::BuildList => FILTER_ONLY.to_vec(),
        // Lọc file (chế độ mặc định) không có phần của trang Tạo list lẫn phần của chế độ Lọc RAW → Selects.
        Page::Filter => LIST_ONLY.into_iter().chain(SELECTS_ONLY).collect(),
        Page::Preset => PRESET_FOREIGN.to_vec(),
        Page::C1Xmp => MIX_FOREIGN.to_vec(),
        _ => Vec::new(),
    };
    for key in foreign {
        assert_lacks(text, tr(lang, key), &format!("{key} (phần của trang kia, {what})"));
    }
    // Hai hộp chọn phần mềm của chiều mặc định.
    if page == Page::Nle {
        assert_has(text, "CapCut", what);
        assert_has(text, "FCP7/Premiere (XML)", what);
    }
}

/// Chế độ Lọc RAW → Selects của trang Lọc file: thư mục dự án, bộ đuôi file và ba nút lọc; không có phần của chế độ Lọc &
/// Sao chép.
fn check_filter_selects_controls(text: &str, lang: Lang, what: &str) {
    for key in [
        "lbl_filter_mode",
        "mode_filter_transfer",
        "mode_filter_selects",
        "lbl_project_dir",
        "lbl_custom",
        "f2_title",
        "lbl_filter_exts",
        "btn_sync_folder",
        "btn_sync_txt",
        "btn_sync_img",
    ] {
        assert_has(text, tr(lang, key), &format!("{key} ({what})"));
    }
    for key in [
        "lbl_tr_source",
        "lbl_tr_list",
        "lbl_tr_match",
        "lbl_tr_exts",
        "lbl_tr_action",
        "lbl_tr_conflict",
        "btn_tr_start",
    ] {
        assert_lacks(text, tr(lang, key), &format!("{key} (phần của chế độ kia, {what})"));
    }
}

/// Chế độ thứ hai của trang Lọc file (Lọc RAW → Selects) vẽ đủ ở mọi giao diện và ngôn ngữ, và nhãn "MIỄN PHÍ" vẫn hiện.
#[test]
fn filter_selects_mode_renders_in_every_theme_and_language() {
    let mut count = 0;
    let mut missing = std::collections::BTreeSet::new();
    for theme in [Theme::Dark, Theme::Light] {
        for lang in Lang::ALL {
            let name = format!("render-selects-{theme:?}-{}", lang.code());
            let mut h = Harness::new(&name, Setup { lang, theme, ..Setup::default() }, Script::default());
            h.enter(Scenario::LoggedIn);
            h.app.page = Page::Filter;
            h.app.tools.filter.mode = FilterMode::Selects;
            let text = h.render(3);
            let what = format!("{theme:?}/{}/Filter/Selects", lang.code());
            assert_lacks(&text, "Double use of", &format!("cảnh báo trùng Id ({what})"));
            assert_lacks(&text, "First use of", &format!("cảnh báo trùng Id ({what})"));
            assert_has(&text, tr(lang, Page::Filter.title_key()), &format!("tiêu đề ({what})"));
            assert_has(&text, tr(lang, "lbl_free"), &format!("nhãn miễn phí ({what})"));
            check_filter_selects_controls(&text, lang, &what);
            missing.extend(missing_glyphs(&h.ctx, &text));
            count += 1;
        }
    }
    assert_eq!(count, 2 * 3);
    assert!(missing.is_empty(), "các ký tự không có glyph trong font đã cài: {missing:?}");
}

#[test]
fn login_form_shows_all_its_controls_for_guests() {
    let mut h = Harness::new("login_form", Setup::default(), Script::default());
    h.app.page = Page::Settings;
    let text = h.render(3);
    for key in ["lbl_user", "lbl_pass", "chk_rem", "btn_login", "btn_register"] {
        assert_has(&text, tr(Lang::Vi, key), key);
    }

    // Có cảnh báo và nút Thử lại sau khi tự đăng nhập thất bại.
    h.app.login_warn = Some("Lỗi thử".into());
    h.app.autologin_failed = true;
    let text = h.render(2);
    assert_has(&text, "Lỗi thử", "cảnh báo");
    assert_has(&text, tr(Lang::Vi, "btn_retry"), "nút Thử lại");
}

#[test]
fn dialogs_and_toast_are_drawn() {
    let mut h = Harness::new("dialogs", Setup::default(), Script::default());
    h.app.dialog = Some(Dialog::UpdateAvailable);
    let text = h.render(3);
    assert_has(&text, tr(Lang::Vi, "title_update_software"), "tiêu đề hộp thoại");
    assert_has(&text, tr(Lang::Vi, "msg_update_available"), "nội dung hộp thoại");
    assert_has(&text, tr(Lang::Vi, "btn_update_now"), "nút tải");
    assert_has(&text, tr(Lang::Vi, "dlg_cancel"), "nút đóng");

    h.app.dialog = Some(Dialog::Info { title_key: "dlg_info", text: "Nội dung thông báo".into() });
    let text = h.render(3);
    assert_has(&text, tr(Lang::Vi, "dlg_info"), "tiêu đề");
    assert_has(&text, "Nội dung thông báo", "nội dung");
    assert_has(&text, tr(Lang::Vi, "dlg_ok"), "nút OK");

    h.app.dialog = None;
    h.app.toast(ToastKind::Warning, "Xin chào toast");
    let text = h.render(3);
    assert_has(&text, "Xin chào toast", "thông báo nhanh");

    // Hết hạn thì tự tắt.
    h.app.toast =
        Some(Toast { text: "cũ".into(), kind: ToastKind::Info, until: Instant::now() - Duration::from_secs(1) });
    let text = h.render(2);
    assert_lacks(&text, "cũ", "thông báo nhanh đã hết hạn");
    assert!(h.app.toast.is_none());
}

mod tool_flows;
mod transfer_flows;
