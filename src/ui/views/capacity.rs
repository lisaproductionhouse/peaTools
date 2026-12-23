//! Màn hình Dung lượng — chọn file/folder vừa hạn mức để copy sang USB/Drive.
//! Quét (`Processor`) và chọn (`domain::capacity`) đều dùng logic thật của bản cũ.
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
    JobRequest, SizedItem, parse_extensions, parse_gb, parse_limit, plan_capacity,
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
    kind: CapacityKind,
    types: Entity<InputState>,
    mode: CapacityMode,
    from: Entity<InputState>,
    limit: Entity<InputState>,
    used: Entity<InputState>,
    /// Danh sách mục đã quét (`JobPayload::Items`).
    items: Option<Arc<JobPayload>>,
    items_version: u64,
    cached_plan: Option<CachedPlan>,
    /// Đầu vào đang được tính ở luồng nền.
    pending_plan: Option<PlanKey>,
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
        let used = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("0")
                .mask_pattern(MaskPattern::Number {
                    separator: None,
                    fraction: Some(2),
                })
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
            kind: CapacityKind::default(),
            types,
            mode: CapacityMode::default(),
            from,
            limit,
            used,
            items: None,
            items_version: 0,
            cached_plan: None,
            pending_plan: None,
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

    /// Kết quả chọn cho hạn mức / chế độ / điều kiện "Từ" hiện tại. Tổ hợp với hạn mức lớn có thể
    /// mất cả giây nên tính ở luồng nền; trong lúc tính vẫn giữ kết quả trước của cùng lần quét.
    fn plan(
        &mut self,
        limit: Option<u64>,
        from: &str,
        cx: &mut Context<Self>,
    ) -> Option<CapacityPlan> {
        let limit = limit?;
        let items = self.items.clone()?;

        let key: PlanKey = (self.mode, limit, from.to_owned(), self.items_version);
        let fresh = self
            .cached_plan
            .as_ref()
            .is_some_and(|cached| cached.key == key);
        if !fresh && self.pending_plan.as_ref() != Some(&key) {
            self.pending_plan = Some(key.clone());
            cx.spawn(async move |this, cx| {
                let (key, plan) = cx
                    .background_spawn(async move {
                        let plan = match &*items {
                            JobPayload::Items(items) => plan_capacity(items, key.0, key.1, &key.2),
                            _ => CapacityPlan::default(),
                        };
                        (key, plan)
                    })
                    .await;
                this.update(cx, |this, cx| {
                    if this.pending_plan.as_ref() == Some(&key) {
                        this.pending_plan = None;
                        this.cached_plan = Some(CachedPlan { key, plan });
                        cx.notify();
                    }
                })
                .ok();
            })
            .detach();
        }
        self.cached_plan
            .as_ref()
            .filter(|cached| cached.key.3 == self.items_version)
            .map(|cached| cached.plan.clone())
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

    /// Đổi loại quét. Ô đuôi đang trống hoặc đang là mặc định của loại cũ thì đổi sang mặc định của
    /// loại mới (thấy ngay các đuôi sẽ quét, không cần dòng gợi ý); đuôi tự nhập được giữ nguyên.
    fn set_kind(&mut self, kind: CapacityKind, window: &mut Window, cx: &mut Context<Self>) {
        let previous = self.kind;
        self.kind = kind;

        let defaults = kind.default_extensions();
        if !defaults.is_empty() {
            let current = self.types.read(cx).value();
            let untouched = current.trim().is_empty()
                || &*current == previous.default_extensions().join(", ").as_str();
            if untouched {
                let text = defaults.join(", ");
                self.types
                    .update(cx, |input, cx| input.set_value(text, window, cx));
            }
        }
        self.invalidate(cx);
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
            limit_text: self.limit.read(cx).value().to_string(),
            limit_bytes: self.effective_limit(cx),
            sequential: self.mode == CapacityMode::Sequential,
            start: match self.mode {
                CapacityMode::Sequential => self.from.read(cx).value().trim().to_owned(),
                CapacityMode::Combination => String::new(),
            },
        });
        self.job.update(cx, |job, cx| job.start(request, cx));
    }

    /// Hạn mức sau khi trừ phần đã dùng.
    fn effective_limit(&self, cx: &App) -> Option<u64> {
        parse_limit(&self.limit.read(cx).value(), &self.used.read(cx).value())
    }

    /// Nhờ Explorer chọn sẵn các mục trong tổ hợp để kéo-thả / copy sang USB.
    fn select_in_explorer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let limit = self.effective_limit(cx);
        let from = self.from.read(cx).value().to_string();
        let Some(plan) = self.plan(limit, &from, cx) else {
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
        let processor = self.processor.clone();
        let count = paths.len();
        // Như bản cũ: thu nhỏ cửa sổ để thấy ngay Explorer.
        window.minimize_window();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async move { processor.reveal_in_explorer(&paths) })
                .await;
            this.update_in(cx, |_, window, cx| {
                let notification = match result {
                    Ok(()) => Notification::success(fill(
                        t.cap_explorer_done,
                        &[("n", count.to_string())],
                    )),
                    Err(error) => {
                        window.activate_window();
                        Notification::error(fill(
                            t.cap_explorer_failed,
                            &[("e", error.to_string())],
                        ))
                    }
                };
                window.push_notification(notification, cx);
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

    /// Loại quét: icon, công tắc Thư mục / Video / Ảnh và ô đuôi file chung một hàng (ô đuôi mờ đi
    /// và khoá khi quét thư mục vì không dùng đuôi).
    fn scan_card(&self, t: &'static Strings, running: bool, cx: &Context<Self>) -> AnyElement {
        let uses_types = self.kind != CapacityKind::Folder;

        Card::with_lead(
            h_flex().child(
                TabBar::new("cap-kind")
                    .segmented()
                    .small()
                    .selected_index(self.kind.index())
                    .on_click(cx.listener(|this, index: &usize, window, cx| {
                        if let Some(&kind) = CapacityKind::ALL.get(*index) {
                            this.set_kind(kind, window, cx);
                        }
                    }))
                    .child(Tab::new().icon(Lucide::Folder).label(t.cap_kind_folder))
                    .child(Tab::new().icon(Lucide::Film).label(t.cap_kind_video))
                    .child(Tab::new().icon(Lucide::Image).label(t.cap_kind_photo)),
            ),
        )
        .icon(Lucide::ScanSearch)
        .inline(
            div()
                .w_full()
                .when(!uses_types, |this| this.opacity(0.5))
                .child(Input::new(&self.types).disabled(running || !uses_types)),
        )
        .into_any_element()
    }

    /// Thuật toán: hàng 1 là công tắc Lần lượt / Tổ hợp kèm ô "Bắt đầu từ" (chỉ Lần lượt dùng; Tổ
    /// hợp thì thay bằng một dòng mô tả), hàng 2 là giới hạn GB cùng các mức chọn nhanh.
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
                    .w(px(128.))
                    .child(NumberInput::new(&self.limit).disabled(running)),
            )
            .child(chips)
            .children((!limit_valid).then(|| {
                div()
                    .text_xs()
                    .text_color(theme.danger)
                    .child(t.cap_limit_invalid)
            }));

        let used_field = h_flex()
            .flex_none()
            .gap_2()
            .items_center()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .child(t.cap_used),
            )
            .child(
                div()
                    .w(px(80.))
                    .child(Input::new(&self.used).disabled(running)),
            );
        let first_row = h_flex()
            .w_full()
            .gap_3()
            .items_center()
            .child(div().flex_1().min_w_0().child(mode_detail))
            .child(used_field);

        Card::with_lead(mode_switch)
            .icon(Lucide::SlidersHorizontal)
            .inline(first_row)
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

        let limit = self.effective_limit(cx);
        let from = self.from.read(cx).value().to_string();
        let plan = self.plan(limit, &from, cx);
        let has_selection = plan.as_ref().is_some_and(|plan| !plan.selected.is_empty());

        let panel = RunPanel::new(t.cap_scan, lang, status)
            .primary_icon(Lucide::ScanSearch)
            .compact(true)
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
            .children(self.results_block(t, plan.as_ref(), limit, cx))
    }
}
