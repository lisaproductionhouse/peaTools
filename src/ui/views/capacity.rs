//! Màn hình Dung lượng — tìm tổ hợp file/folder gần hạn mức nhất để copy sang USB/Drive.
//! Bước quét ra danh sách + dung lượng là mock; thuật toán chọn (`domain::capacity`) là logic thật.

use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{Input, InputEvent, InputState, MaskPattern, NumberInput};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::progress::Progress;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{
    ActiveTheme, Disableable, Icon, Selectable, Sizable, WindowExt, h_flex, v_flex,
};
use gpui_kit::*;

use crate::domain::{
    CapacityKind, CapacityMode, CapacityPlan, CapacityScanRequest, JobPayload, JobReport,
    JobRequest, SizedItem, parse_extensions, parse_gb, plan_capacity,
};
use crate::i18n::{self, Strings, fill, format_size};
use crate::jobs::{JobController, JobStatus};
use crate::services::Processor;
use crate::state::AppState;
use crate::ui::layout;
use crate::ui::widgets::{
    ActionStyle, Card, Choice, ChoiceList, RunAction, RunPanel, dropped_dirs, empty_state, field,
    hint, list_frame, list_header, list_row, pick_path,
};

/// Hạn mức hay dùng (GB) để chọn nhanh.
const QUICK_LIMITS: [&str; 6] = ["8", "16", "32", "64", "128", "256"];
/// Số dòng kết quả tối đa vẽ ra một lần.
const MAX_ROWS: usize = 300;

struct CachedPlan {
    /// (chế độ, hạn mức byte, điều kiện "Từ", phiên bản danh sách quét)
    key: (CapacityMode, u64, String, u64),
    plan: CapacityPlan,
}

pub struct CapacityView {
    state: Entity<AppState>,
    processor: Arc<dyn Processor>,
    job: Entity<JobController>,
    sources: Vec<PathBuf>,
    kind: CapacityKind,
    types: Entity<InputState>,
    mode: CapacityMode,
    from: Entity<InputState>,
    limit: Entity<InputState>,
    /// Danh sách mục đã quét (`JobPayload::Items`).
    items: Option<Arc<JobPayload>>,
    items_version: u64,
    cached_plan: Option<CachedPlan>,
    consumed: bool,
    _subscriptions: Vec<Subscription>,
}

impl CapacityView {
    pub fn new(
        state: Entity<AppState>,
        processor: Arc<dyn Processor>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let job = cx.new(|_| JobController::new(processor.clone()));
        let types = cx.new(|cx| InputState::new(window, cx).placeholder("mp4, mov, jpg, png"));
        let from = cx.new(|cx| InputState::new(window, cx).placeholder("01_Wedding_Ceremony"));
        let limit = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value("32")
                .placeholder("32")
                .mask_pattern(MaskPattern::Number {
                    separator: None,
                    fraction: Some(2),
                })
                .min(0.5)
        });

        let subscriptions = vec![
            cx.observe(&state, |_, _, cx| cx.notify()),
            cx.subscribe(&types, |_, _, _: &InputEvent, cx| cx.notify()),
            cx.subscribe(&from, |_, _, _: &InputEvent, cx| cx.notify()),
            cx.subscribe(&limit, |_, _, _: &InputEvent, cx| cx.notify()),
            cx.observe(&job, |this, job, cx| {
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
            processor,
            job,
            sources: Vec::new(),
            kind: CapacityKind::default(),
            types,
            mode: CapacityMode::default(),
            from,
            limit,
            items: None,
            items_version: 0,
            cached_plan: None,
            consumed: true,
            _subscriptions: subscriptions,
        }
    }

    // ── Dữ liệu ──────────────────────────────────────────────────────────

    fn items(&self) -> &[SizedItem] {
        match self.items.as_deref() {
            Some(JobPayload::Items(items)) => items,
            _ => &[],
        }
    }

    /// Kết quả chọn cho hạn mức / chế độ / điều kiện "Từ" hiện tại; tính lại khi đầu vào đổi.
    fn plan(&mut self, limit: Option<u64>, from: &str) -> Option<CapacityPlan> {
        let limit = limit?;
        self.items.as_ref()?;

        let key = (self.mode, limit, from.to_owned(), self.items_version);
        if self
            .cached_plan
            .as_ref()
            .is_none_or(|cached| cached.key != key)
        {
            let plan = plan_capacity(self.items(), self.mode, limit, from);
            self.cached_plan = Some(CachedPlan { key, plan });
        }
        self.cached_plan.as_ref().map(|cached| cached.plan.clone())
    }

    fn finish(&mut self, report: &JobReport) {
        if matches!(&*report.payload, JobPayload::Items(_)) {
            self.items = Some(report.payload.clone());
            self.items_version += 1;
        }
    }

    // ── Hành động ────────────────────────────────────────────────────────

    fn add_source(&mut self, dir: PathBuf, cx: &mut Context<Self>) {
        if !self.sources.contains(&dir) {
            self.sources.push(dir);
            self.invalidate(cx);
        }
    }

    fn remove_source(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < self.sources.len() {
            self.sources.remove(index);
            self.invalidate(cx);
        }
    }

    fn set_kind(&mut self, kind: CapacityKind, cx: &mut Context<Self>) {
        self.kind = kind;
        self.invalidate(cx);
    }

    /// Nguồn hoặc loại quét đổi → danh sách đã quét không còn đúng.
    fn invalidate(&mut self, cx: &mut Context<Self>) {
        self.items = None;
        self.cached_plan = None;
        self.job.update(cx, |job, cx| job.reset(cx));
        cx.notify();
    }

    fn pick_source(&mut self, cx: &mut Context<Self>) {
        let prompt = i18n::strings(self.state.read(cx).lang()).pick_folder_prompt;
        pick_path(true, prompt, cx, |this: &mut Self, path, cx| {
            this.add_source(path, cx)
        });
    }

    fn set_limit(&mut self, text: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        self.limit
            .update(cx, |input, cx| input.set_value(text, window, cx));
    }

    fn scan(&mut self, cx: &mut Context<Self>) {
        if self.sources.is_empty() {
            return;
        }
        let extensions = if self.kind == CapacityKind::Folder {
            Vec::new()
        } else {
            parse_extensions(&self.types.read(cx).value())
        };

        self.consumed = false;
        let request = JobRequest::ScanCapacity(CapacityScanRequest {
            sources: self.sources.clone(),
            kind: self.kind,
            extensions,
        });
        self.job.update(cx, |job, cx| job.start(request, cx));
    }

    /// Nhờ Explorer chọn sẵn các mục trong tổ hợp để kéo-thả / copy sang USB.
    fn select_in_explorer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let limit = parse_gb(&self.limit.read(cx).value());
        let from = self.from.read(cx).value().to_string();
        let Some(plan) = self.plan(limit, &from) else {
            return;
        };

        let paths: Vec<PathBuf> = plan
            .selected
            .iter()
            .filter_map(|&index| self.items().get(index))
            .map(|item| item.path.clone())
            .collect();
        if paths.is_empty() {
            return;
        }

        let t = i18n::strings(self.state.read(cx).lang());
        let _ = self.processor.reveal_in_explorer(&paths);
        let message = fill(t.cap_explorer_done, &[("n", paths.len().to_string())]);
        window.push_notification(Notification::success(message), cx);
    }

    // ── Các thẻ giao diện ────────────────────────────────────────────────

    fn sources_card(&self, t: &'static Strings, running: bool, cx: &Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let primary = theme.primary;

        let rows: Vec<AnyElement> = self
            .sources
            .iter()
            .enumerate()
            .map(|(index, dir)| {
                h_flex()
                    .w_full()
                    .gap_2()
                    .items_center()
                    .px_3()
                    .py_1p5()
                    .rounded(theme.radius)
                    .bg(theme.muted.opacity(0.4))
                    .child(
                        Icon::new(Lucide::Folder)
                            .small()
                            .text_color(theme.muted_foreground),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_sm()
                            .child(dir.display().to_string()),
                    )
                    .child(
                        Button::new(("cap-remove", index))
                            .ghost()
                            .xsmall()
                            .icon(Lucide::X)
                            .tooltip(t.cap_remove)
                            .disabled(running)
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.remove_source(index, cx)),
                            ),
                    )
                    .into_any_element()
            })
            .collect();

        let zone = v_flex()
            .w_full()
            .gap_2()
            .p_3()
            .rounded(theme.radius)
            .border_1()
            .border_dashed()
            .border_color(theme.border)
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                for dir in dropped_dirs(paths) {
                    this.add_source(dir, cx);
                }
            }))
            .drag_over::<ExternalPaths>(move |style, _, _, _| {
                style.border_color(primary).bg(primary.opacity(0.08))
            })
            .child(if rows.is_empty() {
                div()
                    .py_3()
                    .text_sm()
                    .text_center()
                    .text_color(theme.muted_foreground)
                    .child(t.cap_sources_empty)
                    .into_any_element()
            } else {
                v_flex()
                    .w_full()
                    .gap_1p5()
                    .children(rows)
                    .into_any_element()
            });

        Card::new(t.cap_card_sources)
            .icon(Lucide::HardDrive)
            .description(t.cap_sources_desc)
            .aside(
                Button::new("cap-add")
                    .outline()
                    .icon(Lucide::FolderPlus)
                    .label(t.cap_add_folder)
                    .disabled(running)
                    .on_click(cx.listener(|this, _, _, cx| this.pick_source(cx))),
            )
            .child(zone)
            .into_any_element()
    }

    fn scan_card(&self, t: &'static Strings, running: bool, cx: &Context<Self>) -> AnyElement {
        let uses_types = self.kind != CapacityKind::Folder;
        let types_hint = if uses_types {
            format!(
                "{} ({})",
                t.cap_types_hint,
                self.kind.default_extensions().join(", ")
            )
        } else {
            t.cap_types_off.to_owned()
        };

        Card::new(t.cap_card_scan)
            .icon(Lucide::ScanSearch)
            .child(
                h_flex().child(
                    TabBar::new("cap-kind")
                        .segmented()
                        .selected_index(self.kind.index())
                        .on_click(cx.listener(|this, index: &usize, _, cx| {
                            if let Some(&kind) = CapacityKind::ALL.get(*index) {
                                this.set_kind(kind, cx);
                            }
                        }))
                        .child(Tab::new().icon(Lucide::Folder).label(t.cap_kind_folder))
                        .child(Tab::new().icon(Lucide::Film).label(t.cap_kind_video))
                        .child(Tab::new().icon(Lucide::Image).label(t.cap_kind_photo)),
                ),
            )
            .child(field(
                t.cap_types,
                v_flex()
                    .gap_2()
                    .child(
                        div()
                            .max_w(px(420.))
                            .child(Input::new(&self.types).disabled(running || !uses_types)),
                    )
                    .child(hint(types_hint, cx)),
            ))
            .into_any_element()
    }

    fn algo_card(
        &self,
        t: &'static Strings,
        running: bool,
        limit_valid: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let current = parse_gb(&self.limit.read(cx).value());
        let sequential = self.mode == CapacityMode::Sequential;

        let modes = vec![
            Choice::new(t.cap_mode_combo).detail(t.cap_mode_combo_desc),
            Choice::new(t.cap_mode_seq).detail(t.cap_mode_seq_desc),
        ];

        let chips = h_flex()
            .flex_wrap()
            .gap_1p5()
            .children(QUICK_LIMITS.iter().enumerate().map(|(index, &text)| {
                let selected = current.is_some_and(|bytes| parse_gb(text) == Some(bytes));
                Button::new(("cap-limit-chip", index))
                    .outline()
                    .xsmall()
                    .selected(selected)
                    .label(format!("{text} GB"))
                    .disabled(running)
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.set_limit(text, window, cx)),
                    )
            }));
        let limit_note = if limit_valid {
            hint(t.cap_limit_hint, cx)
        } else {
            div()
                .text_xs()
                .text_color(theme.danger)
                .child(t.cap_limit_invalid)
        };

        let limit_block = field(
            t.cap_limit,
            v_flex()
                .gap_2()
                .child(
                    div()
                        .w(px(200.))
                        .child(NumberInput::new(&self.limit).disabled(running)),
                )
                .child(chips)
                .child(limit_note),
        )
        .w(px(340.));

        let from_block = field(
            t.cap_from,
            v_flex()
                .gap_2()
                .child(
                    div()
                        .max_w(px(320.))
                        .child(Input::new(&self.from).disabled(running || !sequential)),
                )
                .child(hint(
                    if sequential {
                        t.cap_from_hint
                    } else {
                        t.cap_from_off
                    },
                    cx,
                )),
        )
        .flex_1()
        .min_w(px(260.));

        Card::new(t.cap_card_algo)
            .icon(Lucide::SlidersHorizontal)
            .child(field(
                t.cap_mode,
                ChoiceList::new("cap-mode", modes, self.mode.index())
                    .disabled(running)
                    .on_select(cx.listener(|this, index: &usize, _, cx| {
                        if let Some(&mode) = CapacityMode::ALL.get(*index) {
                            this.mode = mode;
                            cx.notify();
                        }
                    })),
            ))
            .child(
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .items_start()
                    .gap_x_8()
                    .gap_y_5()
                    .child(limit_block)
                    .child(from_block),
            )
            .into_any_element()
    }

    fn results_card(
        &self,
        t: &'static Strings,
        plan: Option<&CapacityPlan>,
        limit: Option<u64>,
        cx: &App,
    ) -> AnyElement {
        let theme = cx.theme();
        let items = self.items();

        let body = match (self.items.is_some(), plan, limit) {
            (false, _, _) => empty_state(Lucide::ScanSearch, t.cap_results_initial, cx),
            (true, _, None) => empty_state(Lucide::TriangleAlert, t.cap_limit_invalid, cx),
            (true, Some(plan), Some(_)) if !plan.start_found => {
                let from = self.from.read(cx).value().to_string();
                empty_state(
                    Lucide::TriangleAlert,
                    fill(t.cap_start_missing, &[("name", from)]),
                    cx,
                )
            }
            (true, Some(plan), Some(_)) if plan.selected.is_empty() => {
                empty_state(Lucide::Inbox, t.cap_results_none, cx)
            }
            (true, Some(plan), Some(limit)) => {
                let free = limit.saturating_sub(plan.total);
                let percent = (plan.total as f64 / limit as f64 * 100.0) as f32;

                let summary =
                    v_flex()
                        .w_full()
                        .gap_2()
                        .child(
                            h_flex()
                                .w_full()
                                .gap_3()
                                .items_center()
                                .justify_between()
                                .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(
                                    fill(
                                        t.cap_summary,
                                        &[
                                            ("used", format_size(plan.total)),
                                            ("limit", format_size(limit)),
                                            ("free", format_size(free)),
                                        ],
                                    ),
                                ))
                                .child(div().text_sm().text_color(theme.muted_foreground).child(
                                    fill(
                                        t.cap_selected_count,
                                        &[
                                            ("n", plan.selected.len().to_string()),
                                            ("total", items.len().to_string()),
                                        ],
                                    ),
                                )),
                        )
                        .child(Progress::new("cap-fill").value(percent.clamp(0.0, 100.0)));

                let header = list_header(cx)
                    .child(div().w(px(40.)).flex_none().child("#"))
                    .child(div().flex_1().min_w_0().child(t.files_log_name))
                    .child(
                        div()
                            .w(px(90.))
                            .flex_none()
                            .text_right()
                            .child(t.files_log_size),
                    )
                    .into_any_element();
                let mut rows: Vec<AnyElement> = plan
                    .selected
                    .iter()
                    .take(MAX_ROWS)
                    .enumerate()
                    .filter_map(|(position, &index)| {
                        items
                            .get(index)
                            .map(|item| result_row(position + 1, item, cx))
                    })
                    .collect();
                if plan.selected.len() > MAX_ROWS {
                    rows.push(
                        list_row(cx)
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(fill(
                                t.rows_more,
                                &[("n", (plan.selected.len() - MAX_ROWS).to_string())],
                            ))
                            .into_any_element(),
                    );
                }

                v_flex()
                    .w_full()
                    .gap_4()
                    .child(summary)
                    .child(list_frame(
                        "cap-results",
                        layout::LIST_MAX_HEIGHT,
                        Some(header),
                        rows,
                        cx,
                    ))
                    .into_any_element()
            }
            _ => empty_state(Lucide::Inbox, t.cap_results_none, cx),
        };

        Card::new(t.cap_card_results)
            .icon(Lucide::ListChecks)
            .child(body)
            .into_any_element()
    }
}

fn result_row(position: usize, item: &SizedItem, cx: &App) -> AnyElement {
    let theme = cx.theme();

    list_row(cx)
        .text_sm()
        .child(
            div()
                .w(px(40.))
                .flex_none()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(position.to_string()),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(div().truncate().child(item.name.clone()))
                .child(
                    div()
                        .truncate()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(item.path.display().to_string()),
                ),
        )
        .child(
            div()
                .w(px(90.))
                .flex_none()
                .text_right()
                .child(format_size(item.size)),
        )
        .into_any_element()
}

impl Render for CapacityView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.state.read(cx).lang();
        let t = i18n::strings(lang);
        let (running, status) = {
            let job = self.job.read(cx);
            (job.is_running(), job.status().clone())
        };

        let limit = parse_gb(&self.limit.read(cx).value());
        let from = self.from.read(cx).value().to_string();
        let plan = self.plan(limit, &from);
        let has_selection = plan.as_ref().is_some_and(|plan| !plan.selected.is_empty());

        let panel = RunPanel::new(t.cap_scan, lang, status)
            .primary_icon(Lucide::ScanSearch)
            .blocker(self.sources.is_empty().then_some(t.hint_add_source))
            .on_run(cx.listener(|this, _, _, cx| this.scan(cx)))
            .on_cancel(cx.listener(|this, _, _, cx| {
                this.job.update(cx, |job, _| job.cancel());
            }))
            .on_reset(cx.listener(|this, _, _, cx| {
                this.job.update(cx, |job, cx| job.reset(cx));
            }))
            .action(
                RunAction::new(
                    "cap-explorer",
                    t.cap_explorer,
                    Lucide::MousePointerClick,
                    ActionStyle::Secondary,
                    cx.listener(|this, _, window, cx| this.select_in_explorer(window, cx)),
                )
                .enabled(has_selection),
            );

        v_flex()
            .w_full()
            .gap(layout::SECTION_GAP)
            .child(self.sources_card(t, running, cx))
            .child(self.scan_card(t, running, cx))
            .child(self.algo_card(t, running, limit.is_some(), cx))
            .child(panel)
            .child(self.results_card(t, plan.as_ref(), limit, cx))
    }
}
