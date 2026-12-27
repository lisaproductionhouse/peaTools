//! Màn hình NLE Convert — chuyển dữ liệu dự án giữa các phần mềm dựng phim.
//!
//! Bố cục dàn ngang để cả tab (kể cả thanh hành động ở mọi trạng thái) vừa khung hình thấp mà
//! không phải cuộn: mỗi thẻ chỉ một hàng điều khiển ngay cạnh tiêu đề, cấu hình xếp 2 hàng,
//! thanh hành động dùng chế độ gọn (`RunPanel::compact`).
//!
//! Nguồn CapCut chọn thư mục project, nguồn FCP7 chọn file XML. Bấm chạy thì chọn nơi lưu TRƯỚC (chưa trừ
//! phí); thiếu file media thì hỏi người dùng ngay trong lúc đọc project.

use std::path::PathBuf;
use std::sync::{Arc, mpsc};

use futures::StreamExt;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{InputEvent, InputState, MaskPattern, NumberInput};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::select::{Select, SelectEvent, SelectState};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{
    ActiveTheme, Disableable, IndexPath, Selectable, Sizable, WindowExt, h_flex, v_flex,
};
use gpui_kit::*;

use crate::domain::{
    COMMON_FPS, ConversionResult, FrameFormat, JobPayload, JobRequest, NleFormat, NleRequest,
    RelinkQuestion, RelinkSender, parse_fps,
};
use crate::i18n::{self, Strings, fill};
use crate::jobs::{JobController, JobStatus};
use crate::services::Processor;
use crate::state::AppState;
use crate::ui::layout;
use crate::ui::widgets::{Card, PathPicker, RunPanel, failure_list, pick_new_path, pick_path};

type FormatItems = Vec<SharedString>;

pub struct NleConvertView {
    state: Entity<AppState>,
    job: Entity<JobController>,
    source_select: Entity<SelectState<FormatItems>>,
    target_select: Entity<SelectState<FormatItems>>,
    fps_input: Entity<InputState>,
    source: NleFormat,
    target: NleFormat,
    /// Thư mục project CapCut hoặc file XML, tuỳ nguồn.
    source_path: Option<PathBuf>,
    processor: Arc<dyn Processor>,
    /// Lỗi / cảnh báo của lượt chạy gần nhất.
    result: ConversionResult,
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

        let job = cx.new(|_| JobController::new(processor.clone()));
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
            cx.observe(&job, |this, job, cx| {
                this.result = match job.read(cx).status() {
                    JobStatus::Done(report) => match &*report.payload {
                        JobPayload::Conversion(result) => result.clone(),
                        _ => ConversionResult::default(),
                    },
                    _ => ConversionResult::default(),
                };
                cx.notify();
            }),
            cx.subscribe_in(
                &source_select,
                window,
                |this, _, event: &SelectEvent<FormatItems>, _window, cx| {
                    if let SelectEvent::Confirm(Some(label)) = event
                        && let Some(format) = format_from_label(label)
                    {
                        this.set_source_format(format, cx);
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
            source_path: None,
            processor,
            result: ConversionResult::default(),
            frame_format: FrameFormat::default(),
            relink_video: true,
            _subscriptions: subscriptions,
        }
    }

    // ── Hành động ────────────────────────────────────────────────────────

    fn swap_formats(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (source, target) = (self.target, self.source);
        self.target = target;
        self.set_source_format(source, cx);
        self.source_select.update(cx, |select, cx| {
            select.set_selected_index(Some(IndexPath::default().row(source.index())), window, cx);
        });
        self.target_select.update(cx, |select, cx| {
            select.set_selected_index(Some(IndexPath::default().row(target.index())), window, cx);
        });
        cx.notify();
    }

    /// Đổi định dạng nguồn thì đường dẫn đã chọn không còn đúng loại (thư mục / file).
    fn set_source_format(&mut self, source: NleFormat, cx: &mut Context<Self>) {
        if self.source != source {
            self.source = source;
            self.source_path = None;
            self.result = ConversionResult::default();
        }
        cx.notify();
    }

    fn pick_source(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let t = i18n::strings(self.state.read(cx).lang());
        let folder = self.source == NleFormat::CapCut;
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: !folder,
            directories: folder,
            multiple: false,
            prompt: Some(t.pick_folder_prompt.into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = receiver.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            this.update_in(cx, |this, window, cx| {
                this.set_source_path(path, window, cx)
            })
            .ok();
        })
        .detach();
    }

    /// Chọn xong project CapCut thì điền sẵn FPS và NDF/DF đọc từ project (như bản cũ).
    fn set_source_path(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if self.source == NleFormat::CapCut
            && let Some((fps, frame_format)) = self.processor.nle_autofill(&path)
        {
            self.fps_input
                .update(cx, |input, cx| input.set_value(fps, window, cx));
            self.frame_format = frame_format;
        }
        self.source_path = Some(path);
        self.result = ConversionResult::default();
        cx.notify();
    }

    fn set_fps(&mut self, text: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        self.fps_input
            .update(cx, |input, cx| input.set_value(text, window, cx));
    }

    /// Chọn nơi lưu rồi mới chạy, để không trừ phí khi người dùng huỷ.
    fn run(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(source_path) = self.source_path.clone() else {
            return;
        };
        let fps = self.fps_input.read(cx).value().trim().replace(',', ".");
        if parse_fps(&fps).is_none() || self.source == self.target {
            return;
        }
        let ask = (self.relink_video && self.source == NleFormat::CapCut)
            .then(|| self.listen_relink(window, cx));
        let request = NleRequest {
            source: self.source,
            target: self.target,
            source_path: source_path.clone(),
            output: PathBuf::new(),
            fps,
            frame_format: self.frame_format,
            relink_video: self.relink_video,
            ask,
        };
        match self.source {
            NleFormat::CapCut => {
                let (folder, name) = self.processor.nle_suggest_xml(&source_path);
                pick_new_path(&folder, &name, cx, move |this: &mut Self, output, cx| {
                    this.start(NleRequest { output, ..request }, cx)
                });
            }
            NleFormat::Fcp7Premiere => {
                let prompt = i18n::strings(self.state.read(cx).lang()).nle_pick_output_dir;
                pick_path(true, prompt, cx, move |this: &mut Self, output, cx| {
                    this.start(NleRequest { output, ..request }, cx)
                });
            }
        }
    }

    fn start(&mut self, request: NleRequest, cx: &mut Context<Self>) {
        self.result = ConversionResult::default();
        self.job
            .update(cx, |job, cx| job.start(JobRequest::NleConvert(request), cx));
    }

    /// Kênh nhận câu hỏi "file này ở đâu?" từ luồng xử lý.
    fn listen_relink(&mut self, window: &mut Window, cx: &mut Context<Self>) -> RelinkSender {
        let (sender, mut questions) = futures::channel::mpsc::unbounded::<RelinkQuestion>();
        cx.spawn_in(window, async move |this, cx| {
            while let Some(question) = questions.next().await {
                if this
                    .update_in(cx, |this, window, cx| this.ask_relink(question, window, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        sender
    }

    /// Báo file bị thiếu rồi mở hộp chọn file; bỏ qua thì luồng xử lý dùng đường dẫn cũ.
    fn ask_relink(
        &mut self,
        question: RelinkQuestion,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let t = i18n::strings(self.state.read(cx).lang());
        let RelinkQuestion {
            file_name,
            original,
            reply,
        } = question;
        let title = format!("{}: {file_name}", t.nle_relink_title);
        let body = fill(t.nle_relink_original, &[("path", original)]);
        window.open_alert_dialog(cx, move |alert, _window, _cx| {
            let pick = reply.clone();
            let skip = reply.clone();
            alert
                .title(title.clone())
                .description(body.clone())
                .confirm()
                .ok_text(t.nle_relink_pick)
                .cancel_text(t.nle_relink_skip)
                .on_ok(move |_, _window, cx| {
                    ask_file(pick.clone(), t.nle_relink_pick, cx);
                    true
                })
                .on_cancel(move |_, _window, _cx| {
                    skip.send(None).ok();
                    true
                })
        });
    }

    /// Lưu lại kết quả đã trả phí mà chưa ghi được.
    fn save_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(project) = self.result.unsaved_project.clone() else {
            return;
        };
        let t = i18n::strings(self.state.read(cx).lang());
        let note = match self.processor.save_project(&project) {
            Ok(path) => {
                self.result.unsaved_project = None;
                self.result.failures.clear();
                Notification::success(fill(
                    t.nle_saved_to,
                    &[("path", path.display().to_string())],
                ))
            }
            Err(e) => Notification::error(fill(t.nle_save_failed, &[("e", e)])),
        };
        window.push_notification(note, cx);
        cx.notify();
    }

    fn blocker(&self, fps: Option<f64>, t: &'static Strings) -> Option<&'static str> {
        if self.source == self.target {
            Some(t.hint_same_format)
        } else if self.source_path.is_none() {
            Some(match self.source {
                NleFormat::CapCut => t.hint_pick_project,
                NleFormat::Fcp7Premiere => t.hint_pick_xml,
            })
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
        let (title, guide, icon) = match self.source {
            NleFormat::CapCut => (t.nle_card_project, t.nle_hint_capcut, Lucide::Folder),
            NleFormat::Fcp7Premiere => (t.nle_card_xml, t.nle_hint_xml, Lucide::FileText),
        };
        Card::new(title)
            .icon(Lucide::FolderOpen)
            .inline(
                PathPicker::new("nle-project", icon, self.source_path.clone())
                    .placeholder(guide)
                    .browse_label(t.btn_browse)
                    .clear_tooltip(t.path_clear)
                    .disabled(running)
                    .on_pick(cx.listener(|this, _, window, cx| this.pick_source(window, cx)))
                    .on_clear(cx.listener(|this, _, _, cx| {
                        this.source_path = None;
                        this.result = ConversionResult::default();
                        cx.notify();
                    })),
            )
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
        let save_again = self.result.unsaved_project.is_some().then(|| {
            Button::new("nle-save-again")
                .primary()
                .small()
                .icon(Lucide::Save)
                .label(t.conv_save_again)
                .on_click(cx.listener(|this, _, window, cx| this.save_again(window, cx)))
                .into_any_element()
        });
        let failures = failure_list(
            "nle-failures",
            t.conv_unsaved_note,
            &self.result.failures,
            save_again,
            cx,
        );
        let warnings = failure_list(
            "nle-warnings",
            t.nle_warnings_title,
            &self.result.warnings,
            None,
            cx,
        );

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
                    .on_run(cx.listener(|this, _, window, cx| this.run(window, cx)))
                    .on_cancel(cx.listener(|this, _, _, cx| {
                        this.job.update(cx, |job, _| job.cancel());
                    }))
                    .on_reset(cx.listener(|this, _, _, cx| {
                        this.job.update(cx, |job, cx| job.reset(cx));
                    })),
            )
            .children(failures)
            .children(warnings)
    }
}

/// Hộp chọn file cho một media bị thiếu, gửi câu trả lời về luồng xử lý.
fn ask_file(reply: mpsc::Sender<Option<PathBuf>>, prompt: &'static str, cx: &mut App) {
    let receiver = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: false,
        multiple: false,
        prompt: Some(prompt.into()),
    });
    cx.spawn(async move |_| {
        let picked = match receiver.await {
            Ok(Ok(Some(paths))) => paths.into_iter().next(),
            _ => None,
        };
        reply.send(picked).ok();
    })
    .detach();
}
