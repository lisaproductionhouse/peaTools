//! Màn hình C1 → XMP Mix — trích thông số từ từng file .cos, trộn vào XMP mẫu, xuất .xmp cho từng ảnh.
//!
//! Bố cục dàn ngang để vừa khung 960×640 mà không phải cuộn: thẻ thư mục một hàng (thư mục .cos
//! và thư mục xuất), thẻ preset một hàng, lưới thông số 3 cột (ô cuối là Rotate và nút chạy), bên
//! dưới là thanh trạng thái gọn (`RunPanel::compact`).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::{ActiveTheme, Disableable, Sizable, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::domain::{JobPayload, JobRequest, MixRequest, Param};
use crate::i18n::{self, Strings};
use crate::jobs::{JobController, JobStatus};
use crate::services::Processor;
use crate::state::AppState;
use crate::ui::layout;
use crate::ui::widgets::{
    Card, PARAM_CELL_HEIGHT, ParamTable, PathPicker, RunPanel, dropped_dirs, hint, log_table,
    param_cell, pick_path, primary_button,
};

/// Số cột của lưới thông số.
const COLUMNS: u16 = 3;

const LOG_HEIGHT: Pixels = px(60.);

pub struct C1XmpMixView {
    state: Entity<AppState>,
    job: Entity<JobController>,
    table: Entity<ParamTable>,
    /// Ô "Rotate" (góc xoay; mặc định tắt như bản cũ).
    rotation: bool,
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
        let table = cx.new(|cx| {
            ParamTable::new(state.clone(), cx)
                .columns(COLUMNS)
                .params(&Param::MIX)
                .labels(Param::mix_label)
        });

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
            rotation: false,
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

    /// "Chọn tất cả" / "Bỏ chọn": mọi thông số và cả ô Rotate.
    fn set_all(&mut self, on: bool, cx: &mut Context<Self>) {
        self.rotation = on;
        self.table.update(cx, |table, cx| table.set_all(on, cx));
        cx.notify();
    }

    fn drop_cos(&mut self, paths: &ExternalPaths, cx: &mut Context<Self>) {
        if let Some(dir) = dropped_dirs(paths).into_iter().next() {
            self.set_cos_dir(dir, cx);
        }
    }

    fn drop_out(&mut self, paths: &ExternalPaths, cx: &mut Context<Self>) {
        if let Some(dir) = dropped_dirs(paths).into_iter().next() {
            self.set_out_dir(dir, cx);
        }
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
                // Phần còn lại của khung 960×640 (cuộn trong bảng).
                Some(log_table("mix-log", LOG_HEIGHT, entries, t, cx))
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

    /// Thư mục .cos và thư mục xuất chung một hàng ngay trên tiêu đề thẻ. Thả vào ô nào thì chọn
    /// cho ô đó; thả vào chỗ khác trên thẻ là chọn thư mục .cos.
    fn cos_card(&self, t: &'static Strings, running: bool, cx: &Context<Self>) -> AnyElement {
        // Giữ phần CUỐI đường dẫn: hai ô thường chung phần đầu, khác nhau ở tên thư mục.
        let cos_picker = PathPicker::new("mix-cos", Lucide::Folder, self.cos_dir.clone())
            .placeholder(t.mix_cos_placeholder)
            .browse_label(t.btn_browse)
            .clear_tooltip(t.path_clear)
            .keep_end(true)
            .dense()
            .disabled(running)
            .on_pick(cx.listener(|this, _, _, cx| this.pick_cos_dir(cx)))
            .on_clear(cx.listener(|this, _, _, cx| {
                this.cos_dir = None;
                this.out_dir = None;
                cx.notify();
            }))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| this.drop_cos(paths, cx)));
        let out_picker = PathPicker::new("mix-out", Lucide::FolderOutput, self.out_dir.clone())
            .placeholder(t.mix_out_placeholder)
            .browse_label(t.btn_browse)
            .clear_tooltip(t.path_clear)
            .keep_end(true)
            .dense()
            .disabled(running)
            .on_pick(cx.listener(|this, _, _, cx| this.pick_out_dir(cx)))
            .on_clear(cx.listener(|this, _, _, cx| {
                this.out_dir = None;
                cx.notify();
            }))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| this.drop_out(paths, cx)));

        Card::new(t.mix_card_cos)
            .icon(Lucide::FolderOpen)
            .inline(
                h_flex()
                    .w_full()
                    .gap_2()
                    .items_center()
                    .child(div().flex_1().min_w_0().child(cos_picker))
                    .child(
                        div()
                            .flex_none()
                            .pl_1()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child(t.mix_out_label),
                    )
                    // Vùng thả riêng của thư mục xuất (cả ô lẫn nút): chặn chuột tới thẻ để kéo
                    // vào đây không sáng cả thẻ (vốn nhận thả cho thư mục .cos).
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .block_mouse_except_scroll()
                            .when(!running, |this| {
                                this.on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                                    this.drop_out(paths, cx)
                                }))
                            })
                            .child(out_picker),
                    ),
            )
            .when(!running, |card| {
                card.on_drop(
                    cx.listener(|this, paths: &ExternalPaths, _, cx| this.drop_cos(paths, cx)),
                )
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

    /// Bảng thông số: tiêu đề có gợi ý Shift và "Chọn tất cả / Bỏ chọn"; lưới 3 cột gồm các
    /// thông số, ô Rotate rồi nút chạy.
    fn params_card(
        &self,
        t: &'static Strings,
        running: bool,
        ready: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut cells = self.table.update(cx, |table, cx| table.cells(cx));

        let rotate = Checkbox::new("mix-rotation")
            .label(t.mix_rotation)
            .checked(self.rotation)
            .disabled(running)
            .on_click(cx.listener(|this, checked: &bool, _, cx| {
                this.rotation = *checked;
                cx.notify();
            }));
        cells.push(
            param_cell(true, cx)
                .min_h(PARAM_CELL_HEIGHT)
                .child(rotate)
                .into_any_element(),
        );
        cells.push(
            primary_button(t.mix_run, Lucide::Play, ready && !running, running)
                .w_full()
                .h(PARAM_CELL_HEIGHT)
                .on_click(cx.listener(|this, _, _, cx| this.run(cx)))
                .into_any_element(),
        );

        let bulk = |id: &'static str, label: &'static str| {
            Button::new(id)
                .ghost()
                .xsmall()
                .label(label)
                .disabled(running)
        };
        let tools = h_flex()
            .gap_3()
            .items_center()
            .child(hint(t.mix_shift_hint, cx))
            .child(
                h_flex()
                    .gap_1()
                    .child(
                        bulk("param-all", t.ext_select_all)
                            .on_click(cx.listener(|this, _, _, cx| this.set_all(true, cx))),
                    )
                    .child(
                        bulk("param-none", t.ext_clear_all)
                            .on_click(cx.listener(|this, _, _, cx| this.set_all(false, cx))),
                    ),
            );

        Card::new(t.mix_card_params)
            .icon(Lucide::SlidersHorizontal)
            .aside(tools)
            .child(
                div()
                    .w_full()
                    .grid()
                    .grid_cols(COLUMNS)
                    .gap(layout::CARD_GAP)
                    .children(cells),
            )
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
            .child(self.params_card(t, running, blocker.is_none(), cx))
            .child(
                RunPanel::new(t.mix_run, lang, status)
                    .compact(true)
                    .blocker(blocker)
                    .without_primary()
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
