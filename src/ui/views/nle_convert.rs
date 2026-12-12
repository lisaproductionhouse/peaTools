//! Màn hình NLE Convert — chuyển dữ liệu dự án giữa các phần mềm dựng phim.
//!
//! Bố cục dàn ngang để cả tab (kể cả thanh hành động ở mọi trạng thái) vừa khung hình thấp mà
//! không phải cuộn: mỗi thẻ chỉ một hàng điều khiển ngay cạnh tiêu đề, cấu hình xếp 2 hàng,
//! thanh hành động dùng chế độ gọn (`RunPanel::compact`).

use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{InputEvent, InputState, MaskPattern, NumberInput};
use gpui_kit::component::select::{Select, SelectEvent, SelectState};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{
    ActiveTheme, Disableable, IndexPath, Selectable, Sizable, h_flex, v_flex,
};
use gpui_kit::*;

use crate::domain::{COMMON_FPS, FrameFormat, JobRequest, NleFormat, NleRequest, parse_fps};
use crate::i18n::{self, Strings};
use crate::jobs::JobController;
use crate::services::Processor;
use crate::state::AppState;
use crate::ui::layout;
use crate::ui::widgets::{Card, PathPicker, RunPanel, pick_path};

type FormatItems = Vec<SharedString>;

pub struct NleConvertView {
    state: Entity<AppState>,
    job: Entity<JobController>,
    source_select: Entity<SelectState<FormatItems>>,
    target_select: Entity<SelectState<FormatItems>>,
    fps_input: Entity<InputState>,
    source: NleFormat,
    target: NleFormat,
    project_dir: Option<PathBuf>,
    frame_format: FrameFormat,
    relink_video: bool,
    _subscriptions: Vec<Subscription>,
}

impl NleConvertView {
    pub fn new(
        state: Entity<AppState>,
        processor: Arc<dyn Processor>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let source = NleFormat::CapCut;
        let target = NleFormat::Fcp7Premiere;
        let labels: FormatItems = NleFormat::ALL
            .iter()
            .map(|format| SharedString::from(format.label()))
            .collect();

        let job = cx.new(|_| JobController::new(processor));
        let source_select = cx.new(|cx| {
            SelectState::new(
                labels.clone(),
                Some(IndexPath::default().row(source.index())),
                window,
                cx,
            )
        });
        let target_select = cx.new(|cx| {
            SelectState::new(
                labels,
                Some(IndexPath::default().row(target.index())),
                window,
                cx,
            )
        });
        let fps_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value("30")
                .placeholder("30")
                .mask_pattern(MaskPattern::Number {
                    separator: None,
                    fraction: Some(3),
                })
                .min(1.0)
                .max(240.0)
        });

        let subscriptions = vec![
            cx.observe(&state, |_, _, cx| cx.notify()),
            cx.observe(&job, |_, _, cx| cx.notify()),
            cx.subscribe_in(
                &source_select,
                window,
                |this, _, event: &SelectEvent<FormatItems>, _window, cx| {
                    if let SelectEvent::Confirm(Some(label)) = event
                        && let Some(format) = format_from_label(label)
                    {
                        this.source = format;
                        cx.notify();
                    }
                },
            ),
            cx.subscribe_in(
                &target_select,
                window,
                |this, _, event: &SelectEvent<FormatItems>, _window, cx| {
                    if let SelectEvent::Confirm(Some(label)) = event
                        && let Some(format) = format_from_label(label)
                    {
                        this.target = format;
                        cx.notify();
                    }
                },
            ),
            cx.subscribe(&fps_input, |_, _, _: &InputEvent, cx| cx.notify()),
        ];

        Self {
            state,
            job,
            source_select,
            target_select,
            fps_input,
            source,
            target,
            project_dir: None,
            frame_format: FrameFormat::default(),
            relink_video: true,
            _subscriptions: subscriptions,
        }
    }

    // ── Hành động ────────────────────────────────────────────────────────

    fn swap_formats(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        std::mem::swap(&mut self.source, &mut self.target);
        let (source, target) = (self.source, self.target);
        self.source_select.update(cx, |select, cx| {
            select.set_selected_index(Some(IndexPath::default().row(source.index())), window, cx);
        });
        self.target_select.update(cx, |select, cx| {
            select.set_selected_index(Some(IndexPath::default().row(target.index())), window, cx);
        });
        cx.notify();
    }

    fn pick_project(&mut self, cx: &mut Context<Self>) {
        let prompt = i18n::strings(self.state.read(cx).lang()).pick_folder_prompt;
        pick_path(true, prompt, cx, |this: &mut Self, path, cx| {
            this.project_dir = Some(path);
            cx.notify();
        });
    }

    fn set_fps(&mut self, text: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        self.fps_input
            .update(cx, |input, cx| input.set_value(text, window, cx));
    }

    fn run(&mut self, cx: &mut Context<Self>) {
        let Some(project_dir) = self.project_dir.clone() else {
            return;
        };
        let Some(fps) = parse_fps(&self.fps_input.read(cx).value()) else {
            return;
        };
        if self.source == self.target {
            return;
        }

        let request = JobRequest::NleConvert(NleRequest {
            source: self.source,
            target: self.target,
            project_dir,
            fps,
            frame_format: self.frame_format,
            relink_video: self.relink_video,
        });
        self.job.update(cx, |job, cx| job.start(request, cx));
    }

    /// Lý do chưa chạy được (`None` = sẵn sàng).
    fn blocker(&self, fps: Option<f64>, t: &'static Strings) -> Option<&'static str> {
        if self.source == self.target {
            Some(t.hint_same_format)
        } else if self.project_dir.is_none() {
            Some(t.hint_pick_project)
        } else if fps.is_none() {
            Some(t.nle_fps_invalid)
        } else {
            None
        }
    }

    // ── Các thẻ giao diện ────────────────────────────────────────────────

    /// "Nguồn → Đích": tiêu đề thẻ, hai ô chọn phần mềm và nút đổi chỗ nằm chung một hàng.
    fn formats_card(&self, t: &'static Strings, running: bool, cx: &Context<Self>) -> AnyElement {
        Card::new(t.nle_card_formats)
            .icon(Lucide::ArrowRight)
            .inline(
                h_flex()
                    .w_full()
                    .gap_1p5()
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Select::new(&self.source_select).w_full().disabled(running)),
                    )
                    .child(
                        Button::new("nle-swap")
                            .ghost()
                            .small()
                            .icon(Lucide::ArrowLeftRight)
                            .tooltip(t.nle_swap)
                            .disabled(running)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.swap_formats(window, cx);
                            })),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Select::new(&self.target_select).w_full().disabled(running)),
                    ),
            )
            .into_any_element()
    }

    /// Thư mục dự án: ô chọn nằm ngay trên hàng tiêu đề. Gợi ý "chọn thư mục nào" nằm trong chính
    /// ô (placeholder) nên tự biến mất khi đã chọn xong — không cần dòng ghi chú riêng.
    fn project_card(&self, t: &'static Strings, running: bool, cx: &Context<Self>) -> AnyElement {
        let guide = if self.source == NleFormat::CapCut {
            t.nle_hint_capcut
        } else {
            t.nle_hint_xml
        };

        Card::new(t.nle_card_project)
            .icon(Lucide::FolderOpen)
            .inline(
                PathPicker::new("nle-project", Lucide::Folder, self.project_dir.clone())
                    .placeholder(guide)
                    .browse_label(t.btn_browse)
                    .clear_tooltip(t.path_clear)
                    .disabled(running)
                    .on_pick(cx.listener(|this, _, _, cx| this.pick_project(cx)))
                    .on_clear(cx.listener(|this, _, _, cx| {
                        this.project_dir = None;
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    /// Cấu hình: hàng 1 là FPS (nhãn + ô nhập + giá trị hay dùng), hàng 2 là Frame format và
    /// Relink đặt cạnh nhau. Chỉ giữ thông báo FPS không hợp lệ, bỏ các dòng chú thích còn lại.
    fn config_card(
        &self,
        t: &'static Strings,
        running: bool,
        fps: Option<f64>,
        cx: &Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();

        // Project FPS: ô nhập số + các giá trị hay dùng.
        let chips = h_flex()
            .flex_wrap()
            .gap_1p5()
            .children(COMMON_FPS.iter().enumerate().map(|(index, &text)| {
                let selected = fps.is_some_and(|current| {
                    parse_fps(text).is_some_and(|value| (current - value).abs() < 1e-6)
                });
                Button::new(("fps-chip", index))
                    .outline()
                    .xsmall()
                    .selected(selected)
                    .label(text)
                    .disabled(running)
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.set_fps(text, window, cx)),
                    )
            }));
        let fps_row = h_flex()
            .w_full()
            .flex_wrap()
            .items_center()
            .gap_x_3()
            .gap_y_2()
            .child(row_field(
                t.nle_fps,
                div()
                    .w(px(128.))
                    .child(NumberInput::new(&self.fps_input).disabled(running)),
            ))
            .child(chips)
            .children(fps.is_none().then(|| {
                div()
                    .text_xs()
                    .text_color(theme.danger)
                    .child(t.nle_fps_invalid)
            }));

        // Định dạng Frame (NDF | DF) và Relink đường dẫn Video (bật / tắt) cùng một hàng.
        let options_row = h_flex()
            .w_full()
            .flex_wrap()
            .items_center()
            .gap_x_8()
            .gap_y_2()
            .child(row_field(
                t.nle_frame_format,
                h_flex().child(
                    TabBar::new("nle-frame-format")
                        .segmented()
                        .small()
                        .selected_index(self.frame_format.index())
                        .on_click(cx.listener(|this, index: &usize, _, cx| {
                            if let Some(&format) = FrameFormat::ALL.get(*index) {
                                this.frame_format = format;
                                cx.notify();
                            }
                        }))
                        .children(
                            FrameFormat::ALL
                                .iter()
                                .map(|format| Tab::new().label(format.label())),
                        ),
                ),
            ))
            .child(row_field(
                t.nle_relink,
                Switch::new("nle-relink")
                    .checked(self.relink_video)
                    .disabled(running)
                    .on_click(cx.listener(|this, checked: &bool, _, cx| {
                        this.relink_video = *checked;
                        cx.notify();
                    })),
            ));

        Card::new(t.nle_card_config)
            .icon(Lucide::SlidersHorizontal)
            .child(fps_row)
            .child(options_row)
            .into_any_element()
    }
}

fn format_from_label(label: &SharedString) -> Option<NleFormat> {
    NleFormat::ALL
        .into_iter()
        .find(|format| format.label() == label.as_ref())
}

/// Nhãn + điều khiển cùng một hàng (nhãn bên trái) để các cấu hình nằm cạnh nhau thay vì xếp dọc.
fn row_field(label: &'static str, control: impl IntoElement) -> Div {
    h_flex()
        .flex_none()
        .gap_2()
        .items_center()
        .child(
            div()
                .flex_none()
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .child(label),
        )
        .child(control)
}

impl Render for NleConvertView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.state.read(cx).lang();
        let t = i18n::strings(lang);
        let (running, status) = {
            let job = self.job.read(cx);
            (job.is_running(), job.status().clone())
        };
        let fps = parse_fps(&self.fps_input.read(cx).value());
        let blocker = self.blocker(fps, t);

        v_flex()
            .w_full()
            .gap(layout::SECTION_GAP)
            .child(self.formats_card(t, running, cx))
            .child(self.project_card(t, running, cx))
            .child(self.config_card(t, running, fps, cx))
            .child(
                RunPanel::new(t.nle_run, lang, status)
                    .compact(true)
                    .blocker(blocker)
                    .on_run(cx.listener(|this, _, _, cx| this.run(cx)))
                    .on_cancel(cx.listener(|this, _, _, cx| {
                        this.job.update(cx, |job, _| job.cancel());
                    }))
                    .on_reset(cx.listener(|this, _, _, cx| {
                        this.job.update(cx, |job, cx| job.reset(cx));
                    })),
            )
    }
}
