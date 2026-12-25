//! Màn hình Files — lọc, sao chép / di chuyển file RAW theo danh sách khách chọn.
//!
//! Bố cục dàn ngang như màn hình List để vừa khung 960×640 mà không phải cuộn: mỗi thẻ một hàng —
//! hàng đầu gồm icon thư mục, công tắc "Sao chép / Di chuyển" (bên trái) và ô chọn thư mục nguồn;
//! đuôi file (kèm "Tất cả file"); danh sách lọc cùng ô "Khớp cả đuôi"; chính sách khi trùng tên.
//! Bảng kết quả chỉ hiện sau khi chạy xong và bị xoá khi đổi chế độ hoặc thư mục nguồn.

use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{ActiveTheme, Disableable, Icon, Sizable, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::domain::{
    ConflictPolicy, ExtensionFilter, FilterSource, JobPayload, JobReport, JobRequest, LogEntry,
    LogStatus, TransferMode, TransferRequest,
};
use crate::i18n::{self, Strings, fill, format_size};
use crate::jobs::{JobController, JobStatus};
use crate::services::Processor;
use crate::state::AppState;
use crate::ui::layout;
use crate::ui::widgets::{
    Card, ExtensionPicker, PathPicker, RunPanel, Tone, dropped_dirs, list_frame, list_header,
    list_row, note, pick_path,
};

/// Số dòng nhật ký tối đa vẽ ra một lần (phần còn lại ghi "…và N dòng nữa").
const MAX_LOG_ROWS: usize = 300;

/// Chiều cao vùng cuộn của bảng kết quả (≈ 3 dòng). Cộng thanh tiêu đề cột và viền, cả bảng cao
/// ≈ 141px: sau khi chạy xong, bốn thẻ + thanh hành động + bảng chiếm ≈ 500px trên ≈ 518px của thân
/// màn hình ở khung 960×640 (dài hơn thì bảng tự cuộn bên trong).
const RESULTS_MAX_HEIGHT: Pixels = px(108.);

pub struct FilesView {
    state: Entity<AppState>,
    job: Entity<JobController>,
    extensions: Entity<ExtensionPicker>,
    source_dir: Option<PathBuf>,
    filter: Option<FilterSource>,
    filter_invalid: bool,
    exact_ext: bool,
    on_conflict: ConflictPolicy,
    mode: TransferMode,
    /// Kết quả lần chạy gần nhất; `None` khi chưa chạy hoặc đã bị xoá (đổi chế độ / thư mục nguồn).
    results: Option<Vec<LogEntry>>,
    consumed: bool,
    _subscriptions: Vec<Subscription>,
}

impl FilesView {
    pub fn new(
        state: Entity<AppState>,
        processor: Arc<dyn Processor>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let job = cx.new(|_| JobController::new(processor));
        let extensions =
            cx.new(|cx| ExtensionPicker::new(state.clone(), |t| t.files_card_ext, window, cx));

        let subscriptions = vec![
            cx.observe(&state, |_, _, cx| cx.notify()),
            cx.observe(&extensions, |_, _, cx| cx.notify()),
            cx.observe(&job, |this, job, cx| {
                let running = job.read(cx).is_running();
                this.extensions
                    .update(cx, |picker, cx| picker.set_disabled(running, cx));

                let finished = match job.read(cx).status() {
                    JobStatus::Done(report) if !this.consumed => Some(report.clone()),
                    _ => None,
                };
                if let Some(report) = finished {
                    this.consumed = true;
                    this.finish(&report);
                }
                cx.notify();
            }),
        ];

        Self {
            state,
            job,
            extensions,
            source_dir: None,
            filter: None,
            filter_invalid: false,
            // Mặc định khớp cả tên lẫn đuôi (như bản cũ).
            exact_ext: true,
            on_conflict: ConflictPolicy::default(),
            mode: TransferMode::default(),
            results: None,
            consumed: true,
            _subscriptions: subscriptions,
        }
    }

    // ── Hành động ────────────────────────────────────────────────────────

    fn pick_source(&mut self, cx: &mut Context<Self>) {
        let prompt = i18n::strings(self.state.read(cx).lang()).pick_folder_prompt;
        pick_path(true, prompt, cx, |this: &mut Self, path, cx| {
            this.set_source(Some(path), cx);
        });
    }

    /// Đổi thư mục nguồn: kết quả của lần chạy trước không còn đúng nên xoá ngay.
    fn set_source(&mut self, dir: Option<PathBuf>, cx: &mut Context<Self>) {
        self.source_dir = dir;
        self.clear_results(cx);
        cx.notify();
    }

    /// Đổi chế độ sao chép / di chuyển (không đổi được khi đang chạy); kết quả cũ bị xoá ngay.
    fn set_mode(&mut self, mode: TransferMode, cx: &mut Context<Self>) {
        if self.mode == mode || self.job.read(cx).is_running() {
            return;
        }
        self.mode = mode;
        self.clear_results(cx);
        cx.notify();
    }

    /// Xoá kết quả của lần chạy trước: bảng kết quả và trạng thái "xong" ở thanh hành động.
    fn clear_results(&mut self, cx: &mut Context<Self>) {
        if self.job.read(cx).is_running() {
            return;
        }
        self.results = None;
        self.job.update(cx, |job, cx| job.reset(cx));
    }

    fn pick_filter(&mut self, directories: bool, cx: &mut Context<Self>) {
        let t = i18n::strings(self.state.read(cx).lang());
        let prompt = if directories {
            t.pick_folder_prompt
        } else {
            t.pick_file_prompt
        };
        pick_path(directories, prompt, cx, move |this: &mut Self, path, cx| {
            this.set_filter(&path, directories);
            cx.notify();
        });
    }

    /// Nhận danh sách lọc từ hộp thoại hoặc kéo-thả; sai loại thì báo lỗi, giữ nguyên lựa chọn cũ.
    fn set_filter(&mut self, path: &std::path::Path, is_dir: bool) {
        match FilterSource::classify(path, is_dir) {
            Some(source) => {
                self.filter = Some(source);
                self.filter_invalid = false;
            }
            None => self.filter_invalid = true,
        }
    }

    /// Bấm BẮT ĐẦU: hỏi thư mục đích ngay lúc này, chọn xong mới chạy.
    fn start(&mut self, cx: &mut Context<Self>) {
        let Some(source_dir) = self.source_dir.clone() else {
            return;
        };
        let extensions = self.extensions.read(cx).filter(cx);
        if extensions.is_empty() {
            return;
        }

        let prompt = i18n::strings(self.state.read(cx).lang()).files_dest_prompt;
        pick_path(true, prompt, cx, move |this: &mut Self, dest_dir, cx| {
            this.transfer(source_dir, dest_dir, extensions, cx);
        });
    }

    fn transfer(
        &mut self,
        source_dir: PathBuf,
        dest_dir: PathBuf,
        extensions: ExtensionFilter,
        cx: &mut Context<Self>,
    ) {
        let request = JobRequest::Transfer(TransferRequest {
            source_dir,
            dest_dir,
            filter: self.filter.clone(),
            exact_ext: self.exact_ext,
            extensions,
            on_conflict: self.on_conflict,
            mode: self.mode,
        });
        self.results = None;
        self.consumed = false;
        self.job.update(cx, |job, cx| job.start(request, cx));
    }

    fn finish(&mut self, report: &JobReport) {
        if let JobPayload::Log(entries) = &*report.payload {
            self.results = Some(entries.clone());
        }
    }

    // ── Các thẻ giao diện ────────────────────────────────────────────────

    /// Hàng đầu: icon thư mục, công tắc sao chép / di chuyển ở bên trái và ô chọn thư mục nguồn
    /// chiếm phần còn lại. Không có tiêu đề chữ — placeholder của ô đã nói rõ đây là thư mục nguồn.
    fn source_card(&self, t: &'static Strings, running: bool, cx: &Context<Self>) -> AnyElement {
        Card::with_lead(self.mode_switch(t, running, cx))
            .icon(Lucide::FolderOpen)
            .inline(
                PathPicker::new("files-source", Lucide::Folder, self.source_dir.clone())
                    .placeholder(t.files_source_placeholder)
                    .browse_label(t.btn_browse)
                    .clear_tooltip(t.path_clear)
                    .disabled(running)
                    .on_pick(cx.listener(|this, _, _, cx| this.pick_source(cx)))
                    .on_clear(cx.listener(|this, _, _, cx| this.set_source(None, cx)))
                    .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                        if let Some(dir) = dropped_dirs(paths).into_iter().next() {
                            this.set_source(Some(dir), cx);
                        }
                    })),
            )
            .into_any_element()
    }

    /// Công tắc "Sao chép / Di chuyển"; mờ đi khi đang chạy.
    fn mode_switch(&self, t: &'static Strings, running: bool, cx: &Context<Self>) -> AnyElement {
        let labels = [t.files_mode_copy, t.files_mode_move];

        h_flex()
            .when(running, |this| this.opacity(0.5))
            .child(
                TabBar::new("files-mode")
                    .segmented()
                    .small()
                    .selected_index(self.mode.index())
                    .on_click(cx.listener(|this, index: &usize, _, cx| {
                        if let Some(&mode) = TransferMode::ALL.get(*index) {
                            this.set_mode(mode, cx);
                        }
                    }))
                    .children(labels.map(|label| Tab::new().label(label))),
            )
            .into_any_element()
    }

    /// Danh sách lọc: nhãn, ô chọn (kèm hai nút chọn .txt / thư mục) và ô "Khớp cả đuôi" chung một
    /// hàng; chọn sai loại thì báo lỗi bằng một dòng chữ đỏ ngay dưới. Hẹp thì ô "Khớp cả đuôi"
    /// xuống dòng.
    fn filter_card(&self, t: &'static Strings, running: bool, cx: &Context<Self>) -> AnyElement {
        let tag = self.filter.as_ref().map(|source| match source {
            FilterSource::TextFile(_) => t.files_tag_txt,
            FilterSource::Folder(_) => t.files_tag_folder,
        });
        let invalid = self.filter_invalid.then(|| {
            div()
                .text_xs()
                .text_color(cx.theme().danger)
                .child(t.files_filter_invalid)
        });

        Card::new(t.files_card_filter)
            .icon(Lucide::ListFilter)
            .inline(
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .items_center()
                    .gap_x_4()
                    .gap_y_2()
                    .child(
                        div().flex_1().min_w(px(360.)).child(
                            PathPicker::new(
                                "files-filter",
                                Lucide::FileText,
                                self.filter
                                    .as_ref()
                                    .map(|source| source.path().to_path_buf()),
                            )
                            .placeholder(t.files_filter_placeholder)
                            .browse_label(t.files_pick_txt)
                            .clear_tooltip(t.path_clear)
                            .tag(tag)
                            .disabled(running)
                            .on_pick(cx.listener(|this, _, _, cx| this.pick_filter(false, cx)))
                            .secondary(
                                t.files_pick_folder,
                                cx.listener(|this, _, _, cx| this.pick_filter(true, cx)),
                            )
                            .on_clear(cx.listener(|this, _, _, cx| {
                                this.filter = None;
                                this.filter_invalid = false;
                                cx.notify();
                            }))
                            .on_drop(cx.listener(
                                |this, paths: &ExternalPaths, _, cx| {
                                    if let Some(path) = paths.paths().first() {
                                        this.set_filter(path, path.is_dir());
                                        cx.notify();
                                    }
                                },
                            )),
                        ),
                    )
                    .child(
                        Checkbox::new("files-exact-ext")
                            .label(t.files_exact_ext)
                            .checked(self.exact_ext)
                            .disabled(running)
                            .on_click(cx.listener(|this, checked: &bool, _, cx| {
                                this.exact_ext = *checked;
                                cx.notify();
                            })),
                    ),
            )
            .children(invalid)
            .into_any_element()
    }

    /// Chính sách khi trùng tên ở đích: tiêu đề thẻ và ba lựa chọn chung một hàng.
    fn conflict_card(&self, t: &'static Strings, cx: &Context<Self>) -> AnyElement {
        Card::new(t.files_on_conflict)
            .icon(Lucide::Replace)
            .inline(
                h_flex().child(
                    TabBar::new("files-conflict")
                        .segmented()
                        .small()
                        .selected_index(self.on_conflict.index())
                        .on_click(cx.listener(|this, index: &usize, _, cx| {
                            if let Some(&policy) = ConflictPolicy::ALL.get(*index) {
                                this.on_conflict = policy;
                                cx.notify();
                            }
                        }))
                        .child(Tab::new().label(t.files_conflict_overwrite))
                        .child(Tab::new().label(t.files_conflict_skip))
                        .child(Tab::new().label(t.files_conflict_rename)),
                ),
            )
            .into_any_element()
    }

    /// Di chuyển sẽ xóa file gốc → cảnh báo ngay dưới thanh hành động, chỉ khi chưa có kết quả
    /// (bảng kết quả sẽ thế chỗ sau khi chạy xong).
    fn move_warning(&self, t: &'static Strings, cx: &App) -> Option<AnyElement> {
        (self.mode == TransferMode::Move && self.results.is_none()).then(|| {
            note(
                Lucide::TriangleAlert,
                t.files_move_warning,
                Tone::Warning,
                cx,
            )
        })
    }

    /// Bảng kết quả — chỉ hiện sau khi chạy xong, không bọc thẻ có tiêu đề để dành chỗ; dài hơn
    /// `RESULTS_MAX_HEIGHT` thì cuộn bên trong.
    fn results_table(&self, t: &'static Strings, cx: &App) -> Option<AnyElement> {
        let entries = self
            .results
            .as_ref()
            .filter(|entries| !entries.is_empty())?;
        let theme = cx.theme();

        let mut rows: Vec<AnyElement> = entries
            .iter()
            .take(MAX_LOG_ROWS)
            .map(|entry| log_row(entry, t, cx))
            .collect();
        let hidden = entries.len().saturating_sub(MAX_LOG_ROWS);
        if hidden > 0 {
            rows.push(
                list_row(cx)
                    .py_1p5()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(fill(t.rows_more, &[("n", hidden.to_string())]))
                    .into_any_element(),
            );
        }

        let header = list_header(cx)
            .py_1p5()
            .child(div().w(px(170.)).flex_none().child(t.files_log_status))
            .child(div().w(px(180.)).flex_none().child(t.files_log_name))
            .child(div().flex_1().min_w_0().child(t.files_log_detail))
            .child(
                div()
                    .w(px(80.))
                    .flex_none()
                    .text_right()
                    .child(t.files_log_size),
            )
            .into_any_element();

        Some(list_frame(
            "files-log",
            RESULTS_MAX_HEIGHT,
            Some(header),
            rows,
            cx,
        ))
    }
}

/// Một dòng nhật ký: trạng thái (icon + chữ) · tên file · chi tiết · dung lượng.
fn log_row(entry: &LogEntry, t: &'static Strings, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let (icon, color, label) = match entry.status {
        LogStatus::Copied => (Lucide::Copy, theme.success, t.log_copied),
        LogStatus::Moved => (Lucide::MoveRight, theme.info, t.log_moved),
        LogStatus::Overwritten => (Lucide::Replace, theme.warning, t.log_overwritten),
        LogStatus::Renamed => (Lucide::Pencil, theme.info, t.log_renamed),
        LogStatus::Skipped => (Lucide::SkipForward, theme.muted_foreground, t.log_skipped),
        LogStatus::Failed => (Lucide::CircleX, theme.danger, t.log_failed),
        LogStatus::Missing => (Lucide::SearchX, theme.warning, t.log_missing),
    };
    let detail_color = if entry.status == LogStatus::Failed {
        theme.danger
    } else {
        theme.muted_foreground
    };

    list_row(cx)
        .py_1p5()
        .text_sm()
        .child(
            h_flex()
                .w(px(170.))
                .flex_none()
                .gap_2()
                .items_center()
                .text_color(color)
                .child(Icon::new(icon).small())
                .child(div().truncate().child(label)),
        )
        .child(
            div()
                .w(px(180.))
                .flex_none()
                .truncate()
                .font_family(theme.mono_font_family.clone())
                .child(entry.name.clone()),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_xs()
                .text_color(detail_color)
                .child(entry.detail.clone()),
        )
        .child(
            div()
                .w(px(80.))
                .flex_none()
                .text_right()
                .text_xs()
                .text_color(theme.muted_foreground)
                .when(entry.status != LogStatus::Missing, |this| {
                    this.child(format_size(entry.size))
                }),
        )
        .into_any_element()
}

impl Render for FilesView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.state.read(cx).lang();
        let t = i18n::strings(lang);
        let (running, status) = {
            let job = self.job.read(cx);
            (job.is_running(), job.status().clone())
        };

        let has_extensions = !self.extensions.read(cx).filter(cx).is_empty();
        let blocker = if self.source_dir.is_none() {
            Some(t.hint_pick_source)
        } else if !has_extensions {
            Some(t.hint_pick_ext)
        } else {
            None
        };

        v_flex()
            .w_full()
            .gap(layout::SECTION_GAP)
            .child(self.source_card(t, running, cx))
            .child(self.extensions.clone())
            .child(self.filter_card(t, running, cx))
            .child(self.conflict_card(t, cx))
            .child(
                RunPanel::new(t.files_start, lang, status)
                    .primary_icon(Lucide::Play)
                    .compact(true)
                    .blocker(blocker)
                    .on_run(cx.listener(|this, _, _, cx| this.start(cx)))
                    .on_cancel(cx.listener(|this, _, _, cx| {
                        this.job.update(cx, |job, _| job.cancel());
                    }))
                    .on_reset(cx.listener(|this, _, _, cx| {
                        this.job.update(cx, |job, cx| job.reset(cx));
                    })),
            )
            .children(self.move_warning(t, cx))
            .children(self.results_table(t, cx))
    }
}
