//! Màn hình C1 → XMP Mix — trích thông số từ từng file .cos, trộn vào XMP mẫu, xuất .xmp cho từng ảnh.
//!
//! Bố cục dàn ngang để vừa khung 960×640 mà không phải cuộn: mỗi nguồn dữ liệu một thẻ một hàng,
//! 6 thông số xếp lưới 2 cột, thanh hành động ở chế độ gọn (`RunPanel::compact`).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::{ActiveTheme, Disableable, h_flex, v_flex};
use gpui_kit::*;

use crate::domain::{JobPayload, JobRequest, MixRequest};
use crate::i18n::{self, Strings};
use crate::jobs::{JobController, JobStatus};
use crate::services::Processor;
use crate::state::AppState;
use crate::ui::layout;
use crate::ui::widgets::{Card, ParamTable, PathPicker, RunPanel, hint, log_table, pick_path};

pub struct C1XmpMixView {
    /// Ô "Góc xoay" (mặc định tắt như bản cũ).
    rotation: bool,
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

    /// Nhật ký từng file của lần chạy vừa xong.
    fn log_block(&self, t: &'static Strings, cx: &App) -> Option<AnyElement> {
        let JobStatus::Done(report) = self.job.read(cx).status() else {
            return None;
        };
        match &*report.payload {
            JobPayload::Log(entries) if !entries.is_empty() => {
                Some(log_table("mix-log", px(64.), entries, t, cx))
            }
            _ => None,
        }
    }

    fn run(&mut self, cx: &mut Context<Self>) {
        let (Some(cos_dir), Some(template_xmp)) = (self.cos_dir.clone(), self.template.clone())
        else {
            return;
        };
        let params = self.table.read(cx).active();
        let rotation = self.rotation;
        if params.is_empty() && !rotation {
            return;
        }

        // Như bản cũ: hỏi nơi lưu XMP rồi mới chạy.
        let prompt = i18n::strings(self.state.read(cx).lang()).mix_dest_prompt;
        pick_path(true, prompt, cx, move |this: &mut Self, out_dir, cx| {
            let request = JobRequest::C1XmpMix(MixRequest {
                cos_dir,
                template_xmp,
                out_dir,
                params,
                rotation,
            });
            this.job.update(cx, |job, cx| job.start(request, cx));
        });
    }

    /// Lý do chưa chạy được (`None` = sẵn sàng).
    fn blocker(&self, t: &'static Strings, cx: &App) -> Option<&'static str> {
        if self.cos_dir.is_none() {
            Some(t.hint_pick_cos)
        } else if self.template.is_none() {
            Some(t.hint_pick_template)
        } else if self.table.read(cx).active().is_empty() && !self.rotation {
            Some(t.hint_pick_param)
        } else {
            None
        }
    }

    // ── Các thẻ giao diện ────────────────────────────────────────────────

    /// Thư mục .cos: ô chọn nằm ngay trên hàng tiêu đề thẻ.
    fn cos_card(&self, t: &'static Strings, running: bool, cx: &Context<Self>) -> AnyElement {
        // Góc xoay đọc từ file .cos nên đặt cùng hàng, không tốn thêm chiều cao.
        let rotation = Checkbox::new("mix-rotation")
            .label(t.mix_rotation)
            .checked(self.rotation)
            .disabled(running)
            .on_click(cx.listener(|this, checked: &bool, _, cx| {
                this.rotation = *checked;
                cx.notify();
            }));
        Card::new(t.mix_card_cos)
            .icon(Lucide::FolderOpen)
            .inline(
                h_flex()
                    .w_full()
                    .gap_3()
                    .items_center()
                    .child(
                        div().flex_1().min_w_0().child(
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
                        ),
                    )
                    .child(rotation),
            )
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

    use super::is_xmp;

    #[test]
    fn only_xmp_files_are_accepted_as_template() {
        assert!(is_xmp(Path::new("look.xmp")));
        assert!(is_xmp(Path::new("LOOK.XMP")));
        assert!(!is_xmp(Path::new("look.cos")));
        assert!(!is_xmp(Path::new("xmp")));
    }
}
