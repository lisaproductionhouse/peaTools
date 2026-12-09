use super::Strings;

pub static STRINGS: Strings = Strings {
    // — Điều hướng —
    nav_group: "Features",
    nav_nle_convert: "NLE Convert",
    nav_preset: "Preset",
    nav_c1_xmp_mix: "C1 → XMP Mix",
    nav_list: "List",
    nav_files: "Files",
    nav_cleanup: "Cleanup",
    nav_storage: "Storage",
    nav_settings: "Settings",

    // — Mô tả ngắn từng màn hình (List / Files / Dọn dẹp / Dung lượng vẫn là nội dung mock) —
    desc_nle_convert: "Convert project data between video editing software.",
    desc_preset: "Convert presets or batch-adjust their parameters with offsets.",
    desc_c1_xmp_mix: "Extract values from each Capture One .cos file, mix them into a template XMP and export one .xmp per photo.",
    desc_list: "Browse items and tasks.",
    desc_files: "Manage input and output files.",
    desc_cleanup: "Clean up temporary files and unused data.",
    desc_storage: "Track storage usage.",
    desc_settings: "App information and system settings.",

    // — Tuỳ chỉnh nhanh —
    appearance_dark: "Dark",
    appearance_light: "Light",

    // — Thông báo hệ thống —
    notices_title: "System notices",
    notices_empty: "No notices right now.",
    notices_refresh: "Refresh",
    notices_dismiss: "Dismiss",
    toast_synced: "Pricing and notices updated from the server.",
    toast_sync_failed: "Couldn't sync with the server.",

    // — Thời gian tương đối ({n} = số) —
    ago_now: "Just now",
    ago_minutes: "{n} min ago",
    ago_hours: "{n} h ago",
    ago_days: "{n} d ago",

    // — Tài khoản —
    account_balance: "Balance",
    currency_gold: "Gold",
    currency_xu: "Xu",
    logout: "Sign out",
    logout_title: "Sign out of PeaTools?",
    logout_body: "You'll need to sign in again to keep using the tools.",
    cancel: "Cancel",
    signed_out_title: "You're signed out",
    signed_out_body: "Sign in again to continue using PeaTools.",
    signed_out_cta: "Sign in again (mock)",

    // — Chi phí —
    cost_free: "FREE",
    cost_unit: "Gold/Xu",

    // — Màn hình chưa làm (placeholder) —
    workspace_title: "Workspace",
    workspace_body: "The detailed UI for this screen will be added in the next parts.",

    // — Thành phần form dùng chung —
    btn_browse: "Browse…",
    path_clear: "Clear",
    pick_folder_prompt: "Select a folder",
    pick_file_prompt: "Select a file",
    param_col_name: "Parameter",
    param_col_value: "Offset",
    param_locked: "Not applicable",
    param_shift_hint: "Tip: hold Shift while clicking − / + to jump 10 steps.",
    stepper_dec: "Decrease",
    stepper_inc: "Increase",

    // — Khối chạy tác vụ —
    run_cost: "Cost per run",
    run_ready: "Ready to run.",
    run_running: "Processing…",
    run_dismiss: "Dismiss",
    run_open_folder: "Open folder",
    run_failed: "Processing failed",
    run_cancelled: "Task cancelled.",
    done_nle: "Project converted.",
    done_preset_convert: "Presets converted to Capture One.",
    done_preset_adjust: "Offsets applied to the files.",
    done_mix: "XMP files mixed and exported.",
    report_processed: "Processed",
    report_skipped: "Skipped",
    report_output: "Output folder",
    report_backup: "Backup",
    report_elapsed: "Elapsed",
    report_items: "{n} items",

    // — NLE Convert —
    nle_card_formats: "Conversion formats",
    nle_card_formats_desc: "Pick the source and target software.",
    nle_source: "Source",
    nle_target: "Target",
    nle_swap: "Swap source and target",
    nle_card_project: "Project folder",
    nle_project_placeholder: "No project folder selected",
    nle_hint_capcut: "Pick the CapCut project folder — the one that contains draft_content.json.",
    nle_hint_xml: "Pick the folder that contains the project's XML file.",
    nle_card_config: "Configuration",
    nle_fps: "Project FPS",
    nle_fps_hint: "Type a value or pick one below.",
    nle_fps_invalid: "Invalid FPS (1 to 240).",
    nle_frame_format: "Frame format",
    nle_frame_hint: "NDF: Non-Drop Frame · DF: Drop Frame",
    nle_relink: "Relink video paths",
    nle_relink_hint: "Update the video file paths inside the target project.",
    nle_run: "CONVERT",
    hint_pick_project: "Select a project folder to continue.",
    hint_same_format: "Source and target must be different.",

    // — Preset —
    preset_card_mode: "Mode",
    preset_card_mode_desc: "Choose how presets are processed.",
    preset_card_source: "Source folder",
    preset_source_placeholder: "No source folder selected",
    preset_note_lr_c1: "Converts Lightroom/Photoshop presets to Capture One (auto-detects .xmp and .lrtemplate).",
    preset_note_c1_c1: "Applies offsets directly to .cos files (originals are backed up to backup_...).",
    preset_note_lr_lr: "Applies offsets directly to .xmp files (originals are backed up to backup_...).",
    preset_card_offsets: "Offsets (+/-)",
    preset_offsets_hint: "Tick the parameters to offset, then adjust them with − / +.",
    preset_run: "START PROCESSING",
    hint_pick_source: "Select a source folder to continue.",
    hint_enable_param: "Enable at least one offset.",

    // — C1 → XMP Mix —
    mix_card_sources: "Inputs",
    mix_cos_folder: "Capture One folder (.cos)",
    mix_cos_placeholder: "No .cos folder selected",
    mix_template: "Template XMP preset (.xmp)",
    mix_template_placeholder: "No template XMP selected",
    mix_template_invalid: "The selected file is not an .xmp.",
    mix_card_params: "Extracted parameters & offsets (+/-)",
    mix_params_hint: "Tick the parameters to take from the .cos; use − / + for an extra offset.",
    mix_run: "MIX & EXPORT XMP",
    hint_pick_cos: "Select the .cos folder to continue.",
    hint_pick_template: "Select the template XMP to continue.",
    hint_pick_param: "Select at least one parameter to extract.",

    // — Cài đặt —
    settings_card_account: "Account",
    settings_email: "Email",
    settings_xu_expiry: "Xu expire on",
    xu_never: "No expiry",
    settings_logout: "SIGN OUT",
    settings_card_system: "System settings",
    settings_language: "Language",
    settings_appearance: "Appearance",
    settings_autostart: "Start with Windows",
    settings_autostart_hint: "Open PeaTools automatically when you sign in to Windows.",
    settings_tray: "Minimize to tray when closing",
    settings_tray_hint: "Closing the window hides the app in the system tray instead of quitting.",
    settings_mock_note: "The two options above are only stored inside the app (mock) and don't affect the system yet.",
};
