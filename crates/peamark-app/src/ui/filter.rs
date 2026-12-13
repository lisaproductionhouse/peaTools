//! Trang Lọc file, hai chế độ chọn bằng thanh ở đầu trang:
//!
//! - **Lọc & Sao chép** (mặc định): thư mục nguồn, danh sách lọc tuỳ chọn (file .txt hoặc thư mục), kiểu khớp, đuôi file
//!   theo hãng máy ảnh, sao chép/di chuyển, cách xử lý trùng tên và nút BẮT ĐẦU. Không có ô thư mục đích: hộp chọn thư
//!   mục lưu chỉ mở khi bấm BẮT ĐẦU. Thư mục và file .txt kéo từ Explorer thả vào cửa sổ được xếp vào ô nguồn / danh sách
//!   (xem `TransferState::apply_drop`).
//! - **Lọc RAW → Selects**: lọc RAW theo ảnh khách đã chọn (ba nút của `_execute_smart_sync`).
//!
//! Trang này và trang Tạo list (`build_list.rs`) là hai nửa của một tab ở bản Python. Mỗi trang có thư mục dự án riêng
//! (`FilterState::filter_dir` ở trang này, vẽ bằng `project_dir_card`) và bộ đuôi file riêng (`ExtPick`, vẽ bằng
//! `ext_row`): ba nút lọc RAW chỉ đọc thư mục của trang này, và hai chế độ "theo thư mục" và "tự động quét" chỉ đọc bộ
//! đuôi file của trang này (`FilterState::filter_exts`). Chế độ Lọc & Sao chép có các ô riêng (`FilterState::transfer`).

use eframe::egui::{
    Align, Align2, Checkbox, Context, CornerRadius, Id, Label, LayerId, Layout, Order, RichText, Stroke, StrokeKind, Ui,
};
use peamark_core::{
    i18n::{Lang, tooltip, tr},
    tools::{
        filter::BUILD_EXTS,
        transfer::{Action, BRAND_EXTS, MatchMode, OnConflict},
    },
};

use super::{
    tool_common::{
        busy_indicator, caption, caption_tip, log_fill_height, log_view, path_row, path_row_hint, progress_block,
        small_edit, with_tip,
    },
    widgets::{Tone, button, card, dim, icon_button, segmented},
};
use crate::{
    app::{BrowseTarget, PeaMarkApp},
    theme::{Palette, font, font_bold},
    tools::{
        LogKind, LogLine,
        filter::{ExtPick, FilterMode, SyncMode},
    },
};

/// Thẻ "Thư mục dự án" (ô nhập và nút chọn thư mục), ghi thẳng vào thư mục `dir` của trang gọi (`FilterState::list_dir`
/// hoặc `filter_dir`), không đụng tới thư mục của trang kia. `salt` phải khác nhau giữa hai trang để Id của ô nhập không
/// trùng. Ô nhập bị khoá khi `enabled` là `false` (đang có việc chạy). Trả về `true` khi bấm nút chọn thư mục.
pub(super) fn project_dir_card(
    ui: &mut Ui,
    pal: &Palette,
    lang: Lang,
    salt: &'static str,
    dir: &mut String,
    enabled: bool,
) -> bool {
    let mut browse = false;
    card(ui, pal, |ui| {
        caption(ui, pal, tr(lang, "lbl_project_dir"));
        ui.add_space(4.0);
        browse = path_row(ui, pal, salt, dir, enabled, tr(lang, "btn_browse"), |_| {});
    });
    browse
}

/// Hàng chọn đuôi file: các ô tick (`BUILD_EXTS`) rồi ô nhập đuôi tay "KHÁC:". Ghi thẳng vào bộ `pick` của trang gọi,
/// không đụng tới bộ của trang kia. `salt` phải khác nhau giữa hai trang để Id của ô nhập không trùng.
pub(super) fn ext_row(ui: &mut Ui, pal: &Palette, lang: Lang, salt: &'static str, pick: &mut ExtPick, enabled: bool) {
    ui.horizontal_wrapped(|ui| {
        ui.add_enabled_ui(enabled, |ui| {
            for (tick, ext) in pick.ticks.iter_mut().zip(BUILD_EXTS) {
                ui.add(Checkbox::new(tick, ext));
            }
        });
        ui.add(Label::new(dim(tr(lang, "lbl_custom"), pal)));
        small_edit(ui, salt, &mut pick.custom, 90.0, ".RAF", enabled);
    });
}

/// Dòng trạng thái của chế độ Lọc & Sao chép: chữ của dòng log, tô màu theo loại dòng.
fn status_text(line: &LogLine, pal: &Palette) -> RichText {
    let text = RichText::new(line.text.as_str());
    match line.kind {
        LogKind::Total => text.font(font_bold(13.5)).color(pal.success),
        LogKind::Success => text.font(font(13.5)).color(pal.success),
        LogKind::Warning => text.font(font_bold(13.5)).color(pal.warning),
        LogKind::Error => text.font(font_bold(13.5)).color(pal.danger),
        LogKind::Plain | LogKind::Header | LogKind::Hint => text.font(font(13.5)).color(pal.text_dim),
    }
}

/// Khoảng cách giữa các thẻ của trang này: hơi chặt hơn các trang khác để nút BẮT ĐẦU còn nằm trong cửa sổ mặc định.
const CARD_GAP: f32 = 6.0;

impl PeaMarkApp {
    pub(crate) fn ui_filter_page(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        let lang = self.lang();
        let busy = self.tools.filter.busy;
        let mode = self.tools.filter.mode;
        let mut picked: Option<FilterMode> = None;

        card(ui, &pal, |ui| {
            ui.horizontal(|ui| {
                caption(ui, &pal, tr(lang, "lbl_filter_mode"));
                let modes: Vec<(FilterMode, String)> =
                    FilterMode::ALL.iter().map(|m| (*m, tr(lang, m.label_key()).to_string())).collect();
                picked = ui.add_enabled_ui(!busy, |ui| segmented(ui, &pal, "filter_mode", &modes, mode, 420.0)).inner;
            });
        });
        if let Some(new_mode) = picked {
            // Log chung của hai chế độ: đổi chế độ thì bắt đầu lại từ log trống, khỏi lẫn kết quả của chế độ kia.
            self.tools.filter.mode = new_mode;
            self.tools.filter.log.clear();
        }

        ui.add_space(CARD_GAP);
        match self.tools.filter.mode {
            FilterMode::Transfer => self.ui_transfer_body(ui),
            FilterMode::Selects => self.ui_selects_body(ui),
        }
    }

    /// Lọc & Sao chép: thẻ nguồn + danh sách lọc (cạnh nhau), thẻ đuôi file + hành động + BẮT ĐẦU, rồi log.
    fn ui_transfer_body(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        let lang = self.lang();
        let st = &mut self.tools.filter;
        let busy = st.busy;
        let has_list = !st.transfer.list.trim().is_empty();
        let (mut browse_source, mut browse_list_dir, mut pick_list_file, mut clear_list, mut start) =
            (false, false, false, false, false);

        // Thư mục nguồn (trái) và danh sách lọc (phải) cạnh nhau, cùng thứ tự với luật kéo-thả (nguồn rồi danh sách).
        card(ui, &pal, |ui| {
            ui.columns(2, |cols| {
                let ui = &mut cols[0];
                caption_tip(ui, &pal, tr(lang, "lbl_tr_source"), tooltip(lang, "tt_tr_source"));
                ui.add_space(4.0);
                browse_source = path_row_hint(
                    ui,
                    &pal,
                    "tr_source",
                    &mut st.transfer.source,
                    !busy,
                    tr(lang, "btn_browse"),
                    tr(lang, "ph_tr_source"),
                    |_| {},
                );

                let ui = &mut cols[1];
                caption_tip(ui, &pal, tr(lang, "lbl_tr_list"), tooltip(lang, "tt_tr_list"));
                ui.add_space(4.0);
                browse_list_dir = path_row_hint(
                    ui,
                    &pal,
                    "tr_list",
                    &mut st.transfer.list,
                    !busy,
                    tooltip(lang, "tt_tr_pick_list_dir"),
                    tr(lang, "ph_tr_list"),
                    |ui| {
                        // Vẽ từ phải sang trái: "×" ở ngoài cùng, rồi 📄, rồi 📁 (của hàng).
                        ui.add_enabled_ui(!busy && has_list, |ui| {
                            if icon_button(ui, &pal, "×").on_hover_text(tooltip(lang, "tt_tr_clear_list")).clicked() {
                                clear_list = true;
                            }
                        });
                        ui.add_enabled_ui(!busy, |ui| {
                            if icon_button(ui, &pal, "📄").on_hover_text(tooltip(lang, "tt_tr_pick_txt")).clicked() {
                                pick_list_file = true;
                            }
                        });
                    },
                );
            });

            ui.add_space(10.0);
            // Kiểu khớp chỉ có tác dụng khi có danh sách lọc.
            ui.add_enabled_ui(!busy && has_list, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.add(Label::new(dim(tr(lang, "lbl_tr_match"), &pal)));
                    for mode in MatchMode::ALL {
                        let radio = ui.radio_value(&mut st.transfer.match_mode, mode, tr(lang, mode.label_key()));
                        with_tip(radio, tooltip(lang, "tt_tr_match"));
                    }
                });
            });
        });

        ui.add_space(CARD_GAP);
        card(ui, &pal, |ui| {
            // Đuôi file cần quét: theo hãng, rồi đuôi nhập tay và "gồm cả thư mục con".
            caption(ui, &pal, tr(lang, "lbl_tr_exts"));
            ui.add_space(4.0);
            ui.add_enabled_ui(!busy, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let mut brand = "";
                    for (tick, (ext, name)) in st.transfer.ticks.iter_mut().zip(BRAND_EXTS) {
                        // Mỗi hãng một nhãn; Canon có hai đuôi nên chỉ ghi nhãn ở đuôi đầu.
                        if name != brand {
                            if !brand.is_empty() {
                                ui.add_space(10.0);
                            }
                            ui.add(Label::new(dim(name, &pal)));
                            brand = name;
                        }
                        ui.add(Checkbox::new(tick, ext.to_lowercase()));
                    }
                });
                ui.add_space(2.0);
                ui.horizontal_wrapped(|ui| {
                    ui.add(Label::new(dim(tr(lang, "lbl_tr_custom_exts"), &pal)));
                    small_edit(
                        ui,
                        "tr_custom_exts",
                        &mut st.transfer.custom_exts,
                        180.0,
                        tr(lang, "ph_tr_custom_exts"),
                        !busy,
                    );
                    ui.add_space(8.0);
                    let recursive = ui.add(Checkbox::new(&mut st.transfer.recursive, tr(lang, "chk_tr_recursive")));
                    with_tip(recursive, tooltip(lang, "tt_tr_recursive"));
                });
            });

            // Hành động (kèm nút BẮT ĐẦU ở bên phải, như màn của RAW Preset Toolkit) và cách xử lý trùng tên.
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.add_enabled_ui(!busy, |ui| {
                    ui.add(Label::new(dim(tr(lang, "lbl_tr_action"), &pal)));
                    for action in Action::ALL {
                        let radio = ui.radio_value(&mut st.transfer.action, action, tr(lang, action.label_key()));
                        if action == Action::Move {
                            with_tip(radio, tooltip(lang, "tt_tr_move"));
                        }
                    }
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let response = button(ui, &pal, Tone::Primary, tr(lang, "btn_tr_start"), !busy, 200.0);
                    start = with_tip(response, tooltip(lang, "tt_tr_start")).clicked();
                });
            });
            ui.add_enabled_ui(!busy, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.add(Label::new(dim(tr(lang, "lbl_tr_conflict"), &pal)));
                    for conflict in OnConflict::ALL {
                        let radio =
                            ui.radio_value(&mut st.transfer.on_conflict, conflict, tr(lang, conflict.label_key()));
                        match conflict {
                            OnConflict::Overwrite => with_tip(radio, tooltip(lang, "tt_tr_overwrite")),
                            OnConflict::KeepBoth => with_tip(radio, tooltip(lang, "tt_tr_keep_both")),
                            OnConflict::Skip => radio,
                        };
                    }
                });
            });

            // Dòng trạng thái nằm ngay dưới nút: tiến trình khi đang chạy; sau đó là dòng kết quả (hay lỗi) đầu tiên của
            // log để không phải cuộn xuống log mới biết kết quả; chưa chạy thì nhắc rằng nơi lưu được hỏi sau.
            ui.add_space(10.0);
            if let Some(progress) = &st.progress {
                progress_block(ui, &pal, &progress.text, progress.fraction());
            } else if let Some(line) = st.log.lines().first() {
                ui.add(Label::new(status_text(line, &pal)).truncate());
            } else {
                ui.add(Label::new(dim(tr(lang, "lbl_tr_dest_note"), &pal)).truncate());
            }
        });
        if busy && st.progress.is_none() {
            ui.add_space(8.0);
            ui.horizontal(|ui| busy_indicator(ui, &pal, tr(lang, "lbl_working")));
        }

        ui.add_space(CARD_GAP);
        log_view(ui, &pal, "filter_log", &st.log, log_fill_height(ui), false);

        if browse_source {
            self.browse_dir(BrowseTarget::TransferSource);
        }
        if browse_list_dir {
            self.browse_dir(BrowseTarget::TransferListDir);
        }
        if pick_list_file {
            self.browse_file(BrowseTarget::TransferListFile);
        }
        if clear_list {
            self.tools.filter.transfer.list.clear();
        }
        if start {
            self.click_transfer_start();
        }
    }

    /// Lọc RAW → Selects: ba nút của `_execute_smart_sync`.
    fn ui_selects_body(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        let lang = self.lang();
        let st = &mut self.tools.filter;
        let busy = st.busy;
        let mut sync: Option<SyncMode> = None;

        let browse = project_dir_card(ui, &pal, lang, "filter_dir", &mut st.filter_dir, !busy);

        ui.add_space(12.0);
        card(ui, &pal, |ui| {
            caption(ui, &pal, tr(lang, "f2_title"));
            ui.add_space(10.0);
            // Hai chế độ "theo thư mục" và "tự động quét" cần biết đuôi file của ảnh khách chọn (chế độ TXT thì không).
            ui.add(Label::new(dim(tr(lang, "lbl_filter_exts"), &pal)).wrap());
            ui.add_space(4.0);
            ext_row(ui, &pal, lang, "filter_custom_ext", &mut st.filter_exts, !busy);
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                let width = ((ui.available_width() - ui.spacing().item_spacing.x * 2.0) / 3.0).max(110.0);
                for (mode, label, tip) in [
                    (SyncMode::Folder, "btn_sync_folder", "tt_btn_sync_folder"),
                    (SyncMode::Txt, "btn_sync_txt", "tt_btn_sync_txt"),
                    (SyncMode::Image, "btn_sync_img", "tt_btn_sync_img"),
                ] {
                    let response = button(ui, &pal, Tone::Secondary, tr(lang, label), !busy, width);
                    if with_tip(response, tooltip(lang, tip)).clicked() {
                        sync = Some(mode);
                    }
                }
            });
            if let Some(progress) = &st.progress {
                ui.add_space(12.0);
                progress_block(ui, &pal, &progress.text, progress.fraction());
            }
        });
        if busy && st.progress.is_none() {
            ui.add_space(8.0);
            ui.horizontal(|ui| busy_indicator(ui, &pal, tr(lang, "lbl_working")));
        }

        ui.add_space(12.0);
        log_view(ui, &pal, "filter_log", &st.log, log_fill_height(ui), false);

        if browse {
            self.browse_dir(BrowseTarget::Filter);
        }
        if let Some(mode) = sync {
            self.click_sync(mode);
        }
    }

    /// Khi có file đang được kéo qua cửa sổ (và trang đang nhận kéo-thả): phủ một lớp mờ có viền và dòng chữ "Thả ... vào
    /// đây" lên cả cửa sổ.
    pub(crate) fn ui_drop_overlay(&self, ctx: &Context) {
        if !self.drop_target_active() || ctx.input(|i| i.raw.hovered_files.is_empty()) {
            return;
        }
        let pal = self.pal;
        let rect = ctx.content_rect();
        let painter = ctx.layer_painter(LayerId::new(Order::Foreground, Id::unique("filter_drop_overlay")));
        painter.rect_filled(rect, CornerRadius::ZERO, pal.accent.gamma_multiply(0.14));
        painter.rect_stroke(
            rect.shrink(10.0),
            CornerRadius::same(16),
            Stroke::new(3.0, pal.accent),
            StrokeKind::Inside,
        );
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            tr(self.lang(), "lbl_tr_drop_overlay"),
            font_bold(24.0),
            pal.accent,
        );
    }
}
