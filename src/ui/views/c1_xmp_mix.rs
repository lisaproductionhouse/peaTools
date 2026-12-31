//! Màn hình C1 → XMP Mix — trích thông số từ từng file .cos, trộn vào XMP mẫu, xuất .xmp cho từng ảnh.
//!
//! Bố cục dàn ngang để vừa khung 960×640 mà không phải cuộn: thẻ thư mục gồm hai dòng (thư mục
//! .cos và thư mục xuất), thẻ XMP mẫu một dòng, 6 thông số xếp lưới 2 cột, thanh hành động ở chế
//! độ gọn (`RunPanel::compact`).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::{ActiveTheme, Disableable, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::domain::{JobPayload, JobRequest, MixRequest};
use crate::i18n::{self, Strings};
use crate::jobs::{JobController, JobStatus};
use crate::services::Processor;
use crate::state::AppState;
use crate::ui::layout;
use crate::ui::widgets::{
    Card, ParamTable, PathPicker, RunPanel, dropped_dirs, hint, log_table, pick_path,
};

/// Chiều cao mỗi dòng của thẻ thư mục (bằng ô chọn của `PathPicker`) để nhãn và ô thẳng hàng.
const SOURCE_ROW: Pixels = px(34.);
const SOURCE_ROW_GAP: Pixels = px(6.);

pub struct C1XmpMixView {
    /// Ô "Góc xoay" (mặc định tắt như bản cũ).
    rotation: bool,
    state: Entity<AppState>,
    job: Entity<JobController>,
    table: Entity<ParamTable>,
    cos_dir: Option<PathBuf>,
    /// Nơi lưu XMP: tự điền khi chọn / thả thư mục .cos, vẫn đổi tay được.
    out_dir: Option<PathBuf>,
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
            rotation: false,
            state,
            job,
            table,
            cos_dir: None,
            out_dir: None,
            template: None,
            template_invalid: false,
            _subscriptions: subscriptions,
        }
    }

    // ── Hành động ────────────────────────────────────────────────────────

    /// Chọn hoặc thả thư mục .cos: gợi ý lại luôn thư mục xuất theo nó.
    fn set_cos_dir(&mut self, dir: PathBuf, cx: &mut Context<Self>) {
        self.out_dir = Some(default_out_dir(&dir));
        self.cos_dir = Some(dir);
        cx.notify();
    }

    fn set_out_dir(&mut self, dir: PathBuf, cx: &mut Context<Self>) {
        self.out_dir = Some(dir);
        cx.notify();
    }

    fn pick_cos_dir(&mut self, cx: &mut Context<Self>) {
        let prompt = i18n::strings(self.state.read(cx).lang()).pick_folder_prompt;
        pick_path(true, prompt, cx, Self::set_cos_dir);
    }

    fn pick_out_dir(&mut self, cx: &mut Context<Self>) {
        let prompt = i18n::strings(self.state.read(cx).lang()).mix_dest_prompt;
        pick_path(true, prompt, cx, Self::set_out_dir);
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

    /// Nhật ký từng file của lần chạy vừa xong.
    fn log_block(&self, t: &'static Strings, cx: &App) -> Option<AnyElement> {
        let JobStatus::Done(report) = self.job.read(cx).status() else {
            return None;
        };
        match &*report.payload {
            JobPayload::Log(entries) if !entries.is_empty() => {
                // Một dòng (cuộn trong bảng): phần còn lại của khung 960×640 sau thẻ hai dòng.
                Some(log_table("mix-log", px(34.), entries, t, cx))
            }
            _ => None,
        }
    }

    fn run(&mut self, cx: &mut Context<Self>) {
        let (Some(cos_dir), Some(out_dir), Some(template_xmp)) = (
            self.cos_dir.clone(),
            self.out_dir.clone(),
            self.template.clone(),
        ) else {
            return;
        };
        let params = self.table.read(cx).active();
        let rotation = self.rotation;
        if params.is_empty() && !rotation {
            return;
        }

        let request = JobRequest::C1XmpMix(MixRequest {
            cos_dir,
            template_xmp,
            out_dir,
            params,
            rotation,
        });
        self.job.update(cx, |job, cx| job.start(request, cx));
    }

    /// Lý do chưa chạy được (`None` = sẵn sàng).
    fn blocker(&self, t: &'static Strings, cx: &App) -> Option<&'static str> {
        if self.cos_dir.is_none() {
            Some(t.hint_pick_cos)
        } else if self.out_dir.is_none() {
            Some(t.hint_pick_out)
        } else if self.template.is_none() {
            Some(t.hint_pick_template)
        } else if self.table.read(cx).active().is_empty() && !self.rotation {
            Some(t.hint_pick_param)
        } else {
            None
        }
    }

    // ── Các thẻ giao diện ────────────────────────────────────────────────

    /// Thư mục .cos và thư mục xuất: hai dòng thẳng cột (nhãn bên trái, ô chọn bên phải) ngay
    /// trên hàng tiêu đề thẻ. Thả vào bất cứ đâu trên thẻ là chọn thư mục .cos; riêng ô thư mục
    /// xuất nhận thả cho chính nó.
    fn cos_card(&self, t: &'static Strings, running: bool, cx: &Context<Self>) -> AnyElement {
        let rotation = Checkbox::new("mix-rotation")
            .label(t.mix_rotation)
            .checked(self.rotation)
            .disabled(running)
            .on_click(cx.listener(|this, checked: &bool, _, cx| {
                this.rotation = *checked;
                cx.notify();
            }));
        let labels = v_flex()
            .gap(SOURCE_ROW_GAP)
            .child(
                h_flex()
                    .h(SOURCE_ROW)
                    .text_base()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(t.mix_card_cos),
            )
            .child(
                h_flex()
                    .h(SOURCE_ROW)
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(t.mix_out_label),
            );
        // Giữ phần CUỐI đường dẫn: hai dòng thường chung phần đầu, khác nhau ở tên thư mục.
        let cos_picker = PathPicker::new("mix-cos", Lucide::Folder, self.cos_dir.clone())
            .placeholder(t.mix_cos_placeholder)
            .browse_label(t.btn_browse)
            .clear_tooltip(t.path_clear)
            .keep_end(true)
            .disabled(running)
            .on_pick(cx.listener(|this, _, _, cx| this.pick_cos_dir(cx)))
            .on_clear(cx.listener(|this, _, _, cx| {
                this.cos_dir = None;
                this.out_dir = None;
                cx.notify();
            }));
        let out_picker = PathPicker::new("mix-out", Lucide::FolderOutput, self.out_dir.clone())
            .placeholder(t.mix_out_placeholder)
            .browse_label(t.btn_browse)
            .clear_tooltip(t.path_clear)
            .keep_end(true)
            .disabled(running)
            .on_pick(cx.listener(|this, _, _, cx| this.pick_out_dir(cx)))
            .on_clear(cx.listener(|this, _, _, cx| {
                this.out_dir = None;
                cx.notify();
            }))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                if let Some(dir) = dropped_dirs(paths).into_iter().next() {
                    this.set_out_dir(dir, cx);
                }
            }));

        Card::with_lead(labels)
            .icon(Lucide::FolderOpen)
            .inline(
                h_flex()
                    .w_full()
                    .gap_3()
                    .items_start()
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(SOURCE_ROW_GAP)
                            .child(cos_picker)
                            // Chặn chuột tới thẻ ở dòng này: kéo lên ô xuất thì chỉ ô xuất
                            // sáng, không sáng cả thẻ (vốn nhận thả cho thư mục .cos).
                            .child(div().block_mouse_except_scroll().child(out_picker)),
                    )
                    // Góc xoay đọc từ file .cos nên nằm cùng dòng với thư mục .cos.
                    .child(h_flex().flex_none().h(SOURCE_ROW).child(rotation)),
            )
            .when(!running, |card| {
                card.on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                    if let Some(dir) = dropped_dirs(paths).into_iter().next() {
                        this.set_cos_dir(dir, cx);
                    }
                }))
            })
            .into_any_element()
    }

    /// File XMP mẫu: ô chọn cùng hàng tiêu đề; chọn nhầm file không phải .xmp thì báo lỗi ngay
    /// dưới ô (một dòng chữ đỏ, chỉ hiện khi cần).
    fn template_card(&self, t: &'static Strings, running: bool, cx: &Context<Self>) -> AnyElement {
        let error = self.template_invalid.then(|| {
            div()
                .text_xs()
                .text_color(cx.theme().danger)
                .child(t.mix_template_invalid)
        });

        Card::new(t.mix_card_template)
            .icon(Lucide::FileText)
            .inline(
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
            .children(error)
            .into_any_element()
    }

    /// Thông số trích xuất & bù trừ: lưới 2 cột; mẹo giữ Shift nằm ở phần phụ của hàng tiêu đề.
    fn params_card(&self, t: &'static Strings, cx: &App) -> AnyElement {
        Card::new(t.mix_card_params)
            .icon(Lucide::SlidersHorizontal)
            .aside(hint(t.param_shift_hint, cx))
            .child(self.table.clone())
            .into_any_element()
    }
}

/// Thư mục xuất gợi ý: lên 2 cấp từ thư mục .cos (`<ảnh>/CaptureOne/Settings153` → `<ảnh>`).
/// Đường dẫn nông quá thì lấy cấp cao nhất còn có.
fn default_out_dir(cos_dir: &Path) -> PathBuf {
    cos_dir
        .ancestors()
        .filter(|dir| !dir.as_os_str().is_empty())
        .take(3)
        .last()
        .unwrap_or(cos_dir)
        .to_path_buf()
}

fn is_xmp(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("xmp"))
}

impl Render for C1XmpMixView {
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
            .child(self.cos_card(t, running, cx))
            .child(self.template_card(t, running, cx))
            .child(self.params_card(t, cx))
            .child(
                RunPanel::new(t.mix_run, lang, status)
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

#[cfg(test)]
mod tests {
    // Import từng tên (không `use super::*`) để không kéo macro `test` của GPUI vào,
    // vì nó sẽ che mất `#[test]` chuẩn của Rust.
    use std::path::Path;

    use super::{default_out_dir, is_xmp};

    #[test]
    fn output_folder_defaults_to_two_levels_above_the_cos_folder() {
        let suggest = |dir: &str| default_out_dir(Path::new(dir));
        assert_eq!(suggest("/job/CaptureOne/Settings153"), Path::new("/job"));
        assert_eq!(suggest("/Settings153"), Path::new("/"));
        assert_eq!(suggest("/"), Path::new("/"));
    }

    #[test]
    fn only_xmp_files_are_accepted_as_template() {
        assert!(is_xmp(Path::new("look.xmp")));
        assert!(is_xmp(Path::new("LOOK.XMP")));
        assert!(!is_xmp(Path::new("look.cos")));
        assert!(!is_xmp(Path::new("xmp")));
    }
}
