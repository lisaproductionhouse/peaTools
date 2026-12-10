//! Khối thực thi ở cuối mỗi màn hình. Hàng chính: trạng thái nghỉ (gợi ý còn thiếu / sẵn sàng)
//! bên trái, nút chính (+ các nút phụ) bên phải. Khi đang chạy / xong / lỗi / huỷ thì hiện thêm
//! khối trạng thái bên dưới (thanh tiến độ / kết quả / lỗi / đã huỷ).
//!
//! Chi phí không hiện ở đây — badge chi phí chỉ nằm ở tiêu đề màn hình (`screen_view`).

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::progress::Progress;
use gpui_kit::component::{ActiveTheme, Disableable, Icon, Sizable, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::domain::{JobKind, JobProgress, JobReport, Lang};
use crate::i18n::{self, Strings, fill, format_duration};
use crate::jobs::JobStatus;

use super::{ClickHandler, Tone};

/// Kiểu của nút phụ cạnh nút chính.
#[derive(Clone, Copy)]
pub enum ActionStyle {
    Secondary,
    Danger,
}

/// Nút phụ (vd. `SAO CHÉP`, `XÓA VĨNH VIỄN`).
pub struct RunAction {
    id: &'static str,
    label: SharedString,
    icon: Lucide,
    style: ActionStyle,
    enabled: bool,
    on_click: ClickHandler,
}

impl RunAction {
    pub fn new(
        id: &'static str,
        label: impl Into<SharedString>,
        icon: Lucide,
        style: ActionStyle,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id,
            label: label.into(),
            icon,
            style,
            enabled: true,
            on_click: Box::new(on_click),
        }
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
}

#[derive(IntoElement)]
pub struct RunPanel {
    label: SharedString,
    primary_icon: Lucide,
    lang: Lang,
    status: JobStatus,
    hint: Option<SharedString>,
    can_run: bool,
    on_run: Option<ClickHandler>,
    on_cancel: Option<ClickHandler>,
    on_reset: Option<ClickHandler>,
    actions: Vec<RunAction>,
}

impl RunPanel {
    pub fn new(label: impl Into<SharedString>, lang: Lang, status: JobStatus) -> Self {
        Self {
            label: label.into(),
            primary_icon: Lucide::Play,
            lang,
            status,
            hint: None,
            can_run: true,
            on_run: None,
            on_cancel: None,
            on_reset: None,
            actions: Vec::new(),
        }
    }

    pub fn primary_icon(mut self, icon: Lucide) -> Self {
        self.primary_icon = icon;
        self
    }

    /// Lý do chưa chạy được: vừa khoá nút chính vừa hiện gợi ý (`None` = sẵn sàng).
    pub fn blocker(mut self, reason: Option<&'static str>) -> Self {
        self.hint = reason.map(SharedString::from);
        self.can_run = reason.is_none();
        self
    }

    /// Chỉ đổi dòng gợi ý khi nghỉ (không đổi trạng thái nút).
    pub fn hint(mut self, hint: Option<&'static str>) -> Self {
        self.hint = hint.map(SharedString::from);
        self
    }

    /// Thêm nút phụ, xếp sau nút chính.
    pub fn action(mut self, action: RunAction) -> Self {
        self.actions.push(action);
        self
    }

    pub fn on_run(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_run = Some(Box::new(handler));
        self
    }

    pub fn on_cancel(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_cancel = Some(Box::new(handler));
        self
    }

    pub fn on_reset(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_reset = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for RunPanel {
    fn render(mut self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = i18n::strings(self.lang);
        let theme = cx.theme();
        let running = matches!(self.status, JobStatus::Running(_));
        let can_run = self.can_run && !running;
        let on_run = self.on_run.take();
        let on_cancel = self.on_cancel.take();
        let on_reset = self.on_reset.take();

        let extras: Vec<Button> = std::mem::take(&mut self.actions)
            .into_iter()
            .map(|action| {
                let on_click = action.on_click;
                let button = Button::new(action.id)
                    .large()
                    .icon(action.icon)
                    .label(action.label)
                    .disabled(!action.enabled || running)
                    .on_click(move |event, window, cx| on_click(event, window, cx));
                match action.style {
                    ActionStyle::Secondary => button.outline(),
                    ActionStyle::Danger => button.danger(),
                }
            })
            .collect();

        // Trạng thái nghỉ (lý do còn thiếu / "Sẵn sàng") nằm ngay trong hàng nút để cả thanh chỉ
        // cao một hàng. Đang chạy / xong / lỗi / huỷ cần nhiều chỗ hơn nên vẫn hiện thành khối
        // riêng bên dưới.
        let idle_status =
            matches!(self.status, JobStatus::Idle).then(|| idle_hint(self.hint.as_ref(), t, cx));
        let status_area = match &self.status {
            JobStatus::Idle => None,
            JobStatus::Running(progress) => Some(running_block(progress, t, on_cancel, cx)),
            JobStatus::Done(report) => Some(done_block(report, t, on_reset, cx)),
            JobStatus::Failed(message) => Some(failed_block(message.clone(), t, on_reset, cx)),
            JobStatus::Cancelled => Some(cancelled_block(t, on_reset, cx)),
        };

        let action_row = h_flex()
            .w_full()
            .gap_3()
            .items_center()
            .child(div().flex_1().min_w_0().children(idle_status))
            .child(
                h_flex()
                    .flex_wrap()
                    .justify_end()
                    .gap_2()
                    .items_center()
                    .child(
                        Button::new("run")
                            .primary()
                            .large()
                            .icon(self.primary_icon)
                            .label(self.label.clone())
                            .disabled(!can_run)
                            .loading(running)
                            .on_click(move |event, window, cx| {
                                if let Some(handler) = &on_run {
                                    handler(event, window, cx);
                                }
                            }),
                    )
                    .children(extras),
            );

        v_flex()
            .w_full()
            .gap_3()
            .px_4()
            .py_3()
            .rounded(theme.radius_lg)
            .border_1()
            .border_color(theme.primary.opacity(0.3))
            .bg(theme.primary.opacity(0.06))
            .child(action_row)
            .children(status_area)
    }
}

/// Trạng thái khi chưa chạy (bên trái hàng nút): lý do còn thiếu hoặc "Sẵn sàng".
fn idle_hint(hint: Option<&SharedString>, t: &'static Strings, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let (icon, color, text) = match hint {
        Some(reason) => (Lucide::Info, theme.muted_foreground, reason.clone()),
        None => (
            Lucide::CircleCheck,
            theme.success,
            SharedString::from(t.run_ready),
        ),
    };

    h_flex()
        .gap_2()
        .items_center()
        .text_sm()
        .text_color(color)
        .child(Icon::new(icon).small())
        .child(text)
        .into_any_element()
}

fn running_block(
    progress: &JobProgress,
    t: &'static Strings,
    on_cancel: Option<ClickHandler>,
    cx: &App,
) -> AnyElement {
    let muted = cx.theme().muted_foreground;

    v_flex()
        .w_full()
        .gap_2()
        .child(
            h_flex()
                .w_full()
                .gap_3()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .child(t.run_running),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(muted)
                        .child(format!("{}/{}", progress.done, progress.total)),
                ),
        )
        .child(Progress::new("run-progress").value(progress.percent()))
        .child(
            h_flex()
                .w_full()
                .gap_3()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_xs()
                        .text_color(muted)
                        .child(progress.message.clone()),
                )
                .child(
                    Button::new("run-cancel")
                        .outline()
                        .small()
                        .icon(Lucide::Square)
                        .label(t.cancel)
                        .on_click(move |event, window, cx| {
                            if let Some(handler) = &on_cancel {
                                handler(event, window, cx);
                            }
                        }),
                ),
        )
        .into_any_element()
}

fn done_block(
    report: &JobReport,
    t: &'static Strings,
    on_reset: Option<ClickHandler>,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let color = Tone::Success.color(cx);
    let headline = match report.kind {
        JobKind::NleConvert => t.done_nle,
        JobKind::PresetConvert => t.done_preset_convert,
        JobKind::PresetAdjust => t.done_preset_adjust,
        JobKind::C1XmpMix => t.done_mix,
        JobKind::ListFiles => t.done_list,
        JobKind::Transfer => t.done_transfer,
        JobKind::ScanJunk => t.done_scan_junk,
        JobKind::CleanMove => t.done_clean_move,
        JobKind::CleanDelete => t.done_clean_delete,
        JobKind::ScanCapacity => t.done_scan_capacity,
    };
    let items = |n: u32| fill(t.report_items, &[("n", n.to_string())]);

    let mut rows = vec![key_value(t.report_processed, items(report.processed), cx)];
    if report.skipped > 0 {
        rows.push(key_value(t.report_skipped, items(report.skipped), cx));
    }
    if let Some(dir) = &report.output_dir {
        rows.push(key_value(t.report_output, dir.display().to_string(), cx));
    }
    if let Some(dir) = &report.backup_dir {
        let label = if report.kind == JobKind::CleanMove {
            t.report_moved_to
        } else {
            t.report_backup
        };
        rows.push(key_value(label, dir.display().to_string(), cx));
    }
    rows.push(key_value(
        t.report_elapsed,
        format_duration(report.elapsed),
        cx,
    ));

    let open_dir = report.output_dir.clone();

    v_flex()
        .w_full()
        .gap_3()
        .p_4()
        .rounded(theme.radius)
        .border_1()
        .border_color(color.opacity(0.35))
        .bg(color.opacity(0.08))
        .child(
            h_flex()
                .gap_2()
                .items_center()
                .child(Icon::new(Lucide::CircleCheck).text_color(color))
                .child(div().font_weight(FontWeight::SEMIBOLD).child(headline)),
        )
        .child(v_flex().gap_1p5().children(rows))
        .child(
            h_flex()
                .w_full()
                .gap_2()
                .justify_end()
                .when_some(open_dir, |this, dir| {
                    this.child(
                        Button::new("run-open")
                            .outline()
                            .small()
                            .icon(Lucide::FolderOpen)
                            .label(t.run_open_folder)
                            .on_click(move |_, _, cx| cx.open_with_system(&dir)),
                    )
                })
                .child(dismiss_button(t, on_reset)),
        )
        .into_any_element()
}

fn failed_block(
    message: String,
    t: &'static Strings,
    on_reset: Option<ClickHandler>,
    cx: &App,
) -> AnyElement {
    result_box(
        Tone::Danger,
        Lucide::CircleX,
        t.run_failed,
        Some(message),
        t,
        on_reset,
        cx,
    )
}

fn cancelled_block(t: &'static Strings, on_reset: Option<ClickHandler>, cx: &App) -> AnyElement {
    result_box(
        Tone::Warning,
        Lucide::TriangleAlert,
        t.run_cancelled,
        None,
        t,
        on_reset,
        cx,
    )
}

fn result_box(
    tone: Tone,
    icon: Lucide,
    title: &'static str,
    detail: Option<String>,
    t: &'static Strings,
    on_reset: Option<ClickHandler>,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let color = tone.color(cx);

    v_flex()
        .w_full()
        .gap_3()
        .p_4()
        .rounded(theme.radius)
        .border_1()
        .border_color(color.opacity(0.35))
        .bg(color.opacity(0.08))
        .child(
            h_flex()
                .gap_2()
                .items_center()
                .child(Icon::new(icon).text_color(color))
                .child(div().font_weight(FontWeight::SEMIBOLD).child(title)),
        )
        .children(detail.map(|text| {
            div()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child(text)
        }))
        .child(
            h_flex()
                .w_full()
                .justify_end()
                .child(dismiss_button(t, on_reset)),
        )
        .into_any_element()
}

fn dismiss_button(t: &'static Strings, on_reset: Option<ClickHandler>) -> Button {
    Button::new("run-dismiss")
        .ghost()
        .small()
        .label(t.run_dismiss)
        .on_click(move |event, window, cx| {
            if let Some(handler) = &on_reset {
                handler(event, window, cx);
            }
        })
}

fn key_value(label: &'static str, value: String, cx: &App) -> AnyElement {
    h_flex()
        .w_full()
        .gap_3()
        .items_center()
        .justify_between()
        .text_sm()
        .child(
            div()
                .flex_none()
                .text_color(cx.theme().muted_foreground)
                .child(label),
        )
        .child(div().min_w_0().truncate().child(value))
        .into_any_element()
}
