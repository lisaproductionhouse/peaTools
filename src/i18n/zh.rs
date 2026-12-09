use super::Strings;

pub static STRINGS: Strings = Strings {
    // — Điều hướng —
    nav_group: "功能",
    nav_nle_convert: "NLE 转换",
    nav_preset: "预设",
    nav_c1_xmp_mix: "C1 → XMP 混合",
    nav_list: "列表",
    nav_files: "文件",
    nav_cleanup: "清理",
    nav_storage: "存储空间",
    nav_settings: "设置",

    // — Mô tả ngắn từng màn hình (List / Files / Dọn dẹp / Dung lượng vẫn là nội dung mock) —
    desc_nle_convert: "在不同的视频剪辑软件之间转换工程数据。",
    desc_preset: "转换预设，或批量对预设参数进行补偿调整。",
    desc_c1_xmp_mix: "从每个 Capture One 的 .cos 文件提取参数，混合到一个 XMP 模板中，并为每张照片批量导出独立的 .xmp 文件。",
    desc_list: "浏览项目与任务列表。",
    desc_files: "管理输入与输出文件。",
    desc_cleanup: "清理临时文件和不再使用的数据。",
    desc_storage: "查看存储空间使用情况。",
    desc_settings: "软件信息与系统设置。",

    // — Tuỳ chỉnh nhanh —
    appearance_dark: "深色",
    appearance_light: "浅色",

    // — Thông báo hệ thống —
    notices_title: "系统通知",
    notices_empty: "暂时没有通知。",
    notices_refresh: "刷新",
    notices_dismiss: "关闭通知",
    toast_synced: "已从服务器更新价格与通知。",
    toast_sync_failed: "无法与服务器同步。",

    // — Thời gian tương đối ({n} = số) —
    ago_now: "刚刚",
    ago_minutes: "{n} 分钟前",
    ago_hours: "{n} 小时前",
    ago_days: "{n} 天前",

    // — Tài khoản —
    account_balance: "余额",
    currency_gold: "Gold",
    currency_xu: "Xu",
    logout: "退出登录",
    logout_title: "退出 PeaTools 登录？",
    logout_body: "需要重新登录才能继续使用各项功能。",
    cancel: "取消",
    signed_out_title: "你已退出登录",
    signed_out_body: "请重新登录以继续使用 PeaTools。",
    signed_out_cta: "重新登录（模拟）",

    // — Chi phí —
    cost_free: "免费",
    cost_unit: "Gold/Xu",

    // — Màn hình chưa làm (placeholder) —
    workspace_title: "工作区",
    workspace_body: "此界面的详细功能将在后续部分补充。",

    // — Thành phần form dùng chung —
    btn_browse: "浏览…",
    path_clear: "清除",
    pick_folder_prompt: "选择文件夹",
    pick_file_prompt: "选择文件",
    param_col_name: "参数",
    param_col_value: "补偿",
    param_locked: "不适用",
    param_shift_hint: "提示：按住 Shift 点击 − / + 可一次跳 10 档。",
    stepper_dec: "减少",
    stepper_inc: "增加",

    // — Khối chạy tác vụ —
    run_cost: "每次运行费用",
    run_ready: "已就绪，可以运行。",
    run_running: "处理中…",
    run_dismiss: "关闭",
    run_open_folder: "打开文件夹",
    run_failed: "处理失败",
    run_cancelled: "任务已取消。",
    done_nle: "工程转换完成。",
    done_preset_convert: "预设已转换为 Capture One。",
    done_preset_adjust: "已对文件应用参数补偿。",
    done_mix: "已混合并导出 XMP 文件。",
    report_processed: "已处理",
    report_skipped: "已跳过",
    report_output: "输出文件夹",
    report_backup: "备份",
    report_elapsed: "耗时",
    report_items: "{n} 项",

    // — NLE Convert —
    nle_card_formats: "转换格式",
    nle_card_formats_desc: "选择源软件和目标软件。",
    nle_source: "源",
    nle_target: "目标",
    nle_swap: "交换源和目标",
    nle_card_project: "工程文件夹",
    nle_project_placeholder: "尚未选择工程文件夹",
    nle_hint_capcut: "请选择 CapCut 工程文件夹，即包含 draft_content.json 的文件夹。",
    nle_hint_xml: "请选择包含工程 XML 文件的文件夹。",
    nle_card_config: "配置",
    nle_fps: "工程帧率 (FPS)",
    nle_fps_hint: "可直接输入，或在下方快速选择。",
    nle_fps_invalid: "帧率无效（1 到 240）。",
    nle_frame_format: "帧格式",
    nle_frame_hint: "NDF：非丢帧 · DF：丢帧",
    nle_relink: "重新链接视频路径",
    nle_relink_hint: "自动更新目标工程中的视频文件路径。",
    nle_run: "开始转换",
    hint_pick_project: "请先选择工程文件夹。",
    hint_same_format: "源和目标不能相同。",

    // — Preset —
    preset_card_mode: "模式",
    preset_card_mode_desc: "选择预设的处理方式。",
    preset_card_source: "源文件夹",
    preset_source_placeholder: "尚未选择源文件夹",
    preset_note_lr_c1: "将 Lightroom/Photoshop 预设转换为 Capture One（自动识别 .xmp 和 .lrtemplate）。",
    preset_note_c1_c1: "直接对 .cos 文件进行补偿调整（自动将原文件备份到 backup_...）。",
    preset_note_lr_lr: "直接对 .xmp 文件进行补偿调整（自动将原文件备份到 backup_...）。",
    preset_card_offsets: "参数补偿 (+/-)",
    preset_offsets_hint: "勾选需要补偿的参数，再用 − / + 调整。",
    preset_run: "开始处理",
    hint_pick_source: "请先选择源文件夹。",
    hint_enable_param: "请至少启用一项参数补偿。",

    // — C1 → XMP Mix —
    mix_card_sources: "数据来源",
    mix_cos_folder: "Capture One 文件夹 (.cos)",
    mix_cos_placeholder: "尚未选择 .cos 文件夹",
    mix_template: "XMP 预设模板 (.xmp)",
    mix_template_placeholder: "尚未选择 XMP 模板",
    mix_template_invalid: "所选文件不是 .xmp。",
    mix_card_params: "提取参数与补偿 (+/-)",
    mix_params_hint: "勾选要从 .cos 提取的参数；用 − / + 追加补偿。",
    mix_run: "混合并导出 XMP",
    hint_pick_cos: "请先选择 .cos 文件夹。",
    hint_pick_template: "请先选择 XMP 模板。",
    hint_pick_param: "请至少选择一项要提取的参数。",

    // — Cài đặt —
    settings_card_account: "账户信息",
    settings_email: "邮箱",
    settings_xu_expiry: "Xu 到期时间",
    xu_never: "永不过期",
    settings_logout: "退出登录",
    settings_card_system: "系统设置",
    settings_language: "语言",
    settings_appearance: "界面主题",
    settings_autostart: "随 Windows 启动",
    settings_autostart_hint: "登录 Windows 时自动打开 PeaTools。",
    settings_tray: "关闭窗口时最小化到托盘",
    settings_tray_hint: "点击关闭按钮时隐藏到系统托盘，而不是退出。",
    settings_mock_note: "以上两项目前仅保存在应用内（模拟），尚未影响系统。",
};
