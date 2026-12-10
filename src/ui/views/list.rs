//! Màn hình List — liệt kê tên file theo đuôi để xuất .txt hoặc chép vào clipboard.

use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{ActiveTheme, v_flex};
use gpui_kit::*;

use crate::domain::{JobPayload, JobReport, JobRequest, ListFormat, ListRequest, Screen};
use crate::i18n::{self, Strings, fill};
use crate::jobs::{JobController, JobStatus};
use crate::services::{Processor, write_text};
use crate::state::AppState;
use crate::ui::widgets::{
    ActionStyle, Card, Choice, ChoiceList, ExtensionPicker, PathPicker, RunAction, RunPanel, Tone,
    dropped_dirs, note, pick_new_path, pick_path,
};

/// Việc cần làm với danh sách ngay khi liệt kê xong.
enum Pending {
    Copy,
    Export(PathBuf),
}

enum Outcome {
    Copied(usize),
    Exported(usize, PathBuf),
    WriteFailed(String),
    NoMatch,
}

pub struct ListView {
    state: Entity<AppState>,
    job: Entity<JobController>,
    extensions: Entity<ExtensionPicker>,
    project_dir: Option<PathBuf>,
    format: ListFormat,
    pending: Option<Pending>,
    consumed: bool,
    /// Kết quả liệt kê gần nhất — để xem trước và đổi định dạng ngay mà không cần quét lại.
    listing: Option<Arc<JobPayload>>,
    outcome: Option<Outcome>,
    _subscriptions: Vec<Subscription>,
}

impl ListView {
    pub fn new(
        state: Entity<AppState>,
        processor: Arc<dyn Processor>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let job = cx.new(|_| JobController::new(processor));
        let extensions = cx.new(|cx| ExtensionPicker::new(state.clone(), window, cx));

        let subscriptions = vec![
            cx.observe(&state, |_, _, cx| cx.notify()),
            cx.observe(&extensions, |_, _, cx| cx.notify()),
            cx.observe(&job, |this, job, cx| {
                let running = job.read(cx).is_running();
                this.extensions
                    .update(cx, |picker, cx| picker.set_disabled(running, cx));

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
                    this.finish(&report, cx);
                }
                cx.notify();
            }),
        ];

        Self {
            state,
            job,
            extensions,
            project_dir: None,
            format: ListFormat::default(),
            pending: None,
            consumed: true,
            listing: None,
            outcome: None,
            _subscriptions: subscriptions,
        }
    }

    // ── Hành động ────────────────────────────────────────────────────────

    fn pick_project(&mut self, cx: &mut Context<Self>) {
        let prompt = i18n::strings(self.state.read(cx).lang()).pick_folder_prompt;
        pick_path(true, prompt, cx, |this: &mut Self, path, cx| {
            this.project_dir = Some(path);
            cx.notify();
        });
    }

    fn copy(&mut self, cx: &mut Context<Self>) {
        self.begin(Pending::Copy, cx);
    }

    /// Hỏi nơi lưu trước, chọn xong mới liệt kê và ghi file.
    fn export(&mut self, cx: &mut Context<Self>) {
        let Some(dir) = self.project_dir.clone() else {
            return;
        };
        let name = i18n::strings(self.state.read(cx).lang()).list_default_name;
        pick_new_path(&dir, name, cx, |this: &mut Self, path, cx| {
            this.begin(Pending::Export(path), cx);
        });
    }

    fn begin(&mut self, pending: Pending, cx: &mut Context<Self>) {
        let Some(project_dir) = self.project_dir.clone() else {
            return;
        };
        let extensions = self.extensions.read(cx).extensions(cx);
        if extensions.is_empty() {
            return;
        }

        self.pending = Some(pending);
        self.consumed = false;
        self.outcome = None;
        let request = JobRequest::ListFiles(ListRequest {
            project_dir,
            extensions,
        });
        self.job.update(cx, |job, cx| job.start(request, cx));
    }

    /// Liệt kê xong: ghép tên theo định dạng đã chọn rồi chép clipboard / ghi file.
    fn finish(&mut self, report: &JobReport, cx: &mut Context<Self>) {
        let JobPayload::Names(names) = &*report.payload else {
            return;
        };

        let outcome = if names.is_empty() {
            self.pending = None;
            Outcome::NoMatch
        } else {
            let text = self.format.join(names);
            match self.pending.take() {
                Some(Pending::Copy) => {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                    Outcome::Copied(names.len())
                }
                Some(Pending::Export(path)) => match write_text(&path, &text) {
                    Ok(()) => Outcome::Exported(names.len(), path),
                    Err(error) => Outcome::WriteFailed(error.to_string()),
                },
                None => return,
            }
        };
        self.listing = Some(report.payload.clone());
        self.outcome = Some(outcome);
    }

    // ── Các thẻ giao diện ────────────────────────────────────────────────

    fn project_card(&self, t: &'static Strings, running: bool, cx: &Context<Self>) -> AnyElement {
        Card::new(t.card_project_dir)
            .icon(Lucide::FolderOpen)
            .child(
                PathPicker::new("list-project", Lucide::Folder, self.project_dir.clone())
                    .placeholder(t.project_dir_placeholder)
                    .browse_label(t.btn_browse)
                    .clear_tooltip(t.path_clear)
                    .disabled(running)
                    .on_pick(cx.listener(|this, _, _, cx| this.pick_project(cx)))
                    .on_clear(cx.listener(|this, _, _, cx| {
                        this.project_dir = None;
                        cx.notify();
                    }))
                    .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                        if let Some(dir) = dropped_dirs(paths).into_iter().next() {
                            this.project_dir = Some(dir);
                            cx.notify();
                        }
                    })),
            )
            .into_any_element()
    }

    fn format_card(&self, t: &'static Strings, running: bool, cx: &Context<Self>) -> AnyElement {
        let items = vec![
            Choice::new(t.list_fmt_lines).detail("a.arw ↵ b.arw"),
            Choice::new(t.list_fmt_comma).detail("a.arw, b.arw"),
            Choice::new(t.list_fmt_semicolon).detail("a.arw; b.arw"),
            Choice::new(t.list_fmt_space).detail("a.arw b.arw"),
        ];

        Card::new(t.list_card_format)
            .icon(Lucide::ListChecks)
            .description(t.list_card_format_desc)
            .child(
                ChoiceList::new("list-format", items, self.format.index())
                    .disabled(running)
                    .on_select(cx.listener(|this, index: &usize, _, cx| {
                        if let Some(&format) = ListFormat::ALL.get(*index) {
                            this.format = format;
                            cx.notify();
                        }
                    })),
            )
            .into_any_element()
    }

    /// Kết quả của lần bấm gần nhất: đã chép / đã xuất / lỗi / không có file.
    fn outcome_note(&self, t: &'static Strings, cx: &App) -> Option<AnyElement> {
        let count = |n: &usize| [("n", n.to_string())];
        Some(match self.outcome.as_ref()? {
            Outcome::Copied(n) => note(
                Lucide::CircleCheck,
                fill(t.list_saved_copy, &count(n)),
                Tone::Success,
                cx,
            ),
            Outcome::Exported(n, path) => note(
                Lucide::CircleCheck,
                format!("{} {}", fill(t.list_saved_file, &count(n)), path.display()),
                Tone::Success,
                cx,
            ),
            Outcome::WriteFailed(error) => note(
                Lucide::CircleX,
                format!("{} {error}", t.list_save_failed),
                Tone::Danger,
                cx,
            ),
            Outcome::NoMatch => note(Lucide::TriangleAlert, t.list_no_match, Tone::Warning, cx),
        })
    }

    /// Khung xem trước: văn bản sẽ được chép / ghi ra, đổi định dạng là đổi theo ngay.
    fn preview_card(&self, t: &'static Strings, cx: &App) -> Option<AnyElement> {
        let JobPayload::Names(names) = &**self.listing.as_ref()? else {
            return None;
        };
        if names.is_empty() {
            return None;
        }
        let theme = cx.theme();
        let preview = truncate_chars(&self.format.join(names), 800);

        Some(
            Card::new(t.list_preview)
                .icon(Lucide::FileText)
                .aside(
                    div()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child(fill(
                            t.list_preview_count,
                            &[("n", names.len().to_string())],
                        )),
                )
                .child(
                    div()
                        .id("list-preview")
                        .max_h(px(220.))
                        .overflow_y_scroll()
                        .p_3()
                        .rounded(theme.radius)
                        .border_1()
                        .border_color(theme.border)
                        .bg(theme.background)
                        .font_family(theme.mono_font_family.clone())
                        .text_xs()
                        .child(preview),
                )
                .into_any_element(),
        )
    }
}

/// Cắt chuỗi tối đa `max` ký tự (thêm `…` nếu bị cắt).
fn truncate_chars(text: &str, max: usize) -> String {
    let mut shown: String = text.chars().take(max).collect();
    if text.chars().count() > max {
        shown.push('…');
    }
    shown
}

impl Render for ListView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (lang, cost) = {
            let state = self.state.read(cx);
            (state.lang(), state.cost_of(Screen::List))
        };
        let t = i18n::strings(lang);
        let (running, status) = {
            let job = self.job.read(cx);
            (job.is_running(), job.status().clone())
        };

        let has_extensions = !self.extensions.read(cx).extensions(cx).is_empty();
        let blocker = if self.project_dir.is_none() {
            Some(t.hint_pick_project_dir)
        } else if !has_extensions {
            Some(t.hint_pick_ext)
        } else {
            None
        };

        let panel = RunPanel::new(t.list_export, cost, lang, status)
            .primary_icon(Lucide::FileDown)
            .blocker(blocker)
            .on_run(cx.listener(|this, _, _, cx| this.export(cx)))
            .on_cancel(cx.listener(|this, _, _, cx| {
                this.job.update(cx, |job, _| job.cancel());
            }))
            .on_reset(cx.listener(|this, _, _, cx| {
                this.job.update(cx, |job, cx| job.reset(cx));
            }))
            .action(
                RunAction::new(
                    "list-copy",
                    t.list_copy,
                    Lucide::Copy,
                    ActionStyle::Secondary,
                    cx.listener(|this, _, _, cx| this.copy(cx)),
                )
                .enabled(blocker.is_none()),
            );

        v_flex()
            .w_full()
            .gap_5()
            .child(self.project_card(t, running, cx))
            .child(
                Card::new(t.ext_title)
                    .icon(Lucide::ListFilter)
                    .child(self.extensions.clone()),
            )
            .child(self.format_card(t, running, cx))
            .child(panel)
            .children(self.outcome_note(t, cx))
            .children(self.preview_card(t, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::truncate_chars;

    #[test]
    fn truncates_only_when_needed() {
        assert_eq!(truncate_chars("abc", 5), "abc");
        assert_eq!(truncate_chars("abcdef", 3), "abc…");
        assert_eq!(truncate_chars("ảnhảnh", 3), "ảnh…");
    }
}
