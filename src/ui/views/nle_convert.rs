//! Màn hình NLE Convert — chuyển dữ liệu dự án giữa các phần mềm dựng phim.

use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::Button;
use gpui_kit::component::input::{InputEvent, InputState, MaskPattern, NumberInput};
use gpui_kit::component::select::{Select, SelectEvent, SelectState};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{
    ActiveTheme, Disableable, IndexPath, Selectable, Sizable, h_flex, v_flex,
};
use gpui_kit::*;

use crate::domain::{
    COMMON_FPS, FrameFormat, JobRequest, NleFormat, NleRequest, Screen, parse_fps,
};
use crate::i18n::{self, Strings};
use crate::jobs::JobController;
use crate::services::Processor;
use crate::state::AppState;
use crate::ui::widgets::{Card, PathPicker, RunPanel, Tone, field, hint, note, pick_path};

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

    fn formats_card(&self, t: &'static Strings, running: bool, cx: &Context<Self>) -> AnyElement {
        Card::new(t.nle_card_formats)
            .icon(Lucide::ArrowLeftRight)
            .description(t.nle_card_formats_desc)
            .child(
                h_flex()
                    .w_full()
                    .gap_3()
                    .items_end()
                    .child(div().flex_1().min_w_0().child(field(
                        t.nle_source,
                        Select::new(&self.source_select).w_full().disabled(running),
                    )))
                    .child(
                        Button::new("nle-swap")
                            .outline()
                            .icon(Lucide::ArrowLeftRight)
                            .tooltip(t.nle_swap)
                            .disabled(running)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.swap_formats(window, cx);
                            })),
                    )
                    .child(div().flex_1().min_w_0().child(field(
                        t.nle_target,
                        Select::new(&self.target_select).w_full().disabled(running),
                    ))),
            )
            .into_any_element()
    }

    fn project_card(&self, t: &'static Strings, running: bool, cx: &Context<Self>) -> AnyElement {
        let guide = if self.source == NleFormat::CapCut {
            t.nle_hint_capcut
        } else {
            t.nle_hint_xml
        };

        Card::new(t.nle_card_project)
            .icon(Lucide::FolderOpen)
            .child(
                PathPicker::new("nle-project", Lucide::Folder, self.project_dir.clone())
                    .placeholder(t.nle_project_placeholder)
                    .browse_label(t.btn_browse)
                    .clear_tooltip(t.path_clear)
                    .disabled(running)
                    .on_pick(cx.listener(|this, _, _, cx| this.pick_project(cx)))
                    .on_clear(cx.listener(|this, _, _, cx| {
                        this.project_dir = None;
                        cx.notify();
                    })),
            )
            .child(note(Lucide::Info, guide, Tone::Info, cx))
            .into_any_element()
    }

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
        let fps_note = if fps.is_none() {
            div()
                .text_xs()
                .text_color(theme.danger)
                .child(t.nle_fps_invalid)
        } else {
            hint(t.nle_fps_hint, cx)
        };
        let fps_block = field(
            t.nle_fps,
            v_flex()
                .gap_2()
                .child(
                    div()
                        .w(px(200.))
                        .child(NumberInput::new(&self.fps_input).disabled(running)),
                )
                .child(chips)
                .child(fps_note),
        )
        .w(px(340.));

        // Định dạng Frame: NDF | DF.
        let frame_block = field(
            t.nle_frame_format,
            v_flex()
                .gap_2()
                .child(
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
                )
                .child(hint(t.nle_frame_hint, cx)),
        )
        .w(px(240.));

        // Relink đường dẫn Video: bật / tắt.
        let relink_block = field(
            t.nle_relink,
            h_flex()
                .gap_3()
                .items_center()
                .child(
                    Switch::new("nle-relink")
                        .checked(self.relink_video)
                        .disabled(running)
                        .on_click(cx.listener(|this, checked: &bool, _, cx| {
                            this.relink_video = *checked;
                            cx.notify();
                        })),
                )
                .child(div().flex_1().min_w_0().child(hint(t.nle_relink_hint, cx))),
        )
        .flex_1()
        .min_w(px(260.));

        Card::new(t.nle_card_config)
            .icon(Lucide::SlidersHorizontal)
            .child(
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .items_start()
                    .gap_x_8()
                    .gap_y_5()
                    .child(fps_block)
                    .child(frame_block)
                    .child(relink_block),
            )
            .into_any_element()
    }
}

fn format_from_label(label: &SharedString) -> Option<NleFormat> {
    NleFormat::ALL
        .into_iter()
        .find(|format| format.label() == label.as_ref())
}

impl Render for NleConvertView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (lang, cost) = {
            let state = self.state.read(cx);
            (state.lang(), state.cost_of(Screen::NleConvert))
        };
        let t = i18n::strings(lang);
        let (running, status) = {
            let job = self.job.read(cx);
            (job.is_running(), job.status().clone())
        };
        let fps = parse_fps(&self.fps_input.read(cx).value());
        let blocker = self.blocker(fps, t);

        v_flex()
            .w_full()
            .gap_5()
            .child(self.formats_card(t, running, cx))
            .child(self.project_card(t, running, cx))
            .child(self.config_card(t, running, fps, cx))
            .child(
                RunPanel::new(t.nle_run, cost, lang, status)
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
