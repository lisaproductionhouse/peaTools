use super::Strings;

pub static STRINGS: Strings = Strings {
    // — Điều hướng —
    nav_group: "Chức năng",
    nav_nle_convert: "NLE Convert",
    nav_preset: "Preset",
    nav_c1_xmp_mix: "C1 → XMP Mix",
    nav_list: "List",
    nav_files: "Files",
    nav_cleanup: "Dọn dẹp",
    nav_storage: "Dung lượng",
    nav_settings: "Cài đặt",

    // — Mô tả ngắn từng màn hình (List / Files / Dọn dẹp / Dung lượng vẫn là nội dung mock) —
    desc_nle_convert: "Chuyển đổi dữ liệu dự án giữa các phần mềm dựng phim.",
    desc_preset: "Chuyển đổi preset hoặc chỉnh bù trừ thông số hàng loạt.",
    desc_c1_xmp_mix: "Trích xuất thông số từ từng file .cos của Capture One, trộn vào một file XMP mẫu và xuất hàng loạt file .xmp riêng cho từng ảnh.",
    desc_list: "Danh sách các mục và tác vụ.",
    desc_files: "Quản lý tệp đầu vào và đầu ra.",
    desc_cleanup: "Dọn dẹp tệp tạm và dữ liệu không còn dùng.",
    desc_storage: "Theo dõi dung lượng đang sử dụng.",
    desc_settings: "Thông tin phần mềm và cài đặt hệ thống.",

    // — Tuỳ chỉnh nhanh —
    appearance_dark: "Tối",
    appearance_light: "Sáng",

    // — Thông báo hệ thống —
    notices_title: "Thông báo hệ thống",
    notices_empty: "Hiện không có thông báo nào.",
    notices_refresh: "Làm mới",
    notices_dismiss: "Ẩn thông báo",
    toast_synced: "Đã cập nhật bảng giá và thông báo từ máy chủ.",
    toast_sync_failed: "Không thể đồng bộ với máy chủ.",

    // — Thời gian tương đối ({n} = số) —
    ago_now: "Vừa xong",
    ago_minutes: "{n} phút trước",
    ago_hours: "{n} giờ trước",
    ago_days: "{n} ngày trước",

    // — Tài khoản —
    account_balance: "Số dư",
    currency_gold: "Gold",
    currency_xu: "Xu",
    logout: "Đăng xuất",
    logout_title: "Đăng xuất khỏi PeaTools?",
    logout_body: "Bạn cần đăng nhập lại để tiếp tục sử dụng các chức năng.",
    cancel: "Huỷ",
    signed_out_title: "Bạn đã đăng xuất",
    signed_out_body: "Đăng nhập lại để tiếp tục sử dụng PeaTools.",
    signed_out_cta: "Đăng nhập lại (mock)",

    // — Chi phí —
    cost_free: "MIỄN PHÍ",
    cost_unit: "Gold/Xu",

    // — Màn hình chưa làm (placeholder) —
    workspace_title: "Khu vực làm việc",
    workspace_body: "Giao diện chi tiết của màn hình này sẽ được bổ sung ở các phần tiếp theo.",

    // — Thành phần form dùng chung —
    btn_browse: "Chọn…",
    path_clear: "Bỏ chọn",
    pick_folder_prompt: "Chọn thư mục",
    pick_file_prompt: "Chọn tệp",
    param_col_name: "Thông số",
    param_col_value: "Bù trừ",
    param_locked: "Không áp dụng",
    param_shift_hint: "Mẹo: giữ Shift khi bấm − / + để nhảy 10 nấc.",
    stepper_dec: "Giảm",
    stepper_inc: "Tăng",

    // — Khối chạy tác vụ —
    run_cost: "Chi phí mỗi lượt",
    run_ready: "Đã sẵn sàng để chạy.",
    run_running: "Đang xử lý…",
    run_dismiss: "Đóng",
    run_open_folder: "Mở thư mục",
    run_failed: "Xử lý thất bại",
    run_cancelled: "Đã huỷ tác vụ.",
    done_nle: "Đã chuyển đổi dự án.",
    done_preset_convert: "Đã chuyển preset sang Capture One.",
    done_preset_adjust: "Đã bù trừ thông số cho các file.",
    done_mix: "Đã trộn và xuất các file XMP.",
    report_processed: "Đã xử lý",
    report_skipped: "Bỏ qua",
    report_output: "Thư mục kết quả",
    report_backup: "Bản sao lưu",
    report_elapsed: "Thời gian",
    report_items: "{n} mục",

    // — NLE Convert —
    nle_card_formats: "Định dạng chuyển đổi",
    nle_card_formats_desc: "Chọn phần mềm nguồn và phần mềm đích.",
    nle_source: "Nguồn",
    nle_target: "Đích",
    nle_swap: "Đổi chỗ Nguồn và Đích",
    nle_card_project: "Thư mục Project",
    nle_project_placeholder: "Chưa chọn thư mục Project",
    nle_hint_capcut: "Chọn thư mục project CapCut — thư mục chứa file draft_content.json.",
    nle_hint_xml: "Chọn thư mục chứa file XML của dự án.",
    nle_card_config: "Cấu hình",
    nle_fps: "Project FPS",
    nle_fps_hint: "Nhập số hoặc chọn nhanh một giá trị bên dưới.",
    nle_fps_invalid: "FPS không hợp lệ (từ 1 đến 240).",
    nle_frame_format: "Định dạng Frame",
    nle_frame_hint: "NDF: Non-Drop Frame · DF: Drop Frame",
    nle_relink: "Relink đường dẫn Video",
    nle_relink_hint: "Tự cập nhật đường dẫn file video trong dự án đích.",
    nle_run: "CHUYỂN ĐỔI",
    hint_pick_project: "Chọn thư mục Project để tiếp tục.",
    hint_same_format: "Nguồn và Đích phải khác nhau.",

    // — Preset —
    preset_card_mode: "Chế độ",
    preset_card_mode_desc: "Chọn kiểu xử lý preset.",
    preset_card_source: "Thư mục nguồn",
    preset_source_placeholder: "Chưa chọn thư mục nguồn",
    preset_note_lr_c1: "Chuyển Preset Lightroom/Photoshop sang Capture One (tự nhận diện .xmp và .lrtemplate).",
    preset_note_c1_c1: "Chỉnh bù trừ trực tiếp các file .cos (tự sao lưu bản gốc vào backup_...).",
    preset_note_lr_lr: "Chỉnh bù trừ trực tiếp các file .xmp (tự sao lưu bản gốc vào backup_...).",
    preset_card_offsets: "Thông số bù trừ (+/-)",
    preset_offsets_hint: "Tích chọn thông số cần bù trừ rồi dùng − / + để chỉnh.",
    preset_run: "BẮT ĐẦU XỬ LÝ",
    hint_pick_source: "Chọn thư mục nguồn để tiếp tục.",
    hint_enable_param: "Hãy bật ít nhất một thông số bù trừ.",

    // — C1 → XMP Mix —
    mix_card_sources: "Nguồn dữ liệu",
    mix_cos_folder: "Thư mục Capture One (.cos)",
    mix_cos_placeholder: "Chưa chọn thư mục .cos",
    mix_template: "Preset XMP mẫu (.xmp)",
    mix_template_placeholder: "Chưa chọn file XMP mẫu",
    mix_template_invalid: "File đã chọn không phải .xmp.",
    mix_card_params: "Thông số trích xuất & bù trừ (+/-)",
    mix_params_hint: "Tích chọn thông số muốn lấy từ .cos; dùng − / + để bù trừ thêm.",
    mix_run: "TRỘN & XUẤT XMP",
    hint_pick_cos: "Chọn thư mục .cos để tiếp tục.",
    hint_pick_template: "Chọn file XMP mẫu để tiếp tục.",
    hint_pick_param: "Hãy chọn ít nhất một thông số để trích xuất.",

    // — Cài đặt —
    settings_card_account: "Thông tin tài khoản",
    settings_email: "Email",
    settings_xu_expiry: "Xu hết hạn vào",
    xu_never: "Không giới hạn",
    settings_logout: "ĐĂNG XUẤT",
    settings_card_system: "Cài đặt hệ thống",
    settings_language: "Ngôn ngữ",
    settings_appearance: "Giao diện",
    settings_autostart: "Khởi động cùng Windows",
    settings_autostart_hint: "Tự mở PeaTools khi bạn đăng nhập Windows.",
    settings_tray: "Thu nhỏ xuống Traybar khi bấm tắt",
    settings_tray_hint: "Bấm nút đóng cửa sổ sẽ ẩn ứng dụng xuống khay hệ thống thay vì thoát.",
    settings_mock_note: "Hai tuỳ chọn trên hiện mới được lưu trong ứng dụng (mock), chưa tác động lên hệ thống.",
};
