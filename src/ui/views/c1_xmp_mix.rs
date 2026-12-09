//! Màn hình C1 → XMP Mix — trích thông số từ từng file .cos, trộn vào XMP mẫu, xuất .xmp cho từng ảnh.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::v_flex;
use gpui_kit::*;

use crate::domain::{JobRequest, MixRequest, Screen};
use crate::i18n::{self, Strings};
use crate::jobs::JobController;
use crate::services::Processor;
use crate::state::AppState;
use crate::ui::widgets::{
    Card, ParamTable, PathPicker, RunPanel, Tone, field, hint, note, pick_path,
};

pub struct C1XmpMixView {
    state: Entity<AppState>,
    job: Entity<JobController>,
    table: Entity<ParamTable>,
    cos_dir: Option<PathBuf>,
    template: Option<PathBuf>,
    /// File vừa chọn không phải `.xmp`.
    template_invalid: bool,
    _subscriptions: Vec<Subscription>,
}

impl C1XmpMixView {
    pub fn new(
        state: Entity<AppState>,
        processor: Arc<dyn Processor>,
        cx: &mut Context<Self>,
    ) -> Self {
        let job = cx.new(|_| JobController::new(processor));
        let table = cx.new(|cx| ParamTable::new(state.clone(), cx));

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
            cos_dir: None,
            template: None,
            template_invalid: false,
            _subscriptions: subscriptions,
        }
    }

    // ── Hành động ────────────────────────────────────────────────────────

    fn pick_cos_dir(&mut self, cx: &mut Context<Self>) {
        let prompt = i18n::strings(self.state.read(cx).lang()).pick_folder_prompt;
        pick_path(true, prompt, cx, |this: &mut Self, path, cx| {
            this.cos_dir = Some(path);
            cx.notify();
        });
    }

    fn pick_template(&mut self, cx: &mut Context<Self>) {
        let prompt = i18n::strings(self.state.read(cx).lang()).pick_file_prompt;
        pick_path(false, prompt, cx, |this: &mut Self, path, cx| {
            if is_xmp(&path) {
                this.template = Some(path);
                this.template_invalid = false;
            } else {
                this.template_invalid = true;
            }
            cx.notify();
        });
    }

    fn run(&mut self, cx: &mut Context<Self>) {
        let (Some(cos_dir), Some(template_xmp)) = (self.cos_dir.clone(), self.template.clone())
        else {
            return;
        };
        let params = self.table.read(cx).active();
        if params.is_empty() {
            return;
        }

        let request = JobRequest::C1XmpMix(MixRequest {
            cos_dir,
            template_xmp,
            params,
        });
        self.job.update(cx, |job, cx| job.start(request, cx));
    }

    /// Lý do chưa chạy được (`None` = sẵn sàng).
    fn blocker(&self, t: &'static Strings, cx: &App) -> Option<&'static str> {
        if self.cos_dir.is_none() {
            Some(t.hint_pick_cos)
        } else if self.template.is_none() {
            Some(t.hint_pick_template)
        } else if self.table.read(cx).active().is_empty() {
            Some(t.hint_pick_param)
        } else {
            None
        }
    }

    // ── Các thẻ giao diện ────────────────────────────────────────────────

    fn sources_card(&self, t: &'static Strings, running: bool, cx: &Context<Self>) -> AnyElement {
        let template_error = self.template_invalid.then(|| {
            note(
                Lucide::TriangleAlert,
                t.mix_template_invalid,
                Tone::Danger,
                cx,
            )
        });

        Card::new(t.mix_card_sources)
            .icon(Lucide::FolderOpen)
            .child(field(
                t.mix_cos_folder,
                PathPicker::new("mix-cos", Lucide::Folder, self.cos_dir.clone())
                    .placeholder(t.mix_cos_placeholder)
                    .browse_label(t.btn_browse)
                    .clear_tooltip(t.path_clear)
                    .disabled(running)
                    .on_pick(cx.listener(|this, _, _, cx| this.pick_cos_dir(cx)))
                    .on_clear(cx.listener(|this, _, _, cx| {
                        this.cos_dir = None;
                        cx.notify();
                    })),
            ))
            .child(
                field(
                    t.mix_template,
                    PathPicker::new("mix-template", Lucide::FileText, self.template.clone())
                        .placeholder(t.mix_template_placeholder)
                        .browse_label(t.btn_browse)
                        .clear_tooltip(t.path_clear)
                        .disabled(running)
                        .on_pick(cx.listener(|this, _, _, cx| this.pick_template(cx)))
                        .on_clear(cx.listener(|this, _, _, cx| {
                            this.template = None;
                            this.template_invalid = false;
                            cx.notify();
                        })),
                )
                .children(template_error),
            )
            .into_any_element()
    }

    fn params_card(&self, t: &'static Strings, cx: &App) -> AnyElement {
        Card::new(t.mix_card_params)
            .icon(Lucide::SlidersHorizontal)
            .description(t.mix_params_hint)
            .child(self.table.clone())
            .child(hint(t.param_shift_hint, cx))
            .into_any_element()
    }
}

fn is_xmp(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("xmp"))
}

impl Render for C1XmpMixView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (lang, cost) = {
            let state = self.state.read(cx);
            (state.lang(), state.cost_of(Screen::C1XmpMix))
        };
        let t = i18n::strings(lang);
        let (running, status) = {
            let job = self.job.read(cx);
            (job.is_running(), job.status().clone())
        };
        let blocker = self.blocker(t, cx);

        v_flex()
            .w_full()
            .gap_5()
            .child(self.sources_card(t, running, cx))
            .child(self.params_card(t, cx))
            .child(
                RunPanel::new(t.mix_run, cost, lang, status)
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

#[cfg(test)]
mod tests {
    // Import từng tên (không `use super::*`) để không kéo macro `test` của GPUI vào,
    // vì nó sẽ che mất `#[test]` chuẩn của Rust.
    use std::path::Path;

    use super::is_xmp;

    #[test]
    fn only_xmp_files_are_accepted_as_template() {
        assert!(is_xmp(Path::new("look.xmp")));
        assert!(is_xmp(Path::new("LOOK.XMP")));
        assert!(!is_xmp(Path::new("look.cos")));
        assert!(!is_xmp(Path::new("xmp")));
    }
}
