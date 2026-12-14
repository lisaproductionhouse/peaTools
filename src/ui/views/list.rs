//! Màn hình List — liệt kê tên file (hoặc vẽ cây thư mục) để xuất .txt hoặc chép vào clipboard.
//!
//! Bố cục dàn ngang để vừa khung 960×640: hàng đầu gồm icon thư mục, công tắc "Danh sách file /
//! Cây thư mục" (bên trái) và ô chọn thư mục chiếm phần còn lại; đuôi file gồm nút "Tất cả file",
//! vài nút chọn nhanh và ô đuôi khác; định dạng gồm "dấu phân cách" kèm ô nhập hoặc "xuống dòng"
//! (mờ đi ở chế độ cây thư mục vì cây có định dạng cố định). Thanh hành động ở chế độ gọn
//! (`RunPanel::compact`).

use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::radio::Radio;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{ActiveTheme, Sizable, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::domain::{JobPayload, JobReport, JobRequest, ListFormat, ListMode, ListRequest};
use crate::i18n::{self, Strings, fill};
use crate::jobs::{JobController, JobStatus};
use crate::services::{Processor, write_text};
use crate::state::AppState;
use crate::ui::layout;
use crate::ui::widgets::{
    ActionStyle, Card, ExtensionPicker, PathPicker, RunAction, RunPanel, Tone, dropped_dirs, note,
    pick_new_path, pick_path,
};

/// Các đuôi RAW phổ biến hiện thành nút chọn nhanh; đuôi khác nhập ở ô cùng hàng.
const COMMON_EXTENSIONS: [&str; 6] = ["arw", "cr2", "cr3", "nef", "raf", "dng"];

/// Chiều cao tối đa của khung xem trước, tính cho khung 960×640: sau khi liệt kê xong, ba thẻ,
/// thanh hành động, dòng thông báo và khoảng cách chiếm ≈ 343px trên ≈ 518px của thân màn hình,
/// nên 144px vẫn dư ≈ 30px kể cả khi dòng thông báo xuống hàng (dài hơn thì khung tự cuộn).
const PREVIEW_MAX_HEIGHT: Pixels = px(144.);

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

/// Kết quả liệt kê gần nhất — để xem trước và đổi định dạng ngay mà không cần quét lại.
struct Listing {
    payload: Arc<JobPayload>,
    /// Số file (không tính thư mục).
    files: usize,
}

pub struct ListView {
    state: Entity<AppState>,
    job: Entity<JobController>,
    extensions: Entity<ExtensionPicker>,
    project_dir: Option<PathBuf>,
    /// Danh sách tên file phẳng hay cây thư mục.
    mode: ListMode,
    /// Chọn kiểu "dấu phân cách" (ngược lại: mỗi tên một dòng). Chỉ dùng ở chế độ danh sách file.
    use_separator: bool,
    separator: Entity<InputState>,
    pending: Option<Pending>,
    consumed: bool,
    listing: Option<Listing>,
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
        let extensions = cx.new(|cx| {
            ExtensionPicker::new(state.clone(), |t| t.ext_title, window, cx)
                .compact(&COMMON_EXTENSIONS)
                .allow_all()
        });
        let separator =
            cx.new(|cx| InputState::new(window, cx).default_value(ListFormat::DEFAULT_SEPARATOR));

        let subscriptions = vec![
            cx.observe(&state, |_, _, cx| cx.notify()),
            cx.observe(&extensions, |_, _, cx| cx.notify()),
            cx.subscribe(&separator, |this, _, event: &InputEvent, cx| {
                // Bấm vào ô nhập là đã chọn kiểu "dấu phân cách".
                if matches!(event, InputEvent::Focus) {
                    this.use_separator = true;
                }
                cx.notify();
            }),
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
            mode: ListMode::Files,
            use_separator: true,
            separator,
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

    /// Đổi chế độ liệt kê (không đổi được khi đang chạy). Kết quả của lần liệt kê trước thuộc
    /// chế độ cũ nên xoá ngay: dòng thông báo, khung xem trước và trạng thái "xong" của thanh
    /// hành động.
    fn set_mode(&mut self, mode: ListMode, cx: &mut Context<Self>) {
        if self.mode == mode || self.job.read(cx).is_running() {
            return;
        }
        self.mode = mode;
        self.listing = None;
        self.outcome = None;
        self.job.update(cx, |job, cx| job.reset(cx));
        cx.notify();
    }

    fn copy(&mut self, cx: &mut Context<Self>) {
        self.begin(Pending::Copy, cx);
    }

    /// Hỏi nơi lưu trước, chọn xong mới liệt kê và ghi file.
    fn export(&mut self, cx: &mut Context<Self>) {
        let Some(dir) = self.project_dir.clone() else {
            return;
        };
        let t = i18n::strings(self.state.read(cx).lang());
        let name = match self.mode {
            ListMode::Files => t.list_default_name,
            ListMode::Tree => t.list_tree_default_name,
        };
        pick_new_path(&dir, name, cx, |this: &mut Self, path, cx| {
            this.begin(Pending::Export(path), cx);
        });
    }

    fn begin(&mut self, pending: Pending, cx: &mut Context<Self>) {
        let Some(project_dir) = self.project_dir.clone() else {
            return;
        };
        let filter = self.extensions.read(cx).filter(cx);
        if filter.is_empty() {
            return;
        }

        self.pending = Some(pending);
        self.consumed = false;
        self.outcome = None;
        let request = JobRequest::ListFiles(ListRequest {
            project_dir,
            filter,
            mode: self.mode,
        });
        self.job.update(cx, |job, cx| job.start(request, cx));
    }

    /// Định dạng đang chọn trên giao diện. Dấu phân cách được lấy nguyên văn (giữ cả khoảng trắng).
    fn format(&self, cx: &App) -> ListFormat {
        if self.use_separator {
            ListFormat::Custom(self.separator.read(cx).value().to_string())
        } else {
            ListFormat::Lines
        }
    }

    /// Liệt kê xong: danh sách tên thì ghép theo định dạng đã chọn, cây thư mục thì dùng nguyên văn
    /// bản đã vẽ; rồi chép clipboard / ghi file.
    fn finish(&mut self, report: &JobReport, cx: &mut Context<Self>) {
        let (text, files) = match &*report.payload {
            JobPayload::Names(names) => (self.format(cx).join(names), names.len()),
            JobPayload::Tree(tree) => (tree.clone(), report.processed as usize),
            _ => return,
        };

        let outcome = if files == 0 {
            self.pending = None;
            Outcome::NoMatch
        } else {
            match self.pending.take() {
                Some(Pending::Copy) => {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                    Outcome::Copied(files)
                }
                Some(Pending::Export(path)) => match write_text(&path, &text) {
                    Ok(()) => Outcome::Exported(files, path),
                    Err(error) => Outcome::WriteFailed(error.to_string()),
                },
                None => return,
            }
        };
        self.listing = Some(Listing {
            payload: report.payload.clone(),
            files,
        });
        self.outcome = Some(outcome);
    }

    // ── Các thẻ giao diện ────────────────────────────────────────────────

    /// Hàng đầu: icon thư mục, công tắc chế độ liệt kê ở bên trái và ô chọn thư mục chiếm phần còn
    /// lại. Không có tiêu đề chữ — placeholder của ô đã nói rõ đây là thư mục dự án.
    fn project_card(&self, t: &'static Strings, running: bool, cx: &Context<Self>) -> AnyElement {
        Card::with_lead(self.mode_switch(t, running, cx))
            .icon(Lucide::FolderOpen)
            .inline(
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

    /// Công tắc "Danh sách file / Cây thư mục"; mờ đi khi đang chạy.
    fn mode_switch(&self, t: &'static Strings, running: bool, cx: &Context<Self>) -> AnyElement {
        let labels = [t.list_mode_files, t.list_mode_tree];

        h_flex()
            .when(running, |this| this.opacity(0.5))
            .child(
                TabBar::new("list-mode")
                    .segmented()
                    .small()
                    .selected_index(self.mode.index())
                    .on_click(cx.listener(|this, index: &usize, _, cx| {
                        if let Some(&mode) = ListMode::ALL.get(*index) {
                            this.set_mode(mode, cx);
                        }
                    }))
                    .children(labels.map(|label| Tab::new().label(label))),
            )
            .into_any_element()
    }

    /// Định dạng danh sách: hai lựa chọn chung một hàng với tiêu đề thẻ — "dấu phân cách" kèm ô
    /// nhập ngay cạnh, hoặc "xuống dòng". Bấm vào ô nhập cũng chọn luôn kiểu dấu phân cách; chọn
    /// "xuống dòng" thì ô nhập mờ đi. Chế độ cây thư mục có định dạng cố định nên cả thẻ mờ đi và
    /// không thao tác được.
    fn format_card(
        &self,
        t: &'static Strings,
        running: bool,
        tree: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let locked = running || tree;
        let card = Card::new(t.list_card_format)
            .icon(Lucide::ListChecks)
            .inline(
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .items_center()
                    .gap_x_6()
                    .gap_y_2()
                    .child(
                        h_flex()
                            .flex_none()
                            .gap_2()
                            .items_center()
                            .child(
                                Radio::new("list-format-separator")
                                    .label(t.list_fmt_custom)
                                    .checked(self.use_separator)
                                    .disabled(locked)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.use_separator = true;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .w(px(96.))
                                    .when(!self.use_separator, |this| this.opacity(0.5))
                                    .child(Input::new(&self.separator).disabled(locked)),
                            ),
                    )
                    .child(
                        Radio::new("list-format-lines")
                            .label(t.list_fmt_lines)
                            .checked(!self.use_separator)
                            .disabled(locked)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.use_separator = false;
                                cx.notify();
                            })),
                    ),
            );

        div()
            .w_full()
            .when(tree, |this| this.opacity(0.5))
            .child(card)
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

    /// Khung xem trước: văn bản sẽ được chép / ghi ra. Với danh sách tên, đổi định dạng là đổi theo
    /// ngay; với cây thư mục là văn bản cố định. Không bọc trong thẻ có tiêu đề — số file đã nằm
    /// trong dòng thông báo ngay trên — để dành chỗ cho nhiều dòng hơn.
    fn preview_box(&self, cx: &App) -> Option<AnyElement> {
        let listing = self.listing.as_ref()?;
        if listing.files == 0 {
            return None;
        }
        let text = match &*listing.payload {
            JobPayload::Names(names) => self.format(cx).join(names),
            JobPayload::Tree(tree) => tree.clone(),
            _ => return None,
        };
        let theme = cx.theme();

        Some(
            div()
                .id("list-preview")
                .w_full()
                .max_h(PREVIEW_MAX_HEIGHT)
                .overflow_y_scroll()
                .p_2()
                .rounded(theme.radius)
                .border_1()
                .border_color(theme.border)
                .bg(theme.background)
                .font_family(theme.mono_font_family.clone())
                .text_xs()
                .child(truncate_chars(&text, 800))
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
        let lang = self.state.read(cx).lang();
        let t = i18n::strings(lang);
        let (running, status) = {
            let job = self.job.read(cx);
            (job.is_running(), job.status().clone())
        };

        let tree = self.mode == ListMode::Tree;
        let filter_empty = self.extensions.read(cx).filter(cx).is_empty();
        let separator_empty =
            !tree && self.use_separator && self.separator.read(cx).value().is_empty();
        let blocker = if self.project_dir.is_none() {
            Some(t.hint_pick_project_dir)
        } else if filter_empty {
            Some(t.hint_pick_ext)
        } else if separator_empty {
            Some(t.hint_enter_separator)
        } else {
            None
        };

        let panel = RunPanel::new(t.list_export, lang, status)
            .primary_icon(Lucide::FileDown)
            .compact(true)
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
            .gap(layout::SECTION_GAP)
            .child(self.project_card(t, running, cx))
            .child(self.extensions.clone())
            .child(self.format_card(t, running, tree, cx))
            .child(panel)
            .children(self.outcome_note(t, cx))
            .children(self.preview_box(cx))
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
