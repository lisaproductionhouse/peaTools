//! Màn hình Preset — chuyển đổi preset hoặc chỉnh bù trừ thông số hàng loạt.
//!
//! Bố cục dàn ngang để vừa khung 960×640 mà không phải cuộn: chế độ và thư mục nguồn mỗi thẻ một
//! hàng, 6 thông số bù trừ xếp lưới 2 cột, thanh hành động ở chế độ gọn (`RunPanel::compact`).

use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;

use crate::domain::{JobPayload, JobRequest, PresetMode, PresetRequest};
use crate::i18n::{self, Strings};
use crate::jobs::{JobController, JobStatus};
use crate::services::Processor;
use crate::state::AppState;
use crate::ui::layout;
use crate::ui::widgets::{Card, ParamTable, PathPicker, RunPanel, hint, log_table, pick_path};

pub struct PresetView {
    state: Entity<AppState>,
    job: Entity<JobController>,
    table: Entity<ParamTable>,
    mode: PresetMode,
    source_dir: Option<PathBuf>,
    _subscriptions: Vec<Subscription>,
}

impl PresetView {
    pub(crate) fn mode(&self) -> PresetMode {
        self.mode
    }

    pub fn new(
        state: Entity<AppState>,
        processor: Arc<dyn Processor>,
        cx: &mut Context<Self>,
    ) -> Self {
        let job = cx.new(|_| JobController::new(processor));
        let table = cx.new(|cx| ParamTable::new(state.clone(), cx).columns(2));

        let subscriptions = vec![
            cx.observe(&state, |_, _, cx| cx.notify()),
            cx.observe(&table, |_, _, cx| cx.notify()),
            // Đang chạy thì khoá luôn bảng thông số.
            cx.observe(&job, |this, job, cx| {
                let running = job.read(cx).is_running();
                this.table
                    .update(cx, |table, cx| table.set_disabled(running, cx));
                cx.notify();
            }),
        ];

        Self {
            state,
            job,
            table,
            mode: PresetMode::default(),
            source_dir: None,
            _subscriptions: subscriptions,
        }
    }

    // ── Hành động ────────────────────────────────────────────────────────

    fn set_mode(&mut self, mode: PresetMode, cx: &mut Context<Self>) {
        self.mode = mode;
        // C1→C1 tự khoá WB, LR→LR tự khoá Brightness.
        self.table
            .update(cx, |table, cx| table.set_locked(mode.locked_param(), cx));
        cx.notify();
    }

    fn pick_source(&mut self, cx: &mut Context<Self>) {
        let prompt = i18n::strings(self.state.read(cx).lang()).pick_folder_prompt;
        pick_path(true, prompt, cx, |this: &mut Self, path, cx| {
            this.source_dir = Some(path);
            cx.notify();
        });
    }

    /// Nhật ký từng file của lần chạy vừa xong.
    fn log_block(&self, t: &'static Strings, cx: &App) -> Option<AnyElement> {
        let JobStatus::Done(report) = self.job.read(cx).status() else {
            return None;
        };
        match &*report.payload {
            JobPayload::Log(entries) if !entries.is_empty() => {
                Some(log_table("preset-log", px(72.), entries, t, cx))
            }
            _ => None,
        }
    }

    fn run(&mut self, cx: &mut Context<Self>) {
        let Some(source_dir) = self.source_dir.clone() else {
            return;
        };
        let offsets = if self.mode.has_offsets() {
            self.table.read(cx).active()
        } else {
            Vec::new()
        };
        if self.mode.has_offsets() && offsets.is_empty() {
            return;
        }

        let request = JobRequest::Preset(PresetRequest {
            mode: self.mode,
            source_dir,
            offsets,
        });
        self.job.update(cx, |job, cx| job.start(request, cx));
    }

    /// Lý do chưa chạy được (`None` = sẵn sàng).
    fn blocker(&self, t: &'static Strings, cx: &App) -> Option<&'static str> {
        if self.source_dir.is_none() {
            Some(t.hint_pick_source)
        } else if self.mode.has_offsets() && self.table.read(cx).active().is_empty() {
            Some(t.hint_enable_param)
        } else {
            None
        }
    }

    // ── Các thẻ giao diện ────────────────────────────────────────────────

    /// Chế độ xử lý: tiêu đề thẻ và ba tab chung một hàng.
    fn mode_card(&self, t: &'static Strings, cx: &Context<Self>) -> AnyElement {
        Card::new(t.preset_card_mode)
            .icon(Lucide::Layers)
            .inline(
                h_flex().child(
                    TabBar::new("preset-mode")
                        .segmented()
                        .selected_index(self.mode.index())
                        .on_click(cx.listener(|this, index: &usize, _, cx| {
                            if let Some(&mode) = PresetMode::ALL.get(*index) {
                                this.set_mode(mode, cx);
                            }
                        }))
                        .children(
                            PresetMode::ALL
                                .iter()
                                .map(|mode| Tab::new().label(mode.label())),
                        ),
                ),
            )
            .into_any_element()
    }

    /// Thư mục nguồn: ô chọn nằm ngay trên hàng tiêu đề. Gợi ý "thư mục gì" theo chế độ nằm trong
    /// chính ô (placeholder) nên tự mất khi đã chọn — không cần dòng ghi chú riêng.
    fn source_card(&self, t: &'static Strings, running: bool, cx: &Context<Self>) -> AnyElement {
        let guide = match self.mode {
            PresetMode::LrToC1 => t.preset_source_lr_c1,
            PresetMode::C1ToC1 => t.preset_source_c1_c1,
            PresetMode::LrToLr => t.preset_source_lr_lr,
        };

        Card::new(t.preset_card_source)
            .icon(Lucide::FolderOpen)
            .inline(
                PathPicker::new("preset-source", Lucide::Folder, self.source_dir.clone())
                    .placeholder(guide)
                    .browse_label(t.btn_browse)
                    .clear_tooltip(t.path_clear)
                    .disabled(running)
                    .on_pick(cx.listener(|this, _, _, cx| this.pick_source(cx)))
                    .on_clear(cx.listener(|this, _, _, cx| {
                        this.source_dir = None;
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    /// Thông số bù trừ: bảng xếp lưới 2 cột; mẹo giữ Shift nằm ở phần phụ của hàng tiêu đề.
    fn offsets_card(&self, t: &'static Strings, cx: &App) -> AnyElement {
        Card::new(t.preset_card_offsets)
            .icon(Lucide::SlidersHorizontal)
            .aside(hint(t.param_shift_hint, cx))
            .child(self.table.clone())
            .into_any_element()
    }
}

impl Render for PresetView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.state.read(cx).lang();
        let t = i18n::strings(lang);
        let (running, status) = {
            let job = self.job.read(cx);
            (job.is_running(), job.status().clone())
        };
        let blocker = self.blocker(t, cx);

        v_flex()
            .w_full()
            .gap(layout::SECTION_GAP)
            .child(self.mode_card(t, cx))
            .child(self.source_card(t, running, cx))
            // Bảng bù trừ chỉ hiện ở C1→C1 và LR→LR.
            .children(self.mode.has_offsets().then(|| self.offsets_card(t, cx)))
            .child(
                RunPanel::new(t.preset_run, lang, status)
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
            .children(self.log_block(t, cx))
    }
}
