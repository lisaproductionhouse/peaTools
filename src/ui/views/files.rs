//! Màn hình Files — lọc, sao chép / di chuyển file RAW theo danh sách khách chọn.

use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{ActiveTheme, Disableable, Icon, Sizable, h_flex, v_flex};
use gpui_kit::*;

use crate::domain::{
    ConflictPolicy, FilterSource, JobPayload, JobReport, JobRequest, LogEntry, LogStatus, Screen,
    TransferMode, TransferRequest,
};
use crate::i18n::{self, Strings, fill, format_size};
use crate::jobs::{JobController, JobStatus};
use crate::services::{Processor, sample_file_log};
use crate::state::AppState;
use crate::ui::widgets::{
    Card, ExtensionPicker, PathPicker, RunPanel, Tone, dropped_dirs, empty_state, field, hint,
    list_frame, list_header, list_row, note, pick_path,
};

/// Số dòng nhật ký tối đa vẽ ra một lần (phần còn lại ghi "…và N dòng nữa").
const MAX_LOG_ROWS: usize = 300;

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
    log: Vec<LogEntry>,
    /// `true` khi `log` vẫn là dữ liệu mẫu (chưa chạy lần nào).
    log_is_sample: bool,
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
        let extensions = cx.new(|cx| ExtensionPicker::new(state.clone(), window, cx));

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
            exact_ext: false,
            on_conflict: ConflictPolicy::default(),
            mode: TransferMode::default(),
            log: sample_file_log(),
            log_is_sample: true,
            consumed: true,
            _subscriptions: subscriptions,
        }
    }

    // ── Hành động ────────────────────────────────────────────────────────

    fn pick_source(&mut self, cx: &mut Context<Self>) {
        let prompt = i18n::strings(self.state.read(cx).lang()).pick_folder_prompt;
        pick_path(true, prompt, cx, |this: &mut Self, path, cx| {
            this.source_dir = Some(path);
            cx.notify();
        });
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
        let extensions = self.extensions.read(cx).extensions(cx);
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
        extensions: Vec<String>,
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
        self.consumed = false;
        self.job.update(cx, |job, cx| job.start(request, cx));
    }

    fn finish(&mut self, report: &JobReport) {
        if let JobPayload::Log(entries) = &*report.payload {
            self.log = entries.clone();
            self.log_is_sample = false;
        }
    }

    // ── Các thẻ giao diện ────────────────────────────────────────────────

    fn source_card(&self, t: &'static Strings, running: bool, cx: &Context<Self>) -> AnyElement {
        Card::new(t.files_card_source)
            .icon(Lucide::FolderOpen)
            .child(
                PathPicker::new("files-source", Lucide::Folder, self.source_dir.clone())
                    .placeholder(t.files_source_placeholder)
                    .browse_label(t.btn_browse)
                    .clear_tooltip(t.path_clear)
                    .disabled(running)
                    .on_pick(cx.listener(|this, _, _, cx| this.pick_source(cx)))
                    .on_clear(cx.listener(|this, _, _, cx| {
                        this.source_dir = None;
                        cx.notify();
                    }))
                    .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                        if let Some(dir) = dropped_dirs(paths).into_iter().next() {
                            this.source_dir = Some(dir);
                            cx.notify();
                        }
                    })),
            )
            .child(hint(t.files_dest_hint, cx))
            .into_any_element()
    }

    fn filter_card(&self, t: &'static Strings, running: bool, cx: &Context<Self>) -> AnyElement {
        let tag = self.filter.as_ref().map(|source| match source {
            FilterSource::TextFile(_) => t.files_tag_txt,
            FilterSource::Folder(_) => t.files_tag_folder,
        });
        let invalid = self.filter_invalid.then(|| {
            note(
                Lucide::TriangleAlert,
                t.files_filter_invalid,
                Tone::Danger,
                cx,
            )
        });

        Card::new(t.files_card_filter)
            .icon(Lucide::ListFilter)
            .description(t.files_filter_desc)
            .child(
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
                .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                    if let Some(path) = paths.paths().first() {
                        this.set_filter(path, path.is_dir());
                        cx.notify();
                    }
                })),
            )
            .children(invalid)
            .child(
                v_flex()
                    .gap_1()
                    .child(
                        Checkbox::new("files-exact-ext")
                            .label(t.files_exact_ext)
                            .checked(self.exact_ext)
                            .disabled(running)
                            .on_click(cx.listener(|this, checked: &bool, _, cx| {
                                this.exact_ext = *checked;
                                cx.notify();
                            })),
                    )
                    .child(hint(t.files_exact_hint, cx)),
            )
            .into_any_element()
    }

    fn options_card(&self, t: &'static Strings, cx: &Context<Self>) -> AnyElement {
        let on_conflict = TabBar::new("files-conflict")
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
            .child(Tab::new().label(t.files_conflict_rename));

        let mode = TabBar::new("files-mode")
            .segmented()
            .small()
            .selected_index(self.mode.index())
            .on_click(cx.listener(|this, index: &usize, _, cx| {
                if let Some(&mode) = TransferMode::ALL.get(*index) {
                    this.mode = mode;
                    cx.notify();
                }
            }))
            .child(Tab::new().label(t.files_mode_copy))
            .child(Tab::new().label(t.files_mode_move));

        // Di chuyển sẽ xóa file gốc → cảnh báo ngay tại chỗ.
        let move_warning = (self.mode == TransferMode::Move).then(|| {
            note(
                Lucide::TriangleAlert,
                t.files_move_warning,
                Tone::Warning,
                cx,
            )
        });

        Card::new(t.files_card_run)
            .icon(Lucide::SlidersHorizontal)
            .child(
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .items_start()
                    .gap_x_8()
                    .gap_y_4()
                    .child(field(t.files_on_conflict, h_flex().child(on_conflict)))
                    .child(field(t.files_mode, h_flex().child(mode))),
            )
            .children(move_warning)
            .into_any_element()
    }

    /// Khung "Nhật ký / Danh sách file kết quả".
    fn log_card(&self, t: &'static Strings, cx: &App) -> AnyElement {
        let theme = cx.theme();

        let rows: Vec<AnyElement> = self
            .log
            .iter()
            .take(MAX_LOG_ROWS)
            .map(|entry| log_row(entry, t, cx))
            .collect();
        let hidden = self.log.len().saturating_sub(MAX_LOG_ROWS);

        let header = list_header(cx)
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

        let body = if rows.is_empty() {
            empty_state(Lucide::Inbox, t.files_log_empty, cx)
        } else {
            let mut rows = rows;
            if hidden > 0 {
                rows.push(
                    list_row(cx)
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(fill(t.rows_more, &[("n", hidden.to_string())]))
                        .into_any_element(),
                );
            }
            list_frame("files-log", px(340.), Some(header), rows, cx)
        };

        let mut card = Card::new(t.files_card_log).icon(Lucide::ListChecks);
        if self.log_is_sample {
            card = card.aside(
                div()
                    .px_2()
                    .py_0p5()
                    .rounded_full()
                    .bg(theme.warning.opacity(0.15))
                    .text_xs()
                    .text_color(theme.warning)
                    .child(t.files_log_sample),
            );
        }
        card.child(body).into_any_element()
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
    };
    let detail_color = if entry.status == LogStatus::Failed {
        theme.danger
    } else {
        theme.muted_foreground
    };

    list_row(cx)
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
                .child(format_size(entry.size)),
        )
        .into_any_element()
}

impl Render for FilesView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (lang, cost) = {
            let state = self.state.read(cx);
            (state.lang(), state.cost_of(Screen::Files))
        };
        let t = i18n::strings(lang);
        let (running, status) = {
            let job = self.job.read(cx);
            (job.is_running(), job.status().clone())
        };

        let has_extensions = !self.extensions.read(cx).extensions(cx).is_empty();
        let blocker = if self.source_dir.is_none() {
            Some(t.hint_pick_source)
        } else if !has_extensions {
            Some(t.hint_pick_ext)
        } else {
            None
        };

        v_flex()
            .w_full()
            .gap_5()
            .child(self.source_card(t, running, cx))
            .child(self.filter_card(t, running, cx))
            .child(
                Card::new(t.files_card_ext)
                    .icon(Lucide::ListFilter)
                    .child(self.extensions.clone()),
            )
            .child(self.options_card(t, cx))
            .child(
                RunPanel::new(t.files_start, cost, lang, status)
                    .primary_icon(Lucide::Play)
                    .blocker(blocker)
                    .on_run(cx.listener(|this, _, _, cx| this.start(cx)))
                    .on_cancel(cx.listener(|this, _, _, cx| {
                        this.job.update(cx, |job, _| job.cancel());
                    }))
                    .on_reset(cx.listener(|this, _, _, cx| {
                        this.job.update(cx, |job, cx| job.reset(cx));
                    })),
            )
            .child(self.log_card(t, cx))
    }
}
