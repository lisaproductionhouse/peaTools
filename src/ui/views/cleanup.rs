//! Màn hình Dọn dẹp — tìm và dọn file rác: sidecar lẻ, ảnh NON-RAW, ảnh trùng.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::ButtonVariant;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{ActiveTheme, Disableable, WindowExt, h_flex, v_flex};
use gpui_kit::*;

use crate::domain::{
    CleanAction, CleanOptions, CleanRequest, JobPayload, JobReport, JobRequest, JunkItem, JunkKind,
    KEEP_TYPES, ScanJunkRequest,
};
use crate::i18n::{self, Strings, fill, format_size};
use crate::jobs::{JobController, JobStatus};
use crate::services::Processor;
use crate::state::AppState;
use crate::ui::layout;
use crate::ui::widgets::{
    ActionStyle, Card, PathPicker, RunAction, RunPanel, Tone, dropped_dirs, empty_state,
    list_frame, list_header, list_row, note, pick_path,
};

/// Số dòng tối đa vẽ ra một lần (phần còn lại ghi "…và N dòng nữa").
const MAX_ROWS: usize = 300;

enum Pending {
    Scan,
    /// Chỉ số các mục đang được dời / xóa — xong thì bỏ khỏi danh sách.
    Clean(Vec<usize>),
}

pub struct CleanupView {
    state: Entity<AppState>,
    job: Entity<JobController>,
    project_dir: Option<PathBuf>,
    kind: JunkKind,
    options: CleanOptions,
    items: Vec<JunkItem>,
    selected: HashSet<usize>,
    scanned: bool,
    pending: Option<Pending>,
    consumed: bool,
    _subscriptions: Vec<Subscription>,
}

impl CleanupView {
    pub fn new(
        state: Entity<AppState>,
        processor: Arc<dyn Processor>,
        cx: &mut Context<Self>,
    ) -> Self {
        let job = cx.new(|_| JobController::new(processor));

        let subscriptions = vec![
            cx.observe(&state, |_, _, cx| cx.notify()),
            cx.observe(&job, |this, job, cx| {
                let finished = match job.read(cx).status() {
                    JobStatus::Done(report) if !this.consumed => Some(report.clone()),
                    JobStatus::Failed(_) | JobStatus::Cancelled => {
                        this.pending = None;
                        None
                    }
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
            project_dir: None,
            kind: JunkKind::default(),
            options: CleanOptions::default(),
            items: Vec::new(),
            selected: HashSet::new(),
            scanned: false,
            pending: None,
            consumed: true,
            _subscriptions: subscriptions,
        }
    }

    // ── Hành động ────────────────────────────────────────────────────────

    fn pick_project(&mut self, cx: &mut Context<Self>) {
        let prompt = i18n::strings(self.state.read(cx).lang()).pick_folder_prompt;
        pick_path(true, prompt, cx, |this: &mut Self, path, cx| {
            this.set_project(Some(path), cx);
        });
    }

    /// Đổi thư mục / loại quét thì kết quả cũ không còn đúng nữa → xóa.
    fn set_project(&mut self, dir: Option<PathBuf>, cx: &mut Context<Self>) {
        self.project_dir = dir;
        self.clear_results(cx);
    }

    fn set_kind(&mut self, kind: JunkKind, cx: &mut Context<Self>) {
        self.kind = kind;
        self.clear_results(cx);
    }

    /// Đổi tuỳ chọn thì danh sách cũ không còn đúng (vd. vừa tick giữ JPG) → xóa.
    fn set_options(&mut self, options: CleanOptions, cx: &mut Context<Self>) {
        if self.options != options && !self.job.read(cx).is_running() {
            self.options = options;
            self.clear_results(cx);
        }
    }

    fn clear_results(&mut self, cx: &mut Context<Self>) {
        self.items.clear();
        self.selected.clear();
        self.scanned = false;
        self.pending = None;
        self.job.update(cx, |job, cx| job.reset(cx));
        cx.notify();
    }

    fn scan(&mut self, cx: &mut Context<Self>) {
        let Some(project_dir) = self.project_dir.clone() else {
            return;
        };
        self.pending = Some(Pending::Scan);
        self.consumed = false;
        let request = JobRequest::ScanJunk(ScanJunkRequest {
            project_dir,
            kind: self.kind,
            options: self.options,
        });
        self.job.update(cx, |job, cx| job.start(request, cx));
    }

    fn clean(&mut self, action: CleanAction, cx: &mut Context<Self>) {
        let Some(project_dir) = self.project_dir.clone() else {
            return;
        };
        let mut indices: Vec<usize> = self.selected.iter().copied().collect();
        indices.sort_unstable();
        if indices.is_empty() {
            return;
        }

        let items = indices
            .iter()
            .filter_map(|&index| self.items.get(index))
            .cloned()
            .collect();
        self.pending = Some(Pending::Clean(indices));
        self.consumed = false;
        let request = JobRequest::Clean(CleanRequest {
            project_dir,
            action,
            items,
        });
        self.job.update(cx, |job, cx| job.start(request, cx));
    }

    /// Xóa vĩnh viễn không hoàn tác được → luôn hỏi xác nhận trước.
    fn confirm_delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.selected.len();
        if count == 0 {
            return;
        }
        let t = i18n::strings(self.state.read(cx).lang());
        let view = cx.entity();

        window.open_alert_dialog(cx, move |alert, _window, _cx| {
            let view = view.clone();
            alert
                .title(fill(t.clean_delete_title, &[("n", count.to_string())]))
                .description(t.clean_delete_body)
                .confirm()
                .ok_text(t.clean_delete)
                .ok_variant(ButtonVariant::Danger)
                .cancel_text(t.cancel)
                .on_ok(move |_, _window, cx| {
                    view.update(cx, |this, cx| {
                        this.clean(CleanAction::DeletePermanently, cx)
                    });
                    true
                })
        });
    }

    fn finish(&mut self, report: &JobReport) {
        match self.pending.take() {
            Some(Pending::Scan) => {
                if let JobPayload::Junk(items) = &*report.payload {
                    self.items = items.clone();
                    self.selected = (0..self.items.len()).collect();
                    self.scanned = true;
                }
            }
            Some(Pending::Clean(done)) => {
                let done: HashSet<usize> = done.into_iter().collect();
                // Mục không dọn được (hoặc chưa làm vì bấm Huỷ) vẫn ở lại danh sách.
                let remaining: HashSet<&str> = match &*report.payload {
                    JobPayload::Junk(items) => {
                        items.iter().map(|item| item.path.as_str()).collect()
                    }
                    _ => HashSet::new(),
                };
                self.items = std::mem::take(&mut self.items)
                    .into_iter()
                    .enumerate()
                    .filter(|(index, item)| {
                        !done.contains(index) || remaining.contains(item.path.as_str())
                    })
                    .map(|(_, item)| item)
                    .collect();
                self.selected.clear();
            }
            None => {}
        }
    }

    fn toggle_all(&mut self, on: bool, cx: &mut Context<Self>) {
        self.selected = if on {
            (0..self.items.len()).collect()
        } else {
            HashSet::new()
        };
        cx.notify();
    }

    fn toggle_row(&mut self, index: usize, on: bool, cx: &mut Context<Self>) {
        if on {
            self.selected.insert(index);
        } else {
            self.selected.remove(&index);
        }
        cx.notify();
    }

    // ── Các thẻ giao diện ────────────────────────────────────────────────

    fn project_card(&self, t: &'static Strings, running: bool, cx: &Context<Self>) -> AnyElement {
        Card::new(t.card_project_dir)
            .icon(Lucide::FolderOpen)
            .inline(
                PathPicker::new("clean-project", Lucide::Folder, self.project_dir.clone())
                    .placeholder(t.project_dir_placeholder)
                    .browse_label(t.btn_browse)
                    .clear_tooltip(t.path_clear)
                    .disabled(running)
                    .on_pick(cx.listener(|this, _, _, cx| this.pick_project(cx)))
                    .on_clear(cx.listener(|this, _, _, cx| this.set_project(None, cx)))
                    .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                        if let Some(dir) = dropped_dirs(paths).into_iter().next() {
                            this.set_project(Some(dir), cx);
                        }
                    })),
            )
            .into_any_element()
    }

    fn kind_card(&self, t: &'static Strings, cx: &Context<Self>) -> AnyElement {
        // Mô tả đổi theo loại quét.
        let description = match self.kind {
            JunkKind::OrphanSidecar => t.clean_desc_sidecar,
            JunkKind::NonRaw => t.clean_desc_nonraw,
            JunkKind::Duplicate => t.clean_desc_dupes,
        };

        Card::new(t.clean_card_kind)
            .icon(Lucide::ScanSearch)
            .child(
                h_flex().child(
                    TabBar::new("clean-kind")
                        .segmented()
                        .selected_index(self.kind.index())
                        .on_click(cx.listener(|this, index: &usize, _, cx| {
                            if let Some(&kind) = JunkKind::ALL.get(*index) {
                                this.set_kind(kind, cx);
                            }
                        }))
                        .child(Tab::new().label(t.clean_kind_sidecar))
                        .child(Tab::new().label(t.clean_kind_nonraw))
                        .child(Tab::new().label(t.clean_kind_dupes)),
                ),
            )
            .children(self.options_row(t, cx))
            .child(note(Lucide::Info, description, Tone::Info, cx))
            .into_any_element()
    }

    /// Tuỳ chọn theo loại quét: đuôi giữ lại (non-RAW) hoặc cách chọn bản giữ (ảnh trùng).
    fn options_row(&self, t: &'static Strings, cx: &Context<Self>) -> Option<AnyElement> {
        let running = self.job.read(cx).is_running();
        let options = self.options;
        let row = h_flex().flex_wrap().items_center().gap_x_4().gap_y_2();
        match self.kind {
            JunkKind::OrphanSidecar => None,
            JunkKind::NonRaw => Some(
                row.child(div().text_sm().child(t.clean_keep_label))
                    .children(KEEP_TYPES.iter().enumerate().map(|(index, label)| {
                        Checkbox::new(("clean-keep", index))
                            .label(*label)
                            .checked(options.keep[index])
                            .disabled(running)
                            .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                                let mut next = this.options;
                                next.keep[index] = *checked;
                                this.set_options(next, cx);
                            }))
                    }))
                    .into_any_element(),
            ),
            JunkKind::Duplicate => Some(
                row.child(
                    Checkbox::new("clean-keep-newest")
                        .label(t.clean_keep_newest)
                        .checked(options.keep_newest)
                        .disabled(running)
                        .on_click(cx.listener(|this, checked: &bool, _, cx| {
                            let next = CleanOptions {
                                keep_newest: *checked,
                                ..this.options
                            };
                            this.set_options(next, cx);
                        })),
                )
                .child(
                    Checkbox::new("clean-strip-suffix")
                        .label(t.clean_strip_suffix)
                        .checked(options.strip_suffix)
                        .disabled(running)
                        .on_click(cx.listener(|this, checked: &bool, _, cx| {
                            let next = CleanOptions {
                                strip_suffix: *checked,
                                ..this.options
                            };
                            this.set_options(next, cx);
                        })),
                )
                .into_any_element(),
            ),
        }
    }

    fn results_card(&self, t: &'static Strings, running: bool, cx: &Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let total = self.items.len();

        let body = if !self.scanned {
            empty_state(Lucide::ScanSearch, t.clean_results_initial, cx)
        } else if self.items.is_empty() {
            empty_state(Lucide::CircleCheck, t.clean_results_none, cx)
        } else {
            let selected_size: u64 = self
                .selected
                .iter()
                .filter_map(|&index| self.items.get(index))
                .map(|item| item.size)
                .sum();
            let summary = fill(
                t.clean_selected,
                &[
                    ("n", self.selected.len().to_string()),
                    ("total", total.to_string()),
                    ("size", format_size(selected_size)),
                ],
            );

            let header = list_header(cx)
                .child(
                    Checkbox::new("junk-all")
                        .label(t.clean_select_all)
                        .checked(total > 0 && self.selected.len() == total)
                        .disabled(running)
                        .on_click(cx.listener(|this, checked: &bool, _, cx| {
                            this.toggle_all(*checked, cx);
                        })),
                )
                .child(div().flex_1())
                .child(summary)
                .into_any_element();

            let mut rows: Vec<AnyElement> = self
                .items
                .iter()
                .enumerate()
                .take(MAX_ROWS)
                .map(|(index, item)| self.junk_row(index, item, t, running, cx))
                .collect();
            if total > MAX_ROWS {
                rows.push(
                    list_row(cx)
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(fill(t.rows_more, &[("n", (total - MAX_ROWS).to_string())]))
                        .into_any_element(),
                );
            }
            list_frame("junk-list", layout::LIST_MAX_HEIGHT, Some(header), rows, cx)
        };

        Card::new(t.clean_card_results)
            .icon(Lucide::BrushCleaning)
            .child(body)
            .into_any_element()
    }

    fn junk_row(
        &self,
        index: usize,
        item: &JunkItem,
        t: &'static Strings,
        running: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let reason = match (&item.duplicate_of, self.kind) {
            (Some(original), _) => {
                let mut reason = fill(t.clean_reason_dupe, &[("name", original.clone())]);
                if let Some(new_name) = &item.rename_kept_to {
                    reason.push_str(" · ");
                    reason.push_str(&fill(t.clean_reason_rename, &[("name", new_name.clone())]));
                }
                reason
            }
            (None, JunkKind::OrphanSidecar) => t.clean_reason_sidecar.to_owned(),
            (None, _) => t.clean_reason_nonraw.to_owned(),
        };

        list_row(cx)
            .child(
                Checkbox::new(("junk-row", index))
                    .checked(self.selected.contains(&index))
                    .disabled(running)
                    .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                        this.toggle_row(index, *checked, cx);
                    })),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().text_sm().child(item.path.clone()))
                    .child(
                        div()
                            .truncate()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(reason),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(format_size(item.size)),
            )
            .into_any_element()
    }
}

impl Render for CleanupView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.state.read(cx).lang();
        let t = i18n::strings(lang);
        let (running, status) = {
            let job = self.job.read(cx);
            (job.is_running(), job.status().clone())
        };
        let has_selection = !self.selected.is_empty();
        let needs_selection = self.scanned && !self.items.is_empty() && !has_selection;

        let panel = RunPanel::new(t.clean_scan, lang, status)
            .primary_icon(Lucide::ScanSearch)
            .blocker(
                self.project_dir
                    .is_none()
                    .then_some(t.hint_pick_project_dir),
            )
            .hint(
                self.project_dir
                    .is_none()
                    .then_some(t.hint_pick_project_dir)
                    .or(needs_selection.then_some(t.hint_select_files)),
            )
            .on_run(cx.listener(|this, _, _, cx| this.scan(cx)))
            .on_cancel(cx.listener(|this, _, _, cx| {
                this.job.update(cx, |job, _| job.cancel());
            }))
            .on_reset(cx.listener(|this, _, _, cx| {
                this.job.update(cx, |job, cx| job.reset(cx));
            }))
            .action(
                RunAction::new(
                    "clean-move",
                    t.clean_move,
                    Lucide::FolderInput,
                    ActionStyle::Secondary,
                    cx.listener(|this, _, _, cx| this.clean(CleanAction::MoveToDelete, cx)),
                )
                .enabled(has_selection),
            )
            .action(
                RunAction::new(
                    "clean-delete",
                    t.clean_delete,
                    Lucide::Trash,
                    ActionStyle::Danger,
                    cx.listener(|this, _, window, cx| this.confirm_delete(window, cx)),
                )
                .enabled(has_selection),
            );

        v_flex()
            .w_full()
            .gap(layout::SECTION_GAP)
            .child(self.project_card(t, running, cx))
            .child(self.kind_card(t, cx))
            .child(panel)
            .child(self.results_card(t, running, cx))
    }
}
