//! Chuỗi giao diện cho 3 ngôn ngữ (VI / EN / 中文).
//!
//! Mỗi ngôn ngữ là một hằng `Strings` — thiếu chuỗi nào là compiler báo lỗi ngay.
//! Muốn sửa/dịch lại câu chữ: chỉ cần sửa `vi.rs`, `en.rs`, `zh.rs`.

mod en;
mod format;
mod vi;
mod zh;

use crate::domain::{Lang, Screen};

pub use format::{fill, format_amount, format_cost, format_duration, format_size, time_ago};

pub const APP_NAME: &str = "PeaTools";

pub struct Strings {
    // — Điều hướng —
    pub nav_group: &'static str,
    pub nav_nle_convert: &'static str,
    pub nav_preset: &'static str,
    pub nav_c1_xmp_mix: &'static str,
    pub nav_list: &'static str,
    pub nav_files: &'static str,
    pub nav_cleanup: &'static str,
    pub nav_storage: &'static str,
    pub nav_settings: &'static str,
    // — Mô tả ngắn từng màn hình (List / Files / Dọn dẹp / Dung lượng vẫn là nội dung mock) —
    pub desc_nle_convert: &'static str,
    pub desc_preset: &'static str,
    pub desc_c1_xmp_mix: &'static str,
    pub desc_list: &'static str,
    pub desc_files: &'static str,
    pub desc_cleanup: &'static str,
    pub desc_storage: &'static str,
    pub desc_settings: &'static str,
    // — Tuỳ chỉnh nhanh —
    pub appearance_dark: &'static str,
    pub appearance_light: &'static str,
    // — Thông báo hệ thống —
    pub notices_title: &'static str,
    pub notices_empty: &'static str,
    pub notices_refresh: &'static str,
    pub notices_dismiss: &'static str,
    pub toast_synced: &'static str,
    pub toast_sync_failed: &'static str,
    // — Thời gian tương đối ({n} = số) —
    pub ago_now: &'static str,
    pub ago_minutes: &'static str,
    pub ago_hours: &'static str,
    pub ago_days: &'static str,
    // — Tài khoản —
    pub currency_gold: &'static str,
    pub currency_xu: &'static str,
    pub logout: &'static str,
    pub logout_title: &'static str,
    pub logout_body: &'static str,
    pub cancel: &'static str,
    pub signed_out_title: &'static str,
    pub signed_out_body: &'static str,
    pub signed_out_cta: &'static str,

    // Đăng nhập, cập nhật, lỗi chung
    pub login_email_placeholder: &'static str,
    pub login_password_placeholder: &'static str,
    pub login_remember: &'static str,
    pub login_register: &'static str,
    pub login_retry: &'static str,
    pub login_auto: &'static str,
    pub login_missing: &'static str,
    pub login_rejected: &'static str,
    pub err_network: &'static str,
    pub err_login_required: &'static str,
    pub err_update_required: &'static str,
    pub err_payment_failed: &'static str,
    pub err_unknown: &'static str,
    pub err_read_folder: &'static str,

    // Lọc & Sao chép (logic thật)
    pub log_missing: &'static str,
    pub files_scanning: &'static str,
    pub files_hint_name_only: &'static str,
    pub err_invalid_dir: &'static str,
    pub err_same_dir: &'static str,
    pub err_nothing_scanned: &'static str,
    pub err_list_missing: &'static str,
    pub err_list_not_text: &'static str,
    pub err_list_read: &'static str,
    pub err_list_empty: &'static str,
    pub err_dest: &'static str,
    pub err_source_kept: &'static str,

    // Tuỳ chọn Dọn dẹp
    pub clean_keep_label: &'static str,
    pub clean_keep_newest: &'static str,
    pub clean_strip_suffix: &'static str,
    pub clean_reason_rename: &'static str,

    // Dung lượng (logic thật)
    pub cap_used: &'static str,
    pub cap_extra_ext: &'static str,
    pub cap_limit_too_large: &'static str,
    pub cap_too_big: &'static str,
    pub cap_computing: &'static str,
    pub cap_scanning: &'static str,
    pub cap_explorer_failed: &'static str,
    pub hint_pick_kind: &'static str,
    pub err_no_valid_files: &'static str,

    // Preset & C1 → XMP Mix (logic thật)
    pub err_read_file: &'static str,
    pub err_write_file: &'static str,
    pub err_empty_result: &'static str,
    pub err_bad_name: &'static str,
    pub err_no_server_wb: &'static str,
    pub err_server: &'static str,
    pub err_xml: &'static str,
    pub err_element: &'static str,
    pub err_attribute: &'static str,
    pub err_bad_template: &'static str,
    pub err_too_large: &'static str,
    pub err_batch_send: &'static str,
    pub err_preset_aborted: &'static str,
    pub err_nothing_readable: &'static str,
    pub err_no_sources: &'static str,
    pub preset_sending: &'static str,
    pub conv_failed_title: &'static str,
    pub conv_unsaved_note: &'static str,
    pub conv_save_again: &'static str,
    pub conv_saved_again: &'static str,
    pub mix_choose_output: &'static str,

    // NLE Convert (logic thật)
    pub nle_card_xml: &'static str,
    pub hint_pick_xml: &'static str,
    pub err_nle_capcut: &'static str,
    pub err_nle_xml: &'static str,
    pub nle_reading: &'static str,
    pub nle_saving: &'static str,
    pub nle_result_name: &'static str,
    pub nle_save_failed: &'static str,
    pub nle_why_missing: &'static str,
    pub nle_why_unreadable: &'static str,
    pub nle_why_no_tc: &'static str,
    pub nle_why_no_meta: &'static str,
    pub nle_default_tc: &'static str,
    pub nle_warnings_title: &'static str,
    pub nle_relink_title: &'static str,
    pub nle_relink_original: &'static str,
    pub nle_relink_pick: &'static str,
    pub nle_relink_skip: &'static str,
    pub nle_pick_output_dir: &'static str,
    pub nle_saved_to: &'static str,
    pub err_already_running: &'static str,
    pub update_title: &'static str,
    pub update_body: &'static str,
    pub update_download: &'static str,
    pub update_later: &'static str,
    pub toast_session_expired: &'static str,
    pub toast_autostart_failed: &'static str,
    pub notices_open_link: &'static str,
    // — Chi phí —
    pub cost_free: &'static str,
    pub cost_unit: &'static str,
    // — Thành phần form dùng chung —
    pub btn_browse: &'static str,
    pub path_clear: &'static str,
    pub pick_folder_prompt: &'static str,
    pub pick_file_prompt: &'static str,
    pub param_locked: &'static str,
    pub param_shift_hint: &'static str,
    pub stepper_dec: &'static str,
    pub stepper_inc: &'static str,
    // — Khối chạy tác vụ —
    pub run_ready: &'static str,
    pub run_running: &'static str,
    pub run_dismiss: &'static str,
    pub run_open_folder: &'static str,
    pub run_failed: &'static str,
    pub run_cancelled: &'static str,
    pub done_nle: &'static str,
    pub done_preset_convert: &'static str,
    pub done_preset_adjust: &'static str,
    pub done_mix: &'static str,
    pub report_processed: &'static str,
    pub report_skipped: &'static str,
    pub report_output: &'static str,
    pub report_backup: &'static str,
    pub report_moved_to: &'static str,
    pub report_elapsed: &'static str,
    pub report_items: &'static str,
    // — NLE Convert —
    pub nle_card_formats: &'static str,
    pub nle_swap: &'static str,
    pub nle_card_project: &'static str,
    pub nle_hint_capcut: &'static str,
    pub nle_hint_xml: &'static str,
    pub nle_card_config: &'static str,
    pub nle_fps: &'static str,
    pub nle_fps_invalid: &'static str,
    pub nle_frame_format: &'static str,
    pub nle_relink: &'static str,
    pub nle_run: &'static str,
    pub hint_pick_project: &'static str,
    pub hint_same_format: &'static str,
    // — Preset —
    pub preset_card_mode: &'static str,
    pub preset_card_source: &'static str,
    pub preset_source_lr_c1: &'static str,
    pub preset_source_c1_c1: &'static str,
    pub preset_source_lr_lr: &'static str,
    pub preset_card_offsets: &'static str,
    pub preset_run: &'static str,
    pub hint_pick_source: &'static str,
    pub hint_enable_param: &'static str,
    // — C1 → XMP Mix —
    pub mix_card_cos: &'static str,
    pub mix_cos_placeholder: &'static str,
    pub mix_card_template: &'static str,
    pub mix_template_placeholder: &'static str,
    pub mix_template_invalid: &'static str,
    pub mix_card_params: &'static str,
    pub mix_run: &'static str,
    pub hint_pick_cos: &'static str,
    pub hint_pick_template: &'static str,
    pub hint_pick_param: &'static str,
    // — Cài đặt —
    pub settings_card_account: &'static str,
    pub settings_email: &'static str,
    pub settings_xu_expiry: &'static str,
    pub xu_never: &'static str,
    pub settings_logout: &'static str,
    pub settings_card_system: &'static str,
    pub settings_language: &'static str,
    pub settings_appearance: &'static str,
    pub settings_autostart: &'static str,
    pub settings_tray: &'static str,
    pub settings_tray_note: &'static str,
    pub tray_open: &'static str,
    pub tray_quit: &'static str,
    // — Thành phần form mở rộng —
    pub card_project_dir: &'static str,
    pub project_dir_placeholder: &'static str,
    pub ext_title: &'static str,
    pub ext_select_all: &'static str,
    pub ext_clear_all: &'static str,
    pub ext_all_files: &'static str,
    pub hint_pick_ext: &'static str,
    pub hint_enter_separator: &'static str,
    pub hint_pick_project_dir: &'static str,
    pub done_list: &'static str,
    pub done_transfer: &'static str,
    pub done_scan_junk: &'static str,
    pub done_clean_move: &'static str,
    pub done_clean_delete: &'static str,
    pub done_scan_capacity: &'static str,
    pub rows_more: &'static str,
    // — Bảng thông báo (popover trên chuông) —
    pub notices_new: &'static str,
    // — List —
    pub list_card_format: &'static str,
    pub list_mode_files: &'static str,
    pub list_mode_tree: &'static str,
    pub list_fmt_lines: &'static str,
    pub list_fmt_custom: &'static str,
    pub list_export: &'static str,
    pub list_copy: &'static str,
    pub list_saved_copy: &'static str,
    pub list_saved_file: &'static str,
    pub list_save_failed: &'static str,
    pub list_no_match: &'static str,
    pub list_default_name: &'static str,
    pub list_tree_default_name: &'static str,
    // — Files —
    pub files_source_placeholder: &'static str,
    pub files_card_filter: &'static str,
    pub files_filter_placeholder: &'static str,
    pub files_pick_txt: &'static str,
    pub files_pick_folder: &'static str,
    pub files_tag_txt: &'static str,
    pub files_tag_folder: &'static str,
    pub files_filter_invalid: &'static str,
    pub files_exact_ext: &'static str,
    pub files_card_ext: &'static str,
    pub files_on_conflict: &'static str,
    pub files_conflict_overwrite: &'static str,
    pub files_conflict_skip: &'static str,
    pub files_conflict_rename: &'static str,
    pub files_mode_copy: &'static str,
    pub files_mode_move: &'static str,
    pub files_move_warning: &'static str,
    pub files_start: &'static str,
    pub files_dest_prompt: &'static str,
    pub files_log_status: &'static str,
    pub files_log_name: &'static str,
    pub files_log_detail: &'static str,
    pub files_log_size: &'static str,
    pub log_copied: &'static str,
    pub log_moved: &'static str,
    pub log_overwritten: &'static str,
    pub log_renamed: &'static str,
    pub log_skipped: &'static str,
    pub log_failed: &'static str,
    // — Dọn dẹp —
    pub clean_card_kind: &'static str,
    pub clean_kind_sidecar: &'static str,
    pub clean_kind_nonraw: &'static str,
    pub clean_kind_dupes: &'static str,
    pub clean_desc_sidecar: &'static str,
    pub clean_desc_nonraw: &'static str,
    pub clean_desc_dupes: &'static str,
    pub clean_scan: &'static str,
    pub clean_move: &'static str,
    pub clean_delete: &'static str,
    pub clean_card_results: &'static str,
    pub clean_results_initial: &'static str,
    pub clean_results_none: &'static str,
    pub clean_select_all: &'static str,
    pub clean_selected: &'static str,
    pub clean_reason_sidecar: &'static str,
    pub clean_reason_nonraw: &'static str,
    pub clean_reason_dupe: &'static str,
    pub clean_delete_title: &'static str,
    pub clean_delete_body: &'static str,
    pub hint_select_files: &'static str,
    // — Dung lượng —
    pub cap_card_sources: &'static str,
    pub cap_add_folder: &'static str,
    pub cap_remove: &'static str,
    pub cap_sources_empty: &'static str,
    pub cap_kind_folder: &'static str,
    pub cap_kind_video: &'static str,
    pub cap_kind_photo: &'static str,
    pub cap_mode_combo: &'static str,
    pub cap_mode_combo_desc: &'static str,
    pub cap_mode_seq: &'static str,
    pub cap_from: &'static str,
    pub cap_limit: &'static str,
    pub cap_limit_invalid: &'static str,
    pub cap_scan: &'static str,
    pub cap_explorer: &'static str,
    pub cap_explorer_done: &'static str,
    pub cap_results_none: &'static str,
    pub cap_summary: &'static str,
    pub cap_selected_count: &'static str,
    pub cap_start_missing: &'static str,
    pub hint_add_source: &'static str,
}

impl Strings {
    pub fn nav_label(&self, screen: Screen) -> &'static str {
        match screen {
            Screen::NleConvert => self.nav_nle_convert,
            Screen::Preset => self.nav_preset,
            Screen::C1XmpMix => self.nav_c1_xmp_mix,
            Screen::List => self.nav_list,
            Screen::Files => self.nav_files,
            Screen::Cleanup => self.nav_cleanup,
            Screen::Storage => self.nav_storage,
            Screen::Settings => self.nav_settings,
        }
    }

    pub fn screen_desc(&self, screen: Screen) -> &'static str {
        match screen {
            Screen::NleConvert => self.desc_nle_convert,
            Screen::Preset => self.desc_preset,
            Screen::C1XmpMix => self.desc_c1_xmp_mix,
            Screen::List => self.desc_list,
            Screen::Files => self.desc_files,
            Screen::Cleanup => self.desc_cleanup,
            Screen::Storage => self.desc_storage,
            Screen::Settings => self.desc_settings,
        }
    }
}

pub fn strings(lang: Lang) -> &'static Strings {
    match lang {
        Lang::En => &en::STRINGS,
        Lang::Vi => &vi::STRINGS,
        Lang::Zh => &zh::STRINGS,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_has_labels_for_every_screen() {
        for lang in Lang::ALL {
            let t = strings(lang);
            for screen in Screen::ALL {
                assert!(!t.nav_label(screen).is_empty(), "{lang:?} {screen:?} label");
                assert!(
                    !t.screen_desc(screen).is_empty(),
                    "{lang:?} {screen:?} desc"
                );
            }
        }
    }

    #[test]
    fn placeholders_survive_translation() {
        for lang in Lang::ALL {
            let t = strings(lang);
            for pattern in [
                t.ago_minutes,
                t.ago_hours,
                t.ago_days,
                t.report_items,
                t.rows_more,
            ] {
                assert!(pattern.contains("{n}"), "{lang:?}: {pattern}");
            }
        }
    }
}
