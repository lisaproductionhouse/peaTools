//! Trạng thái và vòng lặp của app: nối giao diện với lõi `peamark-core`.
//!
//! Mọi quyết định nghiệp vụ (đăng nhập, đồng bộ, khoá cập nhật, thông báo) nằm ở `peamark_core::session`; file này chỉ
//! điều phối: gọi việc nền, nhận kết quả, đưa kết quả vào `Session`, rồi cập nhật trạng thái giao diện.

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use chrono::{DateTime, Local};
use eframe::egui::{self, ViewportCommand};
use peamark_core::{
    api::ApiError,
    banner::Banner,
    config::Theme,
    consts::{APP_NAME, APP_VERSION, SYNC_INTERVAL_SECS},
    diag,
    i18n::{Lang, tr},
    models::Notification,
    service::{Service, SyncEvent, SyncRequest},
    session::{BalanceSync, ConfigOutcome, LoginOutcome, LoginRequest, RunBlocked, Session},
};
use serde_json::Value;

use crate::{
    platform::{self, FileType, Tray, TrayAction, TrayLabels},
    theme::{self, Palette},
    tools::{self, Tools, space::RevealFn},
    ui::{banner as banner_ui, load_logo},
    worker::{Inbox, Msg, Tasks},
};

mod tool_ctl;

pub use tool_ctl::BrowseTarget;

/// Thông báo nhanh tự tắt sau chừng này giây.
const TOAST_SECS: u64 = 4;
/// Số ảnh nền banner giữ trong bộ nhớ GPU; vượt thì bỏ hết và tải lại khi cần.
const MAX_BANNER_TEXTURES: usize = 8;
/// Tải ảnh banner lỗi thì đợi chừng này giây rồi mới thử lại.
const BANNER_RETRY_SECS: u64 = 120;

/// Các trang của app. Thứ tự các tab công cụ là thứ tự trên thanh bên (xem `Page::TOOLS`).
///
/// Bản Python gộp "Tạo list" và "Lọc file" làm một tab; ở đây chúng là hai trang (`BuildList`, `Filter`), mỗi trang có
/// thư mục dự án, bộ đuôi file và log riêng (`tools::filter::FilterState`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Nle,
    /// Ba chế độ chuyển đổi thuần tuý theo thư mục: LR → C1, C1 → C1, LR → LR.
    Preset,
    /// C1 → XMP Mix: thông số từ `.cos` + bù trừ, ghi vào bản sao của Preset XMP mẫu.
    C1Xmp,
    BuildList,
    Filter,
    Clean,
    Space,
    Settings,
}

impl Page {
    /// Các tab công cụ theo thứ tự trên thanh bên (tab đầu tiên là trang mở sẵn khi khởi động).
    pub const TOOLS: [Page; 7] =
        [Page::Nle, Page::Preset, Page::C1Xmp, Page::BuildList, Page::Filter, Page::Clean, Page::Space];

    pub fn title_key(self) -> &'static str {
        match self {
            Page::Nle => "tab_nle",
            Page::Preset => "tab_preset",
            Page::C1Xmp => "tab_c1_xmp",
            Page::BuildList => "tab_list",
            Page::Filter => "tab_tools",
            Page::Clean => "tab_clean",
            Page::Space => "tab_opt",
            Page::Settings => "tab_about",
        }
    }

    pub fn tooltip_key(self) -> &'static str {
        match self {
            Page::Nle => "tt_tab_nle",
            Page::Preset => "tt_tab_preset",
            Page::C1Xmp => "tt_tab_c1_xmp",
            Page::BuildList => "tt_tab_list",
            Page::Filter => "tt_tab_tools",
            Page::Clean => "tt_tab_clean",
            Page::Space => "tt_tab_opt",
            Page::Settings => "tt_tab_about",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Page::Nle => "🎬",
            Page::Preset => "🔄",
            Page::C1Xmp => "🔁",
            // Không dùng 📋: font đi kèm vẽ nó như một cái nhãn (tag), dễ nhầm.
            Page::BuildList => "📝",
            Page::Filter => "🛠",
            Page::Clean => "🗑",
            Page::Space => "📦",
            Page::Settings => "⚙",
        }
    }

    /// Khoá giá trong bảng giá của server (`app_config.json` → `costs`). Trang Cài đặt không có; trang Lọc file cũng
    /// không có vì ba nút lọc RAW miễn phí (chỉ "TẠO LIST" của tab Tạo list tính phí `tools`).
    ///
    /// Trang Preset có giá theo chế độ đang chọn (LR → C1 là `lr_c1`, hai chế độ sửa tại chỗ là `c1_xmp`): khoá ở đây là của
    /// chế độ mặc định, nhãn giá trên đầu trang lấy khoá của chế độ đang chọn (`PresetMode::cost_key`).
    pub fn cost_key(self) -> Option<&'static str> {
        match self {
            Page::Nle => Some("nle"),
            Page::Preset => Some("lr_c1"),
            Page::C1Xmp => Some("c1_xmp"),
            Page::BuildList => Some("tools"),
            Page::Filter => None,
            Page::Clean => Some("clean"),
            Page::Space => Some("opt"),
            Page::Settings => None,
        }
    }

    /// Tiêu đề trang có nhãn giá ("MIỄN PHÍ" hoặc "⚡ n Gold/Xu"): mọi trang công cụ, trừ trang Cài đặt.
    pub fn shows_cost(self) -> bool {
        self != Page::Settings
    }
}

/// Hộp thoại đang mở.
#[derive(Clone, Debug, PartialEq)]
pub enum Dialog {
    /// Lần đầu trong phiên phát hiện bản mới: có nút tải bản cập nhật.
    UpdateAvailable,
    /// Thông báo đơn giản: tiêu đề theo khoá i18n, nội dung đã dịch.
    Info { title_key: &'static str, text: String },
    /// Câu hỏi Có/Không; trả lời xong thì `action` được thực hiện (hoặc bỏ nếu chọn Không).
    Confirm { title_key: &'static str, text: String, action: ConfirmAction },
}

/// Việc đang chờ người dùng xác nhận.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfirmAction {
    /// Dọn dẹp: xoá vĩnh viễn các file đã quét.
    CleanDelete,
    /// Lọc file: di chuyển các file đã chấm điểm vào `Selects`.
    FilterMove,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ToastKind {
    Info,
    Warning,
    Error,
}

/// Thông báo nhanh ở góc dưới bên phải, tự tắt.
#[derive(Clone, Debug)]
pub struct Toast {
    pub text: String,
    pub kind: ToastKind,
    pub until: Instant,
}

type OpenUrlFn = Box<dyn Fn(&str) -> Result<(), String>>;
type TrayShowFn = Box<dyn Fn(&egui::Context, &TrayLabels) -> Result<Tray, String>>;
/// Hộp chọn thư mục: (tiêu đề, thư mục bắt đầu) -> thư mục đã chọn, `None` nếu huỷ.
type PickFolderFn = Box<dyn Fn(&str, &str) -> Option<PathBuf>>;
/// Hộp mở file: (tiêu đề nếu có, tên file điền sẵn nếu có, các loại file) -> file đã chọn, `None` nếu huỷ.
type PickFileFn = Box<dyn Fn(Option<&str>, Option<&str>, &[FileType<'_>]) -> Option<PathBuf>>;
/// Hộp lưu file: (thư mục mở sẵn, tên file gợi ý, các loại file) -> đường dẫn đã chọn, `None` nếu huỷ.
type PickSaveFn = Box<dyn Fn(&str, &str, &[FileType<'_>]) -> Option<PathBuf>>;

/// Các điểm tiếp xúc với hệ điều hành. Tách riêng để test thay bằng bản giả (không mở trình duyệt, không thoát thật).
pub struct Hooks {
    pub open_url: OpenUrlFn,
    pub tray_show: TrayShowFn,
    pub tray_poll: Box<dyn Fn() -> Option<TrayAction>>,
    pub quit: Box<dyn Fn()>,
    pub pick_folder: PickFolderFn,
    pub pick_file: PickFileFn,
    pub pick_save: PickSaveFn,
    pub reveal: RevealFn,
}

impl Hooks {
    pub fn system() -> Hooks {
        Hooks {
            open_url: Box::new(|url| webbrowser::open(url).map_err(|e| e.to_string())),
            tray_show: Box::new(Tray::show),
            tray_poll: Box::new(platform::poll_tray_action),
            // `os._exit(0)` của bản Python: thoát ngay, không chờ luồng nền.
            quit: Box::new(|| std::process::exit(0)),
            pick_folder: Box::new(platform::pick_folder),
            pick_file: Box::new(platform::pick_file),
            pick_save: Box::new(platform::pick_save),
            reveal: Arc::new(platform::reveal),
        }
    }
}

/// Chỉ mở liên kết web: liên kết do server gửi không được kích hoạt `file:`, `ms-msdt:`… trên máy người dùng.
pub fn is_web_url(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

pub struct PeaMarkApp {
    pub(crate) ctx: egui::Context,
    pub(crate) session: Session,
    tasks: Tasks,
    inbox: Inbox,
    pub(crate) hooks: Hooks,
    pub(crate) pal: Palette,
    /// Biểu tượng ứng dụng làm logo ở thanh bên.
    pub(crate) logo: egui::TextureHandle,
    started: Instant,

    pub(crate) page: Page,

    // Các công cụ: Dung lượng, Dọn dẹp, Lọc file, Preset, C1 → XMP Mix, NLE Convert.
    pub(crate) tools: Tools,

    // Form đăng nhập.
    pub(crate) email: String,
    pub(crate) password: String,
    pub(crate) remember: bool,
    pub(crate) login_busy: bool,
    pub(crate) login_warn: Option<String>,
    pub(crate) autologin_pending: bool,
    pub(crate) autologin_failed: bool,

    // Đồng bộ định kỳ.
    sync_busy: bool,
    next_sync: Instant,
    pub(crate) last_sync: Option<DateTime<Local>>,

    // Banner thông báo.
    pub(crate) banner: Banner,
    pub(crate) banner_textures: HashMap<String, egui::TextureHandle>,
    banner_fetching: HashSet<String>,
    banner_failed: HashMap<String, Instant>,

    // Hộp thoại và thông báo nhanh.
    pub(crate) dialog: Option<Dialog>,
    pub(crate) toast: Option<Toast>,

    // Hệ thống.
    pub(crate) autostart: bool,
    tray: Option<Tray>,
    pub(crate) hidden: bool,
}

impl PeaMarkApp {
    /// Tạo app trong `eframe`: cài font/màu rồi khởi động.
    pub fn new(cc: &eframe::CreationContext<'_>, session: Session) -> Self {
        theme::setup(&cc.egui_ctx);
        Self::with_service(cc.egui_ctx.clone(), session, Service::new(), Hooks::system())
    }

    /// Dùng cho test: truyền dịch vụ mạng và các điểm tiếp xúc hệ điều hành.
    pub fn with_service(ctx: egui::Context, session: Session, service: Service, hooks: Hooks) -> Self {
        let (tasks, inbox) = Tasks::new(service, ctx.clone());
        let theme = session.theme();
        let mut app = PeaMarkApp {
            ctx: ctx.clone(),
            session,
            tasks,
            inbox,
            hooks,
            pal: Palette::of(theme),
            logo: load_logo(&ctx),
            started: Instant::now(),
            // Tab đầu tiên của thanh bên (bản Python cũng mở tab đầu tiên).
            page: Page::TOOLS[0],
            tools: Tools::new(&tools::default_dir()),
            email: String::new(),
            password: String::new(),
            remember: false,
            login_busy: false,
            login_warn: None,
            autologin_pending: false,
            autologin_failed: false,
            sync_busy: false,
            next_sync: Instant::now(),
            last_sync: None,
            banner: Banner::new(),
            banner_textures: HashMap::new(),
            banner_fetching: HashSet::new(),
            banner_failed: HashMap::new(),
            dialog: None,
            toast: None,
            autostart: platform::autostart_enabled(),
            tray: None,
            hidden: false,
        };
        theme::activate(&ctx, theme);
        app.start_saved_login();
        app
    }

    // ----- Truy cập nhanh -------------------------------------------------------------------------------------

    pub(crate) fn lang(&self) -> Lang {
        self.session.lang()
    }

    pub(crate) fn t(&self, key: &'static str) -> &'static str {
        tr(self.session.lang(), key)
    }

    /// Đồng hồ đơn điệu (giây) từ lúc mở app, cho chu kỳ banner.
    pub(crate) fn clock(&self) -> f64 {
        self.started.elapsed().as_secs_f64()
    }

    /// Banner chỉ hiện khi đã đăng nhập (như Python) hoặc khi bị khoá cập nhật (để người dùng thấy nút tải).
    pub(crate) fn banner_visible(&self) -> bool {
        (self.session.is_logged_in() || self.session.must_update()) && !self.banner.is_empty() && !self.hidden
    }

    // ----- Đăng nhập ------------------------------------------------------------------------------------------

    /// Lúc mở app: có email và token đã nhớ thì tự đăng nhập (`do_login_inline(is_token=True)`), chạy nền.
    fn start_saved_login(&mut self) {
        if let Some(req) = self.session.autologin_request() {
            self.email = req.email.clone();
            self.remember = true;
            self.login_busy = true;
            self.autologin_pending = true;
            self.autologin_failed = false;
            self.tasks.login(req, true);
        }
    }

    /// Nút "Thử lại" sau khi tự đăng nhập thất bại vì mạng.
    pub(crate) fn retry_saved_login(&mut self) {
        if !self.login_busy {
            self.login_warn = None;
            self.start_saved_login();
        }
    }

    /// Nút ĐĂNG NHẬP: thiếu email hoặc mật khẩu thì báo `msg_login_fail` (như Python), không gọi server.
    pub(crate) fn click_login(&mut self) {
        if self.login_busy {
            return;
        }
        match self.session.password_login_request(&self.email, &self.password) {
            None => self.login_warn = Some(self.t("msg_login_fail").to_string()),
            Some(req) => {
                self.login_busy = true;
                self.tasks.login(req, self.remember);
            }
        }
    }

    /// Nút ĐĂNG XUẤT: không gọi server (như Python).
    pub(crate) fn click_logout(&mut self) {
        self.session.logout();
        self.password.clear();
        self.login_warn = None;
        self.toast(ToastKind::Info, self.t("msg_logout_suc"));
    }

    fn on_login_result(&mut self, req: LoginRequest, remember: bool, result: Result<Value, ApiError>) {
        self.login_busy = false;
        let was_saved_login = req.password.is_none();
        if was_saved_login {
            // Sau lần tự đăng nhập đầu tiên mới đồng bộ (đúng thứ tự của Python: đăng nhập trước, đồng bộ sau).
            self.autologin_pending = false;
            self.next_sync = Instant::now();
        }
        match result {
            Ok(res) => match self.session.finish_login(&req, remember, &res) {
                LoginOutcome::LoggedIn => {
                    self.email = req.email.clone();
                    self.password.clear();
                    self.login_warn = None;
                    self.autologin_failed = false;
                }
                LoginOutcome::Rejected { message } => {
                    self.login_warn = Some(message.unwrap_or_else(|| self.t("msg_login_fail").to_string()));
                    self.password.clear();
                    self.autologin_failed = false;
                }
                LoginOutcome::BadResponse => {
                    self.login_warn = Some(self.t("msg_server_conn_failed").to_string());
                    self.autologin_failed = was_saved_login;
                }
            },
            Err(e) => {
                diag::log(format!("Lỗi đăng nhập: {e}"));
                self.login_warn = Some(self.t("msg_server_conn_failed").to_string());
                self.autologin_failed = was_saved_login;
            }
        }
    }

    // ----- Đồng bộ --------------------------------------------------------------------------------------------

    fn maybe_start_sync(&mut self, now: Instant) {
        if self.sync_busy || self.autologin_pending || now < self.next_sync {
            return;
        }
        self.sync_busy = true;
        self.next_sync = now + Duration::from_secs(SYNC_INTERVAL_SECS);
        self.tasks.sync(SyncRequest {
            token: self.session.token().to_owned(),
            lang: self.session.lang(),
            logged_in: self.session.is_logged_in(),
        });
    }

    fn on_config(&mut self, cfg: Value) {
        self.last_sync = Some(Local::now());
        match self.session.apply_app_config(&cfg) {
            ConfigOutcome::UpdateRequired { first_time, .. } => {
                self.show_update_banner();
                // Chỉ hỏi một lần: bản Python mở hộp thoại và trình duyệt lại sau MỖI vòng đồng bộ 60 giây.
                if first_time {
                    self.dialog = Some(Dialog::UpdateAvailable);
                }
            }
            ConfigOutcome::Notifications(list) => {
                // Đang bị khoá thì giữ thông báo "có bản mới" thay vì thông báo thường.
                if !self.session.must_update() {
                    let now = self.clock();
                    self.banner.set_items(list, now);
                }
            }
            ConfigOutcome::Aborted => {}
        }
    }

    fn on_balance(&mut self, token: String, response: Value) {
        match self.session.apply_balance_sync(&token, &response) {
            BalanceSync::Updated => self.last_sync = Some(Local::now()),
            BalanceSync::LoggedOut => {
                // Token hết hạn hoặc đăng nhập nơi khác: bản Python hiện `msg_logout_suc`.
                self.last_sync = Some(Local::now());
                self.password.clear();
                self.dialog = Some(Dialog::Info { title_key: "dlg_info", text: self.t("msg_logout_suc").to_string() });
            }
            BalanceSync::Ignored => {}
        }
    }

    /// Banner "có bản mới", chữ theo ngôn ngữ hiện tại.
    fn show_update_banner(&mut self) {
        let item =
            Notification::update_prompt(self.t("banner_update").to_string(), self.session.update_url().to_string());
        let now = self.clock();
        self.banner.set_items(vec![item], now);
    }

    // ----- Banner: ảnh nền ------------------------------------------------------------------------------------

    fn maybe_fetch_banner_image(&mut self, now: Instant) {
        if !self.banner_visible() {
            return;
        }
        let at = self.clock();
        let Some(cur) = self.banner.tick(at) else {
            return;
        };
        let url = cur.notification.bg_image.trim().to_string();
        if url.is_empty() || self.banner_textures.contains_key(&url) || self.banner_fetching.contains(&url) {
            return;
        }
        if let Some(failed_at) = self.banner_failed.get(&url)
            && now.duration_since(*failed_at) < Duration::from_secs(BANNER_RETRY_SECS)
        {
            return;
        }
        self.banner_failed.remove(&url);
        self.banner_fetching.insert(url.clone());
        self.tasks.fetch_banner_image(url);
    }

    fn on_banner_image(&mut self, url: String, result: Result<egui::ColorImage, String>) {
        self.banner_fetching.remove(&url);
        match result {
            Ok(image) => {
                if self.banner_textures.len() >= MAX_BANNER_TEXTURES {
                    self.banner_textures.clear();
                }
                let texture = self.ctx.load_texture(format!("banner:{url}"), image, egui::TextureOptions::LINEAR);
                self.banner_textures.insert(url, texture);
            }
            Err(e) => {
                diag::log(format!("Không tải được ảnh banner {url}: {e}"));
                self.banner_failed.insert(url, Instant::now());
            }
        }
    }

    /// Khoảng chờ tới lần vẽ lại kế tiếp của banner (để hiệu ứng chạy mượt mà không vẽ khi đứng yên).
    fn banner_repaint_in(&mut self) -> Option<Duration> {
        if !self.banner_visible() {
            return None;
        }
        let now = self.clock();
        let (interval, next_change) = {
            let cur = self.banner.tick(now);
            let interval = cur
                .as_ref()
                .and_then(|c| banner_ui::repaint_interval(peamark_core::banner::Style::parse(&c.notification.style)));
            (interval, self.banner.next_change())
        };
        let until_change = next_change.map(|t| (t - now).max(0.0));
        let secs = match (interval, until_change) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        };
        secs.map(|s| Duration::from_secs_f64(s.max(0.005)))
    }

    // ----- Cài đặt --------------------------------------------------------------------------------------------

    /// `change_language`: lưu config, báo ngôn ngữ mới lên server khi đã đăng nhập.
    pub(crate) fn set_language(&mut self, lang: Lang) {
        if lang == self.session.lang() {
            return;
        }
        let report = self.session.set_lang(lang);
        if report {
            self.tasks.report_language(self.session.token().to_owned(), lang);
        }
        if self.session.must_update() {
            self.show_update_banner();
        }
    }

    pub(crate) fn set_theme(&mut self, theme: Theme) {
        if theme == self.session.theme() {
            return;
        }
        let new = self.session.toggle_theme();
        self.pal = Palette::of(new);
        theme::activate(&self.ctx, new);
    }

    pub(crate) fn toggle_theme(&mut self) {
        let next = self.session.theme().toggled();
        self.set_theme(next);
    }

    pub(crate) fn set_min_to_tray(&mut self, on: bool) {
        self.session.set_min_to_tray(on);
    }

    pub(crate) fn set_autostart(&mut self, on: bool) {
        if let Err(e) = platform::set_autostart(on) {
            diag::log(format!("Lỗi khởi động cùng Windows: {e}"));
            self.toast(ToastKind::Error, e);
        }
        // Hiển thị đúng trạng thái thật trong hệ thống, kể cả khi ghi thất bại.
        self.autostart = platform::autostart_enabled();
    }

    // ----- Tiện ích -------------------------------------------------------------------------------------------

    pub(crate) fn toast(&mut self, kind: ToastKind, text: impl Into<String>) {
        self.toast = Some(Toast { text: text.into(), kind, until: Instant::now() + Duration::from_secs(TOAST_SECS) });
    }

    /// Mở liên kết bằng trình duyệt mặc định (chỉ http/https).
    pub(crate) fn open_url(&mut self, url: &str) {
        if !is_web_url(url) {
            diag::log(format!("Bỏ qua liên kết không phải http/https: {url}"));
            return;
        }
        if let Err(e) = (self.hooks.open_url)(url.trim()) {
            diag::log(format!("Không mở được trình duyệt: {e}"));
            self.toast(ToastKind::Error, e);
        }
    }

    pub(crate) fn open_update_page(&mut self) {
        let url = self.session.update_url().to_string();
        self.open_url(&url);
    }

    /// Các công cụ gọi hàm này trước khi chạy một thao tác: chưa đăng nhập hoặc đang bị khoá cập nhật thì báo và trả
    /// `false` (`check_login_and_redirect`).
    pub(crate) fn guard_tool_run(&mut self) -> bool {
        match self.session.check_can_run() {
            Ok(()) => true,
            Err(RunBlocked::LoginRequired) => {
                self.toast(ToastKind::Warning, self.t("msg_login_req"));
                false
            }
            Err(RunBlocked::UpdateRequired { .. }) => {
                self.dialog = Some(Dialog::UpdateAvailable);
                false
            }
        }
    }

    // ----- Cửa sổ và khay hệ thống ----------------------------------------------------------------------------

    fn tray_labels(&self) -> TrayLabels {
        TrayLabels {
            open: self.t("tray_open").to_string(),
            quit: self.t("tray_quit").to_string(),
            tooltip: format!("{APP_NAME} {APP_VERSION}"),
        }
    }

    /// `minimize_to_tray`: ẩn cửa sổ và hiện biểu tượng ở khay. Không tạo được biểu tượng thì chỉ thu nhỏ xuống thanh
    /// tác vụ (bản Python để app ẩn hẳn và không còn cách mở lại).
    fn hide_to_tray(&mut self, ctx: &egui::Context) {
        let labels = self.tray_labels();
        match (self.hooks.tray_show)(ctx, &labels) {
            Ok(tray) => {
                self.tray = Some(tray);
                self.hidden = true;
                ctx.send_viewport_cmd(ViewportCommand::Visible(false));
            }
            Err(e) => {
                diag::log(format!("Không tạo được biểu tượng khay: {e}"));
                ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
            }
        }
    }

    /// `show_window`: gỡ biểu tượng khay và đưa cửa sổ về phía trước.
    fn restore_from_tray(&mut self, ctx: &egui::Context) {
        self.tray = None;
        self.hidden = false;
        ctx.send_viewport_cmd(ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(ViewportCommand::Focus);
    }

    fn handle_close_request(&mut self, ctx: &egui::Context) {
        if self.hidden || !ctx.input(|i| i.viewport().close_requested()) {
            return;
        }
        if self.session.min_to_tray() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.hide_to_tray(ctx);
        }
        // Không bật "thu nhỏ xuống khay" thì để cửa sổ đóng và app thoát bình thường.
    }

    fn handle_tray_actions(&mut self, ctx: &egui::Context) {
        while let Some(action) = (self.hooks.tray_poll)() {
            match action {
                TrayAction::Open => self.restore_from_tray(ctx),
                TrayAction::Quit => {
                    // Gỡ biểu tượng trước khi thoát để khay không còn biểu tượng "ma".
                    self.tray = None;
                    (self.hooks.quit)();
                }
            }
        }
    }

    // ----- Vòng lặp -------------------------------------------------------------------------------------------

    fn drain_inbox(&mut self) {
        for msg in self.inbox.drain() {
            match msg {
                Msg::Login { req, remember, result } => self.on_login_result(req, remember, result),
                Msg::Sync(SyncEvent::Config(cfg)) => self.on_config(cfg),
                Msg::Sync(SyncEvent::Balance { token, response }) => self.on_balance(token, response),
                Msg::SyncFinished => self.sync_busy = false,
                Msg::BannerImage { url, result } => self.on_banner_image(url, result),
                Msg::Tool(event) => self.on_tool_event(event),
            }
        }
    }

    /// Phần "logic" mỗi nhịp: chạy cả khi cửa sổ đang ẩn dưới khay (để đồng bộ và nhận lệnh từ khay vẫn hoạt động).
    pub fn tick(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        self.drain_inbox();
        self.handle_close_request(ctx);
        self.handle_tray_actions(ctx);
        self.maybe_start_sync(now);
        self.maybe_fetch_banner_image(now);
        if self.toast.as_ref().is_some_and(|t| now >= t.until) {
            self.toast = None;
        }

        // Lên lịch lần chạy kế tiếp: tới hạn đồng bộ, hết thông báo nhanh, khung hình kế của banner.
        let mut wake = if self.sync_busy || self.autologin_pending {
            Duration::from_secs(1)
        } else {
            self.next_sync.saturating_duration_since(now)
        };
        if let Some(toast) = &self.toast {
            wake = wake.min(toast.until.saturating_duration_since(now));
        }
        if let Some(banner) = self.banner_repaint_in() {
            wake = wake.min(banner);
        }
        if let Some(progress) = self.tick_tools() {
            wake = wake.min(progress);
        }
        ctx.request_repaint_after(wake.max(Duration::from_millis(5)));
    }

    /// Vẽ toàn bộ giao diện.
    pub fn show(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.handle_dropped_files(&ctx);
        self.ui_sidebar(ui);
        let frame = egui::Frame::new().fill(self.pal.bg).inner_margin(egui::Margin::symmetric(28, 22));
        egui::CentralPanel::default_margins().frame(frame).show(ui, |ui| {
            self.ui_banner_strip(ui);
            self.ui_page(ui);
        });
        self.ui_drop_overlay(&ctx);
        self.ui_dialogs(&ctx);
        self.ui_toast(&ctx);
    }
}

impl eframe::App for PeaMarkApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.tick(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        self.pal.bg.to_normalized_gamma_f32()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_links_are_opened() {
        assert!(is_web_url("https://peamark.com/x"));
        assert!(is_web_url("  HTTP://example.com "));
        assert!(!is_web_url("file:///C:/Windows/System32/calc.exe"));
        assert!(!is_web_url("ms-msdt:/id PCWDiagnostic"));
        assert!(!is_web_url("javascript:alert(1)"));
        assert!(!is_web_url(""));
    }

    #[test]
    fn pages_cover_the_python_tabs_and_cost_keys() {
        // Chỉ "TẠO LIST" (tab Tạo list) tính phí `tools`; ba nút lọc RAW của tab Lọc file miễn phí nên tab đó không có khoá giá.
        let keys: Vec<_> = Page::TOOLS.iter().filter_map(|p| p.cost_key()).collect();
        assert_eq!(keys, ["nle", "lr_c1", "c1_xmp", "tools", "clean", "opt"]);
        assert_eq!(Page::BuildList.cost_key(), Some("tools"));
        assert_eq!(Page::Filter.cost_key(), None);
        assert_eq!(Page::Settings.cost_key(), None);
        // Nhãn giá có ở mọi trang công cụ (Lọc file hiện "MIỄN PHÍ" cố định) và không có ở trang Cài đặt.
        assert!(Page::TOOLS.iter().all(|p| p.shows_cost()));
        assert!(!Page::Settings.shows_cost());
        // Mọi khoá i18n của trang phải tồn tại (thiếu khoá thì `tr` trả lại chính khoá).
        for page in Page::TOOLS.iter().chain([&Page::Settings]) {
            let (vi, en) = (tr(Lang::Vi, page.title_key()), tr(Lang::En, page.title_key()));
            assert_ne!(vi, page.title_key());
            assert_ne!(en, page.title_key());
            assert!(!peamark_core::i18n::tooltip(Lang::Vi, page.tooltip_key()).is_empty());
        }
    }

    /// Thứ tự các tab trên thanh bên: NLE Convert | Preset | C1 → XMP Mix | Tạo list | Lọc file | Dọn dẹp | Dung lượng.
    #[test]
    fn sidebar_tab_order_is_nle_first_and_build_list_just_above_filter() {
        let titles = |lang| Page::TOOLS.iter().map(|p| tr(lang, p.title_key())).collect::<Vec<_>>();
        assert_eq!(
            titles(Lang::Vi),
            ["NLE Convert", "Preset", "C1 → XMP Mix", "Tạo list", "Lọc file", "Dọn dẹp", "Dung lượng"]
        );
        assert_eq!(
            titles(Lang::En),
            ["NLE Convert", "Preset", "C1 → XMP Mix", "Create List", "Filter", "Clean Up", "Space"]
        );
        // Không có hai tab trùng, và mỗi tab có biểu tượng riêng để phân biệt trên thanh bên.
        let mut icons: Vec<_> = Page::TOOLS.iter().chain([&Page::Settings]).map(|p| p.icon()).collect();
        icons.sort_unstable();
        icons.dedup();
        assert_eq!(icons.len(), Page::TOOLS.len() + 1);
        // Mở app là rơi vào tab đầu tiên.
        assert_eq!(Page::TOOLS[0], Page::Nle);
    }
}

#[cfg(test)]
mod flow_tests;
