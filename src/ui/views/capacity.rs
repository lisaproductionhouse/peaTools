//! Màn hình Dung lượng — tìm tổ hợp file/folder gần hạn mức nhất để copy sang USB/Drive.
//! Quét và thuật toán chọn (`domain::capacity` → `peatools-core`) là logic thật; tổ hợp được tính ở luồng nền.
//!
//! Bố cục dàn ngang để vừa khung 960×640 mà không phải cuộn: thư mục nguồn (ô thả + danh sách ≤ 2
//! dòng hiện sẵn), loại quét + đuôi file một hàng, thuật toán + giới hạn hai hàng; bảng kết quả
//! chỉ hiện sau khi quét và tự co theo số dòng thư mục nguồn. Thanh hành động ở chế độ gọn.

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
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::domain::{
    CapacityKind, CapacityMode, CapacityPlan, CapacityScanRequest, JobPayload, JobReport,
    JobRequest, LimitError, SizedItem, effective_limit, parse_extensions, plan_capacity,
};
use crate::i18n::{self, Strings, fill, format_size};
use crate::jobs::{JobController, JobStatus};
use crate::services::Processor;
use crate::state::AppState;
use crate::ui::layout;
use crate::ui::widgets::{
    ActionStyle, Card, RunAction, RunPanel, Tone, dropped_dirs, list_frame, list_row, note,
    pick_path,
};

/// Hạn mức hay dùng (GB) để chọn nhanh.
const QUICK_LIMITS: [&str; 6] = ["8", "16", "32", "64", "128", "256"];
/// Số dòng kết quả tối đa vẽ ra một lần.
const MAX_ROWS: usize = 300;
/// Số dòng thư mục nguồn hiện ra trước khi danh sách tự cuộn bên trong.
const SOURCES_VISIBLE_ROWS: usize = 2;
/// Chiều cao vùng cuộn của danh sách thư mục nguồn (`SOURCES_VISIBLE_ROWS` dòng).
const SOURCES_MAX_HEIGHT: Pixels = px(66.);
/// Mỗi dòng thư mục nguồn hiện thêm làm bảng kết quả thấp đi chừng này (px).
const SOURCE_ROW_STEP: f32 = 35.;
/// Chiều cao vùng cuộn của bảng kết quả khi chỉ có một dòng thư mục nguồn (px).
const RESULTS_BASE_HEIGHT: f32 = 128.;

/// (chế độ, hạn mức byte, điều kiện "Từ", phiên bản danh sách quét)
type PlanKey = (CapacityMode, u64, String, u64);

struct CachedPlan {
    key: PlanKey,
    plan: CapacityPlan,
}

pub struct CapacityView {
    state: Entity<AppState>,
    processor: Arc<dyn Processor>,
    job: Entity<JobController>,
    sources: Vec<PathBuf>,
    /// Loại đang tick (theo `CapacityKind::ALL`), tick được nhiều loại.
    kinds: [bool; CapacityKind::ALL.len()],
    /// Đuôi quét thêm ngoài các loại đã tick.
    types: Entity<InputState>,
    mode: CapacityMode,
    from: Entity<InputState>,
    limit: Entity<InputState>,
    /// "Dùng:" — phần đã dùng, trừ vào giới hạn (GB).
    used: Entity<InputState>,
    /// Phép tính tổ hợp đang chạy nền.
    pending_plan: Option<PlanKey>,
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
        let types = cx.new(|cx| InputState::new(window, cx).placeholder("braw, r3d, insv"));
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
        let used = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value("0")
                .placeholder("0")
                .mask_pattern(MaskPattern::Number {
                    separator: None,
                    fraction: Some(2),
                })
                .min(0.)
        });

        let subscriptions = vec![
            cx.observe(&state, |_, _, cx| cx.notify()),
            cx.subscribe(&types, |_, _, _: &InputEvent, cx| cx.notify()),
            cx.subscribe(&from, |_, _, _: &InputEvent, cx| cx.notify()),
            cx.subscribe(&limit, |_, _, _: &InputEvent, cx| cx.notify()),
            cx.subscribe(&used, |_, _, _: &InputEvent, cx| cx.notify()),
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
            // Mặc định chỉ tick Thư mục (như bản cũ).
            kinds: [true, false, false, false],
            types,
            mode: CapacityMode::default(),
            from,
            limit,
            used,
            pending_plan: None,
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
    /// `None` khi chưa quét, hạn mức sai, hoặc tổ hợp đang tính ở luồng nền.
    fn plan(
        &mut self,
        limit: Option<u64>,
        from: &str,
        cx: &mut Context<Self>,
    ) -> Option<CapacityPlan> {
        let limit = limit?;
        let Some(JobPayload::Items(_)) = self.items.as_deref() else {
            return None;
        };
        let key: PlanKey = (self.mode, limit, from.to_owned(), self.items_version);
        if let Some(cached) = &self.cached_plan
            && cached.key == key
        {
            return Some(cached.plan.clone());
        }
        if self.mode == CapacityMode::Sequential {
            let plan = plan_capacity(self.items(), self.mode, limit, from);
            self.cached_plan = Some(CachedPlan {
                key,
                plan: plan.clone(),
            });
            return Some(plan);
        }
        if self.pending_plan.as_ref() != Some(&key) {
            self.pending_plan = Some(key.clone());
            let payload = self.items.clone();
            cx.spawn(async move |this, cx| {
                let job_key = key.clone();
                let plan = cx
                    .background_spawn(async move {
                        let Some(JobPayload::Items(items)) = payload.as_deref() else {
                            return None;
                        };
                        Some(plan_capacity(items, job_key.0, job_key.1, &job_key.2))
                    })
                    .await;
                this.update(cx, |this, cx| {
                    if this.pending_plan.as_ref() == Some(&key)
                        && let Some(plan) = plan
                    {
                        this.pending_plan = None;
                        this.cached_plan = Some(CachedPlan { key, plan });
                        cx.notify();
                    }
                })
                .ok();
            })
            .detach();
        }
        None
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

    /// Tick / bỏ tick một loại.
    fn toggle_kind(&mut self, kind: CapacityKind, cx: &mut Context<Self>) {
        if !self.job.read(cx).is_running() {
            let index = kind.index();
            self.kinds[index] = !self.kinds[index];
            self.invalidate(cx);
        }
    }

    /// Nguồn hoặc loại quét đổi → danh sách đã quét không còn đúng.
    fn invalidate(&mut self, cx: &mut Context<Self>) {
        self.items = None;
        self.cached_plan = None;
        self.pending_plan = None;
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

    fn selected_kinds(&self) -> Vec<CapacityKind> {
        CapacityKind::ALL
            .into_iter()
            .filter(|kind| self.kinds[kind.index()])
            .collect()
    }

    fn limit_bytes(&self, cx: &App) -> Result<u64, LimitError> {
        effective_limit(&self.limit.read(cx).value(), &self.used.read(cx).value())
    }

    /// "Bắt đầu từ" chỉ áp ở chế độ Lần lượt (ô này chỉ hiện ở chế độ đó).
    fn start_from(&self, cx: &App) -> String {
        match self.mode {
            CapacityMode::Sequential => self.from.read(cx).value().to_string(),
            CapacityMode::Combination => String::new(),
        }
    }

    fn scan(&mut self, cx: &mut Context<Self>) {
        let kinds = self.selected_kinds();
        let extensions = parse_extensions(&self.types.read(cx).value());
        let Ok(limit) = self.limit_bytes(cx) else {
            return;
        };
        if self.sources.is_empty() || (kinds.is_empty() && extensions.is_empty()) {
            return;
        }
        self.consumed = false;
        let request = JobRequest::ScanCapacity(CapacityScanRequest {
            sources: self.sources.clone(),
            kinds,
            extensions,
            mode: self.mode,
            limit,
            limit_text: self.limit.read(cx).value().to_string(),
            from: self.start_from(cx),
        });
        self.job.update(cx, |job, cx| job.start(request, cx));
    }

    /// Nhờ Explorer chọn sẵn các mục trong tổ hợp (kèm sidecar) để kéo-thả / copy sang USB.
    fn select_in_explorer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let limit = self.limit_bytes(cx).ok();
        let from = self.start_from(cx);
        let Some(plan) = self.plan(limit, &from, cx) else {
            return;
        };
        let paths: Vec<PathBuf> = plan
            .selected
            .iter()
            .filter_map(|&index| self.items().get(index))
            .flat_map(|item| std::iter::once(item.path.clone()).chain(item.extra.iter().cloned()))
            .collect();
        if paths.is_empty() {
            return;
        }
        let count = plan.selected.len();
        let processor = self.processor.clone();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async move { processor.reveal_in_explorer(&paths) })
                .await;
            this.update_in(cx, |this, window, cx| {
                let t = i18n::strings(this.state.read(cx).lang());
                let note = match result {
                    Ok(()) => Notification::success(fill(
                        t.cap_explorer_done,
                        &[("n", count.to_string())],
                    )),
                    Err(error) => {
                        Notification::error(format!("{}: {error}", t.cap_explorer_failed))
                    }
                };
                window.push_notification(note, cx);
            })
            .ok();
        })
        .detach();
    }

    // ── Các thẻ giao diện ────────────────────────────────────────────────

    /// Thư mục nguồn: tiêu đề, ô thả thư mục (nét đứt) và nút thêm chung một hàng; các thư mục đã
    /// thêm hiện thành danh sách ngay dưới (tối đa vài dòng, nhiều hơn thì cuộn bên trong).
    fn sources_card(&self, t: &'static Strings, running: bool, cx: &Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let primary = theme.primary;
        let muted = theme.muted_foreground;

        let drop_field = h_flex()
            .w_full()
            .h(px(34.))
            .px_3()
            .gap_2()
            .items_center()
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
            .child(Icon::new(Lucide::Folder).small().text_color(muted))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_sm()
                    .text_color(muted)
                    .child(t.cap_sources_empty),
            );

        let list = (!self.sources.is_empty()).then(|| {
            let rows = self.sources.iter().enumerate().map(|(index, dir)| {
                h_flex()
                    .w_full()
                    .gap_2()
                    .items_center()
                    .pl_3()
                    .pr_1()
                    .py_0p5()
                    .rounded(theme.radius)
                    .bg(theme.muted.opacity(0.4))
                    .child(Icon::new(Lucide::Folder).small().text_color(muted))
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
            });
            div()
                .id("cap-sources")
                .w_full()
                .max_h(SOURCES_MAX_HEIGHT)
                .overflow_y_scroll()
                .child(v_flex().w_full().gap_1().children(rows))
        });

        Card::new(t.cap_card_sources)
            .icon(Lucide::HardDrive)
            .inline(drop_field)
            .aside(
                Button::new("cap-add")
                    .outline()
                    .icon(Lucide::FolderPlus)
                    .label(t.cap_add_folder)
                    .disabled(running)
                    .on_click(cx.listener(|this, _, _, cx| this.pick_source(cx))),
            )
            .children(list)
            .into_any_element()
    }

    /// Loại quét: tick nhiều loại (Thư mục / Video / RAW / Ảnh) và ô đuôi thêm chung một hàng.
    fn scan_card(&self, t: &'static Strings, running: bool, cx: &Context<Self>) -> AnyElement {
        let chips = h_flex().gap_1().children(CapacityKind::ALL.map(|kind| {
            let (icon, label) = match kind {
                CapacityKind::Folder => (Lucide::Folder, t.cap_kind_folder),
                CapacityKind::Video => (Lucide::Film, t.cap_kind_video),
                CapacityKind::Raw => (Lucide::Aperture, "RAW"),
                CapacityKind::Image => (Lucide::Image, t.cap_kind_photo),
            };
            Button::new(("cap-kind", kind.index()))
                .outline()
                .small()
                .icon(icon)
                .label(label)
                .selected(self.kinds[kind.index()])
                .disabled(running)
                .on_click(cx.listener(move |this, _, _, cx| this.toggle_kind(kind, cx)))
        }));
        Card::with_lead(chips)
            .icon(Lucide::ScanSearch)
            .inline(
                h_flex()
                    .w_full()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .flex_none()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child(t.cap_extra_ext),
                    )
                    .child(
                        div()
                            .flex_1()
                            .child(Input::new(&self.types).disabled(running)),
                    ),
            )
            .into_any_element()
    }

    /// Thuật toán: hàng 1 là công tắc Lần lượt / Tổ hợp kèm ô "Bắt đầu từ" (chỉ Lần lượt dùng; Tổ
    /// hợp thì thay bằng một dòng mô tả), hàng 2 là giới hạn GB cùng các mức chọn nhanh.
    fn algo_card(
        &self,
        t: &'static Strings,
        running: bool,
        limit_error: Option<LimitError>,
        cx: &Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let current = effective_limit(&self.limit.read(cx).value(), "0").ok();
        let sequential = self.mode == CapacityMode::Sequential;

        let mode_switch = h_flex().when(running, |this| this.opacity(0.5)).child(
            TabBar::new("cap-mode")
                .segmented()
                .small()
                .selected_index(self.mode.index())
                .on_click(cx.listener(|this, index: &usize, _, cx| {
                    if let Some(&mode) = CapacityMode::ALL.get(*index)
                        && !this.job.read(cx).is_running()
                    {
                        this.mode = mode;
                        cx.notify();
                    }
                }))
                .child(Tab::new().label(t.cap_mode_seq))
                .child(Tab::new().label(t.cap_mode_combo)),
        );

        let mode_detail = if sequential {
            h_flex()
                .w_full()
                .gap_2()
                .items_center()
                .child(
                    div()
                        .flex_none()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .child(t.cap_from),
                )
                .child(
                    div()
                        .flex_1()
                        .child(Input::new(&self.from).disabled(running)),
                )
                .into_any_element()
        } else {
            div()
                .truncate()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child(t.cap_mode_combo_desc)
                .into_any_element()
        };

        let chips = h_flex()
            .flex_wrap()
            .gap_1p5()
            .children(QUICK_LIMITS.iter().enumerate().map(|(index, &text)| {
                let selected = current.is_some_and(|bytes| effective_limit(text, "0") == Ok(bytes));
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
        let limit_row = h_flex()
            .w_full()
            .flex_wrap()
            .items_center()
            .gap_x_3()
            .gap_y_2()
            .child(
                div()
                    .flex_none()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .child(t.cap_limit),
            )
            .child(
                div()
                    .w(px(112.))
                    .child(NumberInput::new(&self.limit).disabled(running)),
            )
            .child(
                div()
                    .flex_none()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .child(t.cap_used),
            )
            .child(
                div()
                    .w(px(96.))
                    .child(NumberInput::new(&self.used).disabled(running)),
            )
            .child(chips)
            .children(limit_error.map(|error| {
                div()
                    .text_xs()
                    .text_color(theme.danger)
                    .child(limit_message(error, t))
            }));

        Card::with_lead(mode_switch)
            .icon(Lucide::SlidersHorizontal)
            .inline(mode_detail)
            .child(limit_row)
            .into_any_element()
    }

    /// Chiều cao vùng cuộn của bảng kết quả. Tính cho khung 960×640: phần còn lại của thân màn hình
    /// (≈ 518px) sau thẻ thư mục nguồn, hai thẻ tuỳ chọn, thanh hành động và dòng tóm tắt; mỗi dòng
    /// thư mục nguồn hiện ra thêm (tối đa `SOURCES_VISIBLE_ROWS`) lấy bớt `SOURCE_ROW_STEP`px.
    fn results_max_height(&self) -> Pixels {
        let source_rows = self.sources.len().clamp(1, SOURCES_VISIBLE_ROWS);
        px(RESULTS_BASE_HEIGHT - SOURCE_ROW_STEP * (source_rows - 1) as f32)
    }

    /// Kết quả quét — ẩn cho tới khi đã quét (và giới hạn hợp lệ; giới hạn sai đã báo ngay ở ô
    /// giới hạn). Gồm một dòng tóm tắt (đã dùng / giới hạn / còn trống, thanh lấp đầy, số mục đã
    /// chọn) và bảng các mục được chọn, dài hơn thì cuộn bên trong; hoặc một dòng thông báo khi
    /// không có gì.
    fn results_block(
        &self,
        t: &'static Strings,
        plan: Option<&CapacityPlan>,
        limit: Option<u64>,
        cx: &App,
    ) -> Option<AnyElement> {
        self.items.as_ref()?;
        let (plan, limit) = (plan?, limit?);
        let theme = cx.theme();
        let items = self.items();

        if !plan.start_found {
            let from = self.from.read(cx).value().to_string();
            return Some(note(
                Lucide::TriangleAlert,
                fill(t.cap_start_missing, &[("name", from)]),
                Tone::Warning,
                cx,
            ));
        }
        if plan.too_big {
            return Some(note(
                Lucide::TriangleAlert,
                t.cap_too_big,
                Tone::Warning,
                cx,
            ));
        }
        if plan.selected.is_empty() {
            return Some(note(Lucide::Inbox, t.cap_results_none, Tone::Info, cx));
        }

        let free = limit.saturating_sub(plan.total);
        let percent = (plan.total as f64 / limit as f64 * 100.0) as f32;

        let summary = h_flex()
            .w_full()
            .gap_3()
            .items_center()
            .child(
                div()
                    .flex_none()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(fill(
                        t.cap_summary,
                        &[
                            ("used", format_size(plan.total)),
                            ("limit", format_size(limit)),
                            ("free", format_size(free)),
                        ],
                    )),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(80.))
                    .child(Progress::new("cap-fill").value(percent.clamp(0.0, 100.0))),
            )
            .child(
                div()
                    .flex_none()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(fill(
                        t.cap_selected_count,
                        &[
                            ("n", plan.selected.len().to_string()),
                            ("total", items.len().to_string()),
                        ],
                    )),
            );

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
                    .py_1()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(fill(
                        t.rows_more,
                        &[("n", (plan.selected.len() - MAX_ROWS).to_string())],
                    ))
                    .into_any_element(),
            );
        }

        Some(
            v_flex()
                .w_full()
                .gap_2()
                .child(summary)
                .child(list_frame(
                    "cap-results",
                    self.results_max_height(),
                    None,
                    rows,
                    cx,
                ))
                .into_any_element(),
        )
    }
}

fn limit_message(error: LimitError, t: &'static Strings) -> &'static str {
    match error {
        LimitError::Invalid => t.cap_limit_invalid,
        LimitError::TooLarge => t.cap_limit_too_large,
    }
}

/// Một dòng kết quả: số thứ tự · tên · đường dẫn · dung lượng, gọn trong một dòng.
fn result_row(position: usize, item: &SizedItem, cx: &App) -> AnyElement {
    let theme = cx.theme();

    list_row(cx)
        .py_1()
        .text_sm()
        .child(
            div()
                .w(px(32.))
                .flex_none()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(position.to_string()),
        )
        .child(
            div()
                .w(px(220.))
                .flex_none()
                .truncate()
                .child(item.name.clone()),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(item.path.display().to_string()),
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

        let limit_result = self.limit_bytes(cx);
        let limit = limit_result.ok();
        let from = self.start_from(cx);
        let plan = self.plan(limit, &from, cx);
        let computing = plan.is_none() && limit.is_some() && self.pending_plan.is_some();
        let nothing_picked = self.selected_kinds().is_empty()
            && parse_extensions(&self.types.read(cx).value()).is_empty();
        let blocker = if self.sources.is_empty() {
            Some(t.hint_add_source)
        } else if nothing_picked {
            Some(t.hint_pick_kind)
        } else {
            limit_result.err().map(|error| limit_message(error, t))
        };
        let has_selection = plan.as_ref().is_some_and(|plan| !plan.selected.is_empty());

        let panel = RunPanel::new(t.cap_scan, lang, status)
            .primary_icon(Lucide::ScanSearch)
            .compact(true)
            .blocker(blocker)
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
            .child(self.algo_card(t, running, limit_result.err(), cx))
            .child(panel)
            .children(computing.then(|| note(Lucide::ScanSearch, t.cap_computing, Tone::Info, cx)))
            .children(self.results_block(t, plan.as_ref(), limit, cx))
    }
}
