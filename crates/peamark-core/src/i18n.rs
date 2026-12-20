//! Đa ngôn ngữ VI / EN / CN.
//!
//! Các khoá giữ nguyên tên và nội dung của `self.i18n` / `self.tt_dict` bên Python. Khác biệt có chủ ý:
//! - Nhãn tab không còn emoji và khoảng trắng đệm (giao diện mới tự vẽ biểu tượng); nhãn tab "Cài đặt" bản EN/CN
//!   trước đây ghi nhầm là "License" nay là "Settings" / "设置".
//! - Các chuỗi vốn gõ cứng tiếng Việt trong code (hộp thoại cập nhật, trừ phí, kết nối...) được đưa vào bảng và có
//!   bản EN/CN mới (nhóm "Bổ sung bản Rust").
//!
//! Thiếu khoá thì trả về chính khoá (như `self.i18n.get(key, {}).get(lang, key)`).

use std::{collections::HashMap, sync::OnceLock};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Lang {
    #[default]
    Vi,
    En,
    Cn,
}

impl Lang {
    pub const ALL: [Lang; 3] = [Lang::Vi, Lang::En, Lang::Cn];

    /// Mã lưu trong config và gửi lên server (`lang`): "VI" / "EN" / "CN".
    pub fn code(self) -> &'static str {
        match self {
            Lang::Vi => "VI",
            Lang::En => "EN",
            Lang::Cn => "CN",
        }
    }

    /// Mã lạ thì về tiếng Việt (như `lang_map.get(self.lang, "Tiếng Việt")`).
    pub fn from_code(s: &str) -> Lang {
        match s {
            "EN" => Lang::En,
            "CN" => Lang::Cn,
            _ => Lang::Vi,
        }
    }

    pub fn native_name(self) -> &'static str {
        match self {
            Lang::Vi => "Tiếng Việt",
            Lang::En => "English",
            Lang::Cn => "中文",
        }
    }

    fn index(self) -> usize {
        match self {
            Lang::Vi => 0,
            Lang::En => 1,
            Lang::Cn => 2,
        }
    }
}

macro_rules! t {
    ($k:expr, $vi:expr, $en:expr, $cn:expr) => {
        ($k, [$vi, $en, $cn])
    };
}

static TEXTS: &[(&str, [&str; 3])] = &[
    // ---- Nhãn tab / điều hướng ----
    t!("tab_opt", "Dung lượng", "Space", "空间"),
    t!("tab_clean", "Dọn dẹp", "Clean Up", "清理"),
    t!("tab_list", "Tạo list", "Create List", "创建列表"),
    t!("tab_tools", "Lọc file", "Filter", "过滤"),
    t!("tab_preset", "Preset", "Preset", "预设"),
    t!("tab_c1_xmp", "C1 → XMP Mix", "C1 → XMP Mix", "C1 → XMP Mix"),
    t!("tab_nle", "NLE Convert", "NLE Convert", "NLE 转换"),
    t!("tab_about", "Cài đặt", "Settings", "设置"),
    // ---- Tab Dung lượng ----
    t!("btn_toggle_seq", "Lần lượt", "Sequential", "顺序"),
    t!("btn_toggle_knap", "Tổ hợp", "Smart Combine", "智能组合"),
    t!("chk_dir", "Folder", "Directory", "文件夹"),
    t!("chk_vid", "Video", "Video", "视频"),
    t!("chk_raw", "RAW", "RAW", "RAW"),
    t!("chk_img", "Ảnh", "Image", "图片"),
    t!("lbl_minus", "Dùng:", "Used:", "减去: -"),
    t!("lbl_limit", "/", "/", "/"),
    t!("ph_start_file", "Từ", "From", "从"),
    t!("btn_scan_opt", "QUÉT & TÍNH TOÁN", "SCAN & CALC", "扫描和计算"),
    t!("btn_open_exp", "MỞ EXPLORER & CHỌN", "OPEN EXPLORER", "打开资源管理器"),
    // ---- Tab Dọn dẹp ----
    t!("rad_sidecar", "Sidecar lẻ", "Orphaned Sidecar", "孤立的Sidecar"),
    t!("rad_nonraw", "Ảnh NON-RAW", "NON-RAW Images", "非RAW图像"),
    t!("rad_dup", "Ảnh trùng", "Duplicate Images", "重复图片"),
    t!("chk_dup_newest", "Giữ file sửa cuối", "Keep newest", "保留最新"),
    t!("chk_dup_rename", "Xóa đuôi thừa", "Remove suffixes", "删除后缀"),
    t!("lbl_keep", "Giữ lại:", "Keep:", "保留:"),
    t!("btn_scan_clean", "QUÉT", "SCAN", "扫描"),
    t!("btn_trash", "DỜI VÀO TRASH", "MOVE TO TRASH", "移至 Trash"),
    t!("btn_delete", "XÓA VĨNH VIỄN", "DELETE PERM", "永久删除"),
    // ---- Tab Tạo list và tab Lọc file (bản Python gộp hai tab này làm một; bản này mỗi tab riêng thư mục và lựa chọn đuôi file) ----
    t!("f1_title", "Tạo danh sách file", "Create file list", "创建文件列表"),
    // Hai nút của tab Tạo list: XUẤT .TXT (nút TẠO LIST của bản Python) và SAO CHÉP (chép vào clipboard).
    t!("btn_list", "XUẤT .TXT", "EXPORT .TXT", "导出 .TXT"),
    t!("btn_copy_list", "SAO CHÉP", "COPY", "复制"),
    // Cách xuất của tab Tạo list: "Kiểu xuất" (danh sách file hay cây thư mục) rồi "Định dạng danh sách" (dấu phân cách tự
    // điền hay xuống dòng; chỉ dùng cho danh sách file).
    t!("lbl_list_mode", "Kiểu xuất", "Export type", "导出类型"),
    t!("opt_list_mode_files", "Danh sách file", "File list", "文件列表"),
    t!("opt_list_mode_tree", "Cây thư mục", "Folder tree", "目录树"),
    t!("lbl_list_format", "Định dạng danh sách", "List format", "列表格式"),
    t!("opt_list_separator", "Dấu phân cách", "Separator", "分隔符"),
    t!("ph_list_separator", "ký tự", "text", "字符"),
    t!("opt_list_newline", "Xuống dòng", "Line break", "换行"),
    // ---- Tab Lọc file: "Lọc & Sao chép" (học theo màn "Quản lý & Sao chép File RAW" của RAW Preset Toolkit) ----
    t!(
        "lbl_tr_source",
        "Thư mục nguồn (chứa file cần lọc)",
        "Source folder (the files to filter)",
        "源文件夹（待过滤的文件）"
    ),
    t!("ph_tr_source", "Chọn hoặc kéo-thả thư mục vào đây", "Pick or drop a folder here", "选择或拖放文件夹到此处"),
    t!("lbl_tr_list", "Danh sách lọc (tuỳ chọn)", "Filter list (optional)", "过滤列表（可选）"),
    t!(
        "ph_tr_list",
        "Bỏ trống: lấy mọi file khớp đuôi",
        "Empty: take every matching file",
        "留空：取所有符合扩展名的文件"
    ),
    t!("lbl_tr_match", "Kiểu khớp khi lọc theo danh sách", "How to match the list", "列表匹配方式"),
    t!(
        "opt_tr_match_exact",
        "Khớp 100% cả tên lẫn đuôi file",
        "Exact: name and extension must both match",
        "完全匹配：文件名和扩展名都必须一致"
    ),
    t!(
        "opt_tr_match_name",
        "Chỉ cần trùng tên file (bỏ qua đuôi)",
        "Name only (ignore the extension)",
        "仅文件名相同（忽略扩展名）"
    ),
    t!("lbl_tr_exts", "Đuôi file cần quét", "File extensions to scan", "要扫描的文件扩展名"),
    // Hàng chọn đuôi file dùng chung của hai tab Lọc file và Tạo list: "Tất cả", các ô tick `QUICK_EXTS`, ô "Đuôi khác".
    t!("chk_all_exts", "Tất cả", "All", "全部"),
    t!("lbl_custom_exts", "Đuôi khác:", "Other:", "其他扩展名："),
    t!("ph_custom_exts", "vd: cr2, mov, .txt", "e.g. cr2, mov, .txt", "例如：cr2, mov, .txt"),
    t!("chk_tr_recursive", "Gồm cả thư mục con", "Include subfolders", "包含子文件夹"),
    t!("lbl_tr_action", "Hành động:", "Action:", "操作："),
    t!("opt_tr_copy", "Sao chép (Copy)", "Copy", "复制 (Copy)"),
    t!("opt_tr_move", "Di chuyển (Move)", "Move", "移动 (Move)"),
    t!(
        "lbl_tr_conflict",
        "Nếu trùng tên ở đích:",
        "If the name already exists at the destination:",
        "如果目标位置已有同名文件："
    ),
    t!("opt_tr_overwrite", "Ghi đè", "Overwrite", "覆盖"),
    t!("opt_tr_skip", "Bỏ qua", "Skip", "跳过"),
    t!("opt_tr_keep_both", "Đổi tên (giữ cả hai)", "Rename (keep both)", "重命名（两者都保留）"),
    t!("btn_tr_start", "▶ BẮT ĐẦU", "▶ START", "▶ 开始"),
    t!(
        "lbl_tr_dest_note",
        "Thư mục lưu được hỏi khi bấm BẮT ĐẦU.",
        "You choose where to save when you press START.",
        "点击“开始”后再选择保存位置。"
    ),
    t!(
        "lbl_tr_drop_overlay",
        "Thả thư mục hoặc file .txt vào đây",
        "Drop a folder or a .txt file here",
        "将文件夹或 .txt 文件拖放到此处"
    ),
    t!(
        "msg_tr_dropped_source",
        "Đã đặt làm thư mục nguồn: {path}",
        "Set as the source folder: {path}",
        "已设为源文件夹：{path}"
    ),
    t!(
        "msg_tr_dropped_list",
        "Đã đặt làm danh sách lọc: {path}",
        "Set as the filter list: {path}",
        "已设为过滤列表：{path}"
    ),
    t!(
        "msg_tr_dropped_ignored",
        "Chỉ nhận thư mục hoặc file .txt: đã bỏ qua {n} mục.",
        "Only folders and .txt files are accepted: {n} item(s) ignored.",
        "仅接受文件夹或 .txt 文件：已忽略 {n} 项。"
    ),
    t!(
        "title_tr_pick_dest",
        "Chọn thư mục để lưu file",
        "Choose the folder to save the files to",
        "选择保存文件的文件夹"
    ),
    t!(
        "title_tr_pick_list_dir",
        "Chọn thư mục làm danh sách lọc",
        "Select the folder to use as the filter list",
        "选择作为过滤列表的文件夹"
    ),
    t!(
        "msg_tr_list_missing",
        "❌ Không tìm thấy danh sách lọc: {path}",
        "❌ Filter list not found: {path}",
        "❌ 找不到过滤列表：{path}"
    ),
    t!(
        "msg_tr_list_read_error",
        "❌ Không đọc được danh sách lọc: {e}",
        "❌ Could not read the filter list: {e}",
        "❌ 无法读取过滤列表：{e}"
    ),
    t!(
        "msg_tr_list_not_text",
        "❌ Danh sách lọc phải là file văn bản .txt hoặc một thư mục.",
        "❌ The filter list must be a .txt text file or a folder.",
        "❌ 过滤列表必须是 .txt 文本文件或文件夹。"
    ),
    t!(
        "msg_tr_list_empty",
        "❌ Danh sách lọc không có tên file nào. Bấm × để bỏ danh sách nếu muốn lấy toàn bộ file khớp đuôi.",
        "❌ The filter list has no file names. Press × to clear it if you want every file with a matching extension.",
        "❌ 过滤列表中没有文件名。如需取所有扩展名匹配的文件，请点击 × 清除列表。"
    ),
    t!(
        "msg_tr_same_dir",
        "❌ Thư mục lưu không được trùng với thư mục nguồn.",
        "❌ The destination folder cannot be the source folder.",
        "❌ 目标文件夹不能与源文件夹相同。"
    ),
    t!(
        "msg_tr_dest_error",
        "❌ Không tạo được thư mục lưu: {e}",
        "❌ Could not create the destination folder: {e}",
        "❌ 无法创建目标文件夹：{e}"
    ),
    t!("msg_tr_scanning", "Đang quét và lọc file...", "Scanning and filtering...", "正在扫描并过滤文件…"),
    t!("msg_tr_copying", "Đang sao chép: {name} ({i}/{n})", "Copying: {name} ({i}/{n})", "正在复制：{name}（{i}/{n}）"),
    t!("msg_tr_moving", "Đang di chuyển: {name} ({i}/{n})", "Moving: {name} ({i}/{n})", "正在移动：{name}（{i}/{n}）"),
    t!(
        "msg_tr_none_scanned",
        "⚠️ Không tìm thấy file nào có đuôi đã chọn trong thư mục nguồn.",
        "⚠️ No files with the selected extensions were found in the source folder.",
        "⚠️ 在源文件夹中没有找到所选扩展名的文件。"
    ),
    t!(
        "msg_tr_none_scanned_all",
        "⚠️ Thư mục nguồn không có file nào để quét.",
        "⚠️ The source folder has no files to scan.",
        "⚠️ 源文件夹中没有可扫描的文件。"
    ),
    t!(
        "msg_tr_none_matched",
        "⚠️ Đã quét {n} file nhưng không có file nào khớp danh sách lọc.",
        "⚠️ Scanned {n} files but none matches the filter list.",
        "⚠️ 已扫描 {n} 个文件，但没有文件匹配过滤列表。"
    ),
    t!(
        "msg_tr_done_copy",
        "✅ Đã sao chép {done}/{total} file vào: {dest}",
        "✅ Copied {done}/{total} files to: {dest}",
        "✅ 已复制 {done}/{total} 个文件到：{dest}"
    ),
    t!(
        "msg_tr_done_move",
        "✅ Đã di chuyển {done}/{total} file vào: {dest}",
        "✅ Moved {done}/{total} files to: {dest}",
        "✅ 已移动 {done}/{total} 个文件到：{dest}"
    ),
    t!("lbl_tr_cnt_skipped", "Bỏ qua {n}", "Skipped {n}", "跳过 {n}"),
    t!("lbl_tr_cnt_renamed", "Đổi tên {n}", "Renamed {n}", "重命名 {n}"),
    t!("lbl_tr_cnt_overwritten", "Ghi đè {n}", "Overwritten {n}", "覆盖 {n}"),
    t!("lbl_tr_cnt_failed", "Lỗi {n}", "Failed {n}", "失败 {n}"),
    t!(
        "msg_tr_item_skipped",
        "⏭ {name}: ở đích đã có file cùng tên, bỏ qua",
        "⏭ {name}: a file with this name already exists at the destination, skipped",
        "⏭ {name}：目标位置已有同名文件，已跳过"
    ),
    t!(
        "msg_tr_item_overwritten",
        "♻ {name}: đã ghi đè file cùng tên ở đích",
        "♻ {name}: overwrote the file with the same name at the destination",
        "♻ {name}：已覆盖目标位置的同名文件"
    ),
    t!(
        "msg_tr_item_renamed",
        "✏ {name} → {new}: ở đích đã có file cùng tên, lưu với tên mới",
        "✏ {name} → {new}: the name was already taken at the destination, saved under a new name",
        "✏ {name} → {new}：目标位置已有同名文件，已用新名称保存"
    ),
    t!("msg_tr_item_failed", "❌ {name}: {e}", "❌ {name}: {e}", "❌ {name}：{e}"),
    t!(
        "msg_tr_item_source_kept",
        "❌ {name}: đã chép sang đích nhưng không xoá được file gốc ({e})",
        "❌ {name}: copied to the destination but the original could not be deleted ({e})",
        "❌ {name}：已复制到目标位置，但无法删除原文件（{e}）"
    ),
    t!("msg_tr_more", "… và {n} dòng nữa", "… and {n} more", "…另有 {n} 条"),
    t!(
        "msg_tr_missing",
        "⚠️ {n} mục trong danh sách không có file nào khớp:",
        "⚠️ {n} list entries have no matching file:",
        "⚠️ 列表中有 {n} 项没有匹配的文件："
    ),
    t!(
        "msg_tr_hint_name_only",
        "💡 Danh sách ghi tên không kèm đuôi? Hãy chọn kiểu khớp \"Chỉ cần trùng tên file (bỏ qua đuôi)\".",
        "💡 Does the list give names without extensions? Choose the \"Name only (ignore the extension)\" match type.",
        "💡 列表中的名称不带扩展名？请选择“仅文件名相同（忽略扩展名）”匹配方式。"
    ),
    // ---- Tab Preset (LR → C1, C1 → C1, LR → LR) ----
    t!("btn_convert_lr", "CHUYỂN ĐỔI", "⚡ CONVERT NOW", "⚡ 立即转换"),
    t!("mode_preset_lrc1", "LR → C1", "LR → C1", "LR → C1"),
    t!("mode_preset_c1c1", "C1 → C1", "C1 → C1", "C1 → C1"),
    t!("mode_preset_lrlr", "LR → LR", "LR → LR", "LR → LR"),
    t!("lbl_preset_folder", "📁 Thư mục nguồn:", "📁 Source folder:", "📁 源文件夹:"),
    // ---- Tab C1 -> XMP ----
    t!(
        "lbl_c1x_title",
        "Đồng bộ thông số Capture One (.cos) sang file XMP Lightroom",
        "Sync Capture One (.cos) settings into a Lightroom XMP file",
        "将 Capture One (.cos) 参数同步到 Lightroom XMP 文件"
    ),
    t!(
        "lbl_c1x_hint",
        "Đồng bộ Exposure, White Balance, Shadows từ .cos vào XMP mẫu — phí tính 1 lần/lô",
        "Syncs Exposure, White Balance, Shadows from .cos into your XMP template — billed once per batch",
        "将 .cos 中的曝光、白平衡、阴影同步到 XMP 模板 — 每批仅收费一次"
    ),
    t!("lbl_c1x_folder", "📁 Thư mục:", "📁 Folder:", "📁 文件夹:"),
    t!("lbl_c1x_template", "📄 Template:", "📄 Template:", "📄 模板:"),
    t!("lbl_c1x_mode", "Chế độ:", "Mode:", "模式:"),
    t!(
        "lbl_c1x_options",
        "3. Thông số đồng bộ & Bù trừ (+/-):",
        "3. Sync Parameters & Offsets (+/-):",
        "3. 同步参数与补偿 (+/-)："
    ),
    t!("chk_c1x_exposure", "Exposure", "Exposure", "曝光"),
    t!("chk_c1x_brightness", "Brightness", "Brightness", "亮度"),
    t!("chk_c1x_wb", "WB", "WB", "白平衡"),
    t!("chk_c1x_shadows", "Shadows", "Shadows", "阴影"),
    t!("chk_c1x_saturation", "Sat", "Sat", "饱和度"),
    t!("chk_c1x_rotation", "Rotation", "Rotation", "旋转"),
    t!("lbl_c1x_offset", "Bù trừ:", "Offset:", "补偿:"),
    t!("lbl_c1x_temp", "Temp:", "Temp:", "色温:"),
    t!("lbl_c1x_tint", "Tint:", "Tint:", "色调:"),
    t!("btn_c1x_convert", "BẮT ĐẦU XỬ LÝ", "⚡ START PROCESSING", "⚡ 开始处理"),
    t!(
        "msg_c1x_invalid_paths",
        "Vui lòng chọn đủ thư mục và file cần thiết hợp lệ!",
        "Please select all required valid folders/files!",
        "请选择所有必需的有效文件夹/文件！"
    ),
    t!(
        "msg_preset_invalid_folder",
        "Vui lòng chọn thư mục nguồn hợp lệ!",
        "Please select a valid source folder!",
        "请选择有效的源文件夹！"
    ),
    t!(
        "msg_c1x_no_cos",
        "Không tìm thấy file phù hợp trong thư mục đã chọn!",
        "No matching files found in the selected folder!",
        "所选文件夹中未找到匹配的文件！"
    ),
    t!(
        "msg_c1x_choose_output",
        "Chọn thư mục xuất để lưu các file XMP",
        "Choose output folder to save XMP files",
        "选择输出文件夹以保存 XMP 文件"
    ),
    t!("msg_c1x_done", "Hoàn tất! Đã xử lý thành công", "Done! Successfully processed", "完成！成功处理"),
    t!("msg_c1x_backup_note", "File gốc đã được sao lưu vào", "Original files backed up to", "原始文件已备份至"),
    // ---- Tab NLE ----
    t!(
        "lbl_nle_hint",
        "Vui lòng chọn file .xml xuất ra từ FCP7/Premiere để convert sang CapCut.",
        "Please select .xml from FCP7/Premiere to convert to CapCut.",
        "请选择从 FCP7/Premiere 导出的 .xml 以转换为 CapCut。"
    ),
    t!("lbl_tmpl", "Template XML:", "XML Template:", "XML 模板:"),
    t!("btn_choose", "Chọn...", "Select...", "选择..."),
    t!("f_mode", "Tùy chọn Timecode", "Timecode Options", "时间码选项"),
    t!("rad_auto", "Auto (Dò local)", "Auto (Local scan)", "自动 (本地扫描)"),
    t!("rad_manual", "Manual (File TXT)", "Manual (TXT file)", "手动 (TXT文件)"),
    t!("chk_relink", "Relink File", "Relink File", "重新链接文件"),
    t!("btn_nle_run", "CHUYỂN ĐỔI", "⚡ Start Conversion", "⚡ 开始转换"),
    t!(
        "lbl_nle_coming_soon",
        "Sắp hỗ trợ tính năng chuyển đổi này:\n",
        "Conversion coming soon:\n",
        "即将支持此转换：\n"
    ),
    t!("lbl_nle_fps", "Project FPS:", "Project FPS:", "项目 FPS:"),
    t!("lbl_nle_tc", "Định dạng Frame:", "Timecode Format:", "时间码格式:"),
    t!("chk_nle_relink", "Relink đường dẫn Video", "Relink Missing Local Files", "重新链接丢失的本地文件"),
    t!("msg_nle_err_path", "Đường dẫn không được để trống!", "Path cannot be empty!", "路径不能为空！"),
    t!("msg_nle_err_xml", "Không tìm thấy file XML!", "XML file not found!", "未找到 XML 文件！"),
    t!(
        "msg_nle_err_cc",
        "Không tìm thấy thư mục Project CapCut!",
        "CapCut Project folder not found!",
        "未找到 CapCut 项目文件夹！"
    ),
    t!(
        "msg_nle_suc_cc",
        "Đã xuất Project thành công tại:\n",
        "Successfully exported Project to:\n",
        "成功导出项目到：\n"
    ),
    t!("msg_nle_suc_xml", "Chuyển đổi thành công!", "Conversion successful!", "转换成功！"),
    t!("msg_nle_not_found", "Không tìm thấy: ", "Not found: ", "未找到： "),
    t!("msg_nle_orig_path", "\nĐường dẫn gốc: ", "\nOriginal path: ", "\n原始路径： "),
    // ---- Tài khoản / đăng nhập ----
    t!("lbl_user", "Email:", "Email:", "电子邮件:"),
    t!("lbl_pass", "Mật khẩu:", "Password:", "密码:"),
    t!("chk_rem", "Ghi nhớ", "Remember", "记住我"),
    t!("btn_login", "ĐĂNG NHẬP", "LOGIN", "登录"),
    t!("btn_register", "ĐĂNG KÝ", "REGISTER", "注册"),
    t!("btn_logout", "ĐĂNG XUẤT", "LOGOUT", "登出"),
    t!("lbl_guest", "Bạn [Chưa Đăng Nhập]", "Guest [Not logged in]", "访客 [未登录]"),
    t!("lbl_hwid", "ID:", "ID:", "机器码 (HWID):"),
    t!(
        "msg_login_req",
        "⚠️ Vui lòng đăng nhập để sử dụng tính năng này!",
        "⚠️ Please login to use this feature!",
        "⚠️ 请登录以使用此功能！"
    ),
    t!("msg_logout_suc", "Bạn đã đăng xuất khỏi hệ thống!", "You have been logged out!", "您已退出系统！"),
    t!("msg_login_fail", "❌ Thông tin không hợp lệ!", "❌ Invalid credentials!", "❌ 凭据无效！"),
    t!("lbl_account_status", "Tài khoản: ", "Account: ", "帐户: "),
    t!("lbl_expire", "Xu hết hạn vào: ", "Coin Expire: ", "Coin 到期: "),
    // ---- Cài đặt ----
    t!("lbl_theme", "🎨 Giao diện:", "🎨 Theme:", "🎨 主题:"),
    t!("btn_theme", "🌙 Đổi Sáng / Tối ☀️", "🌙 Light / Dark ☀️", "🌙 亮 / 暗 ☀️"),
    t!("lbl_system", "Hệ thống", "System", "系统"),
    t!("chk_autostart", "Khởi động cùng Windows", "Start with Windows", "开机启动"),
    t!("chk_tray", "Thu nhỏ xuống Traybar khi bấm tắt", "Minimize to Tray on close", "关闭时最小化到托盘"),
    // ---- Bổ sung bản Rust: giao diện chung ----
    t!("lbl_language", "Ngôn ngữ", "Language", "语言"),
    t!("theme_dark", "Tối", "Dark", "深色"),
    t!("theme_light", "Sáng", "Light", "浅色"),
    t!("lbl_version", "Phiên bản", "Version", "版本"),
    t!("lbl_login_hint", "Đăng nhập để sử dụng các công cụ", "Log in to use the tools", "登录以使用各项工具"),
    t!("lbl_cost", "Phí", "Cost", "费用"),
    t!("lbl_free", "MIỄN PHÍ", "FREE", "免费"),
    t!("lbl_last_sync", "Đồng bộ lần cuối: ", "Last sync: ", "上次同步： "),
    t!("lbl_coin_unit", "Xu", "Coin", "Coin"),
    t!("fmt_days_left", "{n} ngày", "{n} days", "{n} 天"),
    t!("lbl_expire_none", "Không giới hạn", "No expiry", "无期限"),
    t!("dlg_warning", "Cảnh báo", "Warning", "警告"),
    t!("dlg_info", "Thông báo", "Notice", "提示"),
    t!("dlg_error", "Lỗi", "Error", "错误"),
    t!("dlg_ok", "OK", "OK", "确定"),
    t!("dlg_cancel", "Hủy", "Cancel", "取消"),
    t!("dlg_yes", "Có", "Yes", "是"),
    t!("dlg_no", "Không", "No", "否"),
    // ---- Bổ sung bản Rust: cập nhật / trừ phí / kết nối ----
    t!("title_update_required", "Cập nhật bắt buộc", "Update required", "需要更新"),
    t!(
        "msg_update_required",
        "Đã có phiên bản mới!\nVui lòng tải bản cập nhật để tiếp tục sử dụng.",
        "A new version is available!\nPlease download the update to continue.",
        "已有新版本！\n请下载更新后继续使用。"
    ),
    t!("title_update_software", "Cập nhật phần mềm", "Software update", "软件更新"),
    t!(
        "msg_update_available",
        "Đã có phiên bản mới!\nVui lòng cập nhật để tiếp tục.",
        "A new version is available!\nPlease update to continue.",
        "已有新版本！\n请更新后继续。"
    ),
    t!(
        "banner_update",
        "🔥 CÓ PHIÊN BẢN MỚI! Bấm để tải ngay",
        "🔥 NEW VERSION AVAILABLE! Click to download",
        "🔥 有新版本！点击立即下载"
    ),
    t!("btn_update_now", "Tải bản cập nhật", "Download update", "下载更新"),
    t!("title_payment_failed", "Thanh toán thất bại", "Payment failed", "支付失败"),
    t!("msg_unknown_error", "Lỗi không xác định!", "Unknown error!", "未知错误！"),
    t!("title_conn_error", "Lỗi kết nối", "Connection error", "连接错误"),
    t!("msg_cannot_deduct", "Không thể trừ tiền: ", "Could not charge your balance: ", "无法扣款： "),
    t!("msg_server_conn_failed", "Không kết nối được máy chủ", "Server connection failed", "无法连接服务器"),
    t!("msg_server_error", "Lỗi Server", "Server Error", "服务器错误"),
    // ---- Bổ sung bản Rust: khay hệ thống, chạy một bản duy nhất ----
    t!("tray_open", "Mở PeaTools", "Open PeaTools", "打开 PeaTools"),
    t!("tray_quit", "Thoát", "Quit", "退出"),
    t!("btn_retry", "Thử lại", "Retry", "重试"),
    t!(
        "msg_already_running",
        "Phần mềm PeaTools đang được mở!\n(Vui lòng kiểm tra dưới góc phải màn hình / Taskbar)",
        "PeaTools is already running!\n(Please check the system tray / taskbar)",
        "PeaTools 已在运行！\n（请查看屏幕右下角 / 任务栏）"
    ),
    // ---- Bổ sung bản Rust: ba công cụ cục bộ (Dung lượng, Dọn dẹp, Lọc file) ----
    t!("msg_invalid_value", "Giá trị không hợp lệ!", "Invalid value!", "数值无效！"),
    t!(
        "msg_limit_too_large",
        "Giới hạn quá lớn! Tối đa cho phép là 2TB (2048GB).",
        "Limit too large! Max allowed is 2TB (2048GB).",
        "限制过大！最大允许 2TB（2048GB）。"
    ),
    t!("msg_no_valid_files", "Không tìm thấy file hợp lệ.", "No valid files found.", "未找到有效文件。"),
    t!(
        "msg_knapsack_too_big",
        "Số file và hạn mức quá lớn để tính tổ hợp. Hãy dùng chế độ Lần lượt hoặc thu hẹp phạm vi quét.",
        "Too many files and too large a limit for combination mode. Use Sequential mode or narrow the scan.",
        "文件数量和限额过大，无法使用组合模式。请改用顺序模式或缩小扫描范围。"
    ),
    t!("lbl_total_caps", "TỔNG", "TOTAL", "总计"),
    t!("lbl_source_dirs", "Thư mục nguồn", "Source folders", "源文件夹"),
    t!("lbl_scan_options", "Quét gồm", "Scan", "扫描内容"),
    t!("lbl_project_dir", "Thư mục dự án", "Project folder", "项目文件夹"),
    t!("lbl_working", "Đang xử lý...", "Working...", "处理中…"),
    t!("btn_browse", "Chọn thư mục", "Browse", "浏览"),
    t!("btn_add_dir", "Thêm thư mục nguồn", "Add source folder", "添加源文件夹"),
    t!("btn_remove_dir", "Bỏ dòng này", "Remove this row", "删除此行"),
    t!("msg_invalid_dir", "⚠️ Thư mục không hợp lệ!", "⚠️ Invalid Directory!", "⚠️ 文件夹无效！"),
    t!(
        "msg_clean_found",
        "Tìm thấy {n} file. Tổng: {mb} MB",
        "Found {n} files. Total: {mb} MB",
        "找到 {n} 个文件。总计：{mb} MB"
    ),
    t!("title_confirm", "Xác nhận", "Confirm", "确认"),
    t!("msg_no_ext", "⚠️ Chưa chọn định dạng file nào!", "⚠️ No extensions selected!", "⚠️ 未选择任何文件格式！"),
    t!("msg_list_sep_empty", "⚠️ Chưa nhập dấu phân cách!", "⚠️ Enter a separator!", "⚠️ 请输入分隔符！"),
    t!("msg_list_created", "✅ Đã tạo: {path}", "✅ Created: {path}", "✅ 已创建：{path}"),
    t!(
        "msg_list_copied",
        "✅ Đã sao chép danh sách {n} file vào clipboard",
        "✅ Copied the list of {n} file(s) to the clipboard",
        "✅ 已将 {n} 个文件的列表复制到剪贴板"
    ),
    t!(
        "msg_tree_copied",
        "✅ Đã sao chép cây thư mục ({n} file) vào clipboard",
        "✅ Copied the folder tree ({n} file(s)) to the clipboard",
        "✅ 已将目录树（{n} 个文件）复制到剪贴板"
    ),
    t!(
        "msg_list_empty",
        "Không có file nào khớp với định dạng đã chọn.",
        "No files match the selected extensions.",
        "没有与所选格式匹配的文件。"
    ),
    t!(
        "msg_list_empty_all",
        "Thư mục không có file nào để liệt kê.",
        "The folder has no files to list.",
        "文件夹中没有可列出的文件。"
    ),
    t!("msg_write_error", "❌ Lỗi ghi file: {e}", "❌ File write error: {e}", "❌ 写入文件出错：{e}"),
    t!(
        "msg_project_error",
        "❌ Không xử lý được thư mục dự án: {e}",
        "❌ Could not prepare the project folder: {e}",
        "❌ 无法处理项目文件夹：{e}"
    ),
    t!("msg_done_short", "Hoàn tất!", "Done!", "完成！"),
    t!("title_pick_dir", "Chọn thư mục", "Select folder", "选择文件夹"),
    t!("title_pick_txt", "Chọn file TXT", "Select TXT", "选择 TXT 文件"),
    t!("lbl_text_files", "Tệp văn bản", "Text Files", "文本文件"),
    t!(
        "msg_explorer_failed",
        "Không mở được Explorer: {e}",
        "Could not open File Explorer: {e}",
        "无法打开资源管理器：{e}"
    ),
    // ---- Bước 3: LR → C1 và C1 → XMP ----
    t!("dlg_success", "Thành công", "Success", "成功"),
    t!("msg_item_unknown_error", "Lỗi không xác định", "Unknown error", "未知错误"),
    t!(
        "msg_conv_empty_result",
        "Máy chủ không trả về nội dung nào",
        "The server returned no content",
        "服务器未返回任何内容"
    ),
    t!(
        "msg_c1x_bad_name",
        "Tên file máy chủ trả về không hợp lệ",
        "The server returned an invalid file name",
        "服务器返回的文件名无效"
    ),
    t!(
        "msg_c1x_read_fail",
        "❌ {name}: Không đọc được file - {e}",
        "❌ {name}: Could not read the file - {e}",
        "❌ {name}: 无法读取文件 - {e}"
    ),
    t!(
        "msg_c1x_nothing_readable",
        "Không đọc được file nguồn nào hợp lệ nên chưa xử lý gì và chưa tính phí.",
        "None of the source files could be read, so nothing was processed or charged.",
        "没有可读取的有效源文件，未进行处理，也未扣费。"
    ),
    t!(
        "msg_c1x_sending",
        "Đang gửi {n} file lên máy chủ để xử lý...",
        "Sending {n} file(s) to the server for processing...",
        "正在将 {n} 个文件发送到服务器处理..."
    ),
    t!(
        "msg_c1x_batch_error",
        "❌ Lỗi gửi lô lên máy chủ: {e}",
        "❌ Failed to send the batch to the server: {e}",
        "❌ 向服务器发送批次失败：{e}"
    ),
    t!(
        "msg_c1x_bad_template",
        "File XMP mẫu không ghi được White Balance: {e}. Chưa gửi gì lên máy chủ và chưa tính phí.",
        "The template XMP cannot take White Balance: {e}. Nothing was sent to the server and nothing was charged.",
        "XMP 模板无法写入白平衡：{e}。未向服务器发送任何内容，也未扣费。"
    ),
    t!(
        "msg_c1x_too_large",
        "Lô quá lớn để gửi lên máy chủ trong một lần ({size} MB, tối đa {max} MB). Chưa gửi gì và chưa tính phí; hãy chia thư mục thành các phần nhỏ hơn.",
        "The batch is too large to send to the server in one request ({size} MB, the limit is {max} MB). Nothing was sent or charged; split the folder into smaller parts.",
        "批次过大，无法一次发送到服务器（{size} MB，上限 {max} MB）。未发送任何内容，也未扣费；请将文件夹拆分成较小的部分。"
    ),
    t!(
        "msg_c1x_item_updated",
        "✅ {name}  (đã cập nhật — bản gốc lưu trong backup)",
        "✅ {name}  (updated — the original is saved in the backup)",
        "✅ {name}  （已更新 — 原文件已备份）"
    ),
    t!(
        "msg_c1x_write_fail",
        "❌ {name}: Lỗi ghi file - {e}",
        "❌ {name}: Could not write the file - {e}",
        "❌ {name}: 写入文件失败 - {e}"
    ),
    t!(
        "msg_c1x_item_converted_backup",
        "✅ {src}  ->  {dst}  (đã sao lưu file .xmp cũ)",
        "✅ {src}  ->  {dst}  (the previous .xmp was backed up)",
        "✅ {src}  ->  {dst}  （已备份旧的 .xmp）"
    ),
    t!(
        "msg_c1x_no_server_wb",
        "Máy chủ không trả về White Balance",
        "The server returned no White Balance",
        "服务器未返回白平衡"
    ),
    t!(
        "msg_c1x_err_xml",
        "File không phải XML hợp lệ - {e}",
        "Not a valid XML file - {e}",
        "不是有效的 XML 文件 - {e}"
    ),
    t!(
        "msg_c1x_err_element",
        "Thiếu phần tử <{what}> trong file",
        "The file has no <{what}> element",
        "文件中缺少 <{what}> 元素"
    ),
    t!(
        "msg_c1x_err_attr",
        "Thiếu thuộc tính bắt buộc \"{what}\" trong file",
        "Missing the required attribute \"{what}\"",
        "缺少必需的属性 \"{what}\""
    ),
    t!(
        "msg_c1x_bad_number",
        "Giá trị không hợp lệ ở ô {field}: \"{text}\"",
        "Invalid value in the {field} box: \"{text}\"",
        "{field} 输入框的值无效：\"{text}\""
    ),
    t!(
        "msg_lr_unsaved",
        "Đã chuyển đổi và trừ phí, nhưng chưa lưu file kết quả.",
        "Converted and billed, but the result has not been saved yet.",
        "已转换并扣费，但结果文件尚未保存。"
    ),
    t!("btn_lr_save_again", "LƯU LẠI KẾT QUẢ", "SAVE THE RESULT", "保存结果"),
    t!(
        "msg_preset_item_backup",
        "✅ {src}  ->  {dst}  (đã sao lưu file .costyle cũ)",
        "✅ {src}  ->  {dst}  (the previous .costyle was backed up)",
        "✅ {src}  ->  {dst}  （已备份旧的 .costyle）"
    ),
    t!(
        "msg_preset_aborted",
        "Đã dừng sau {done}/{total} file vì lỗi: {e}",
        "Stopped after {done}/{total} file(s) because of an error: {e}",
        "出错，已在处理 {done}/{total} 个文件后停止：{e}"
    ),
    t!("msg_preset_saved_again", "Đã lưu lại {n} file.", "Saved {n} file(s).", "已重新保存 {n} 个文件。"),
    // ---- Bổ sung bản Rust: NLE Convert ----
    t!("title_pick_capcut", "Chọn thư mục Project CapCut", "Select CapCut Project Folder", "选择 CapCut 项目文件夹"),
    t!(
        "title_nle_output_dir",
        "Chọn thư mục xuất Project CapCut",
        "Choose the output folder for the CapCut project",
        "选择 CapCut 项目的输出文件夹"
    ),
    t!("lbl_xml_files", "File XML", "XML Files", "XML 文件"),
    t!(
        "lbl_nle_hint_capcut",
        "Chọn thư mục Project CapCut (thư mục có draft_content.json) để chuyển sang XML cho FCP7/Premiere.",
        "Select a CapCut project folder (the one containing draft_content.json) to convert it to FCP7/Premiere XML.",
        "选择 CapCut 项目文件夹（包含 draft_content.json）以转换为 FCP7/Premiere XML。"
    ),
    t!(
        "msg_nle_unsupported",
        "Chức năng {mode} chưa được hỗ trợ!",
        "{mode} is not supported yet!",
        "尚不支持 {mode}！"
    ),
    t!("dlg_file_error", "Lỗi file", "File Error", "文件错误"),
    t!("msg_nle_save_error", "Lỗi khi lưu file: {e}", "Error saving the file: {e}", "保存文件时出错：{e}"),
    // Log từng clip của CapCut → FCP7: timecode, fps và nguồn (hoặc lý do phải dùng mặc định).
    t!(
        "msg_nle_clips_header",
        "Timecode và fps của {n} clip video:",
        "Timecode and fps of {n} video clip(s):",
        "{n} 个视频片段的时间码和帧率："
    ),
    t!(
        "msg_nle_clip_ok",
        "{name} → {tc} · {fps} fps   [timecode: {tc_src} · fps: {fps_src}]",
        "{name} → {tc} · {fps} fps   [timecode: {tc_src} · fps: {fps_src}]",
        "{name} → {tc} · {fps} fps   [时间码：{tc_src} · 帧率：{fps_src}]"
    ),
    t!(
        "msg_nle_clip_default",
        "⚠ {name} → {tc} (mặc định) · {fps} fps   [{why}]",
        "⚠ {name} → {tc} (default) · {fps} fps   [{why}]",
        "⚠ {name} → {tc}（默认）· {fps} fps   [{why}]"
    ),
    t!("lbl_nle_src_sidecar", "file sidecar XML", "sidecar XML file", "sidecar XML 文件"),
    t!("lbl_nle_src_embedded", "metadata trong file video", "metadata inside the video file", "视频文件内的元数据"),
    t!("lbl_nle_src_unknown", "không rõ", "unknown", "未知"),
    t!(
        "msg_nle_why_missing",
        "không thấy file trên máy này: {path}",
        "file not found on this computer: {path}",
        "此电脑上找不到该文件：{path}"
    ),
    t!("msg_nle_why_unreadable", "không mở được file: {e}", "cannot open the file: {e}", "无法打开文件：{e}"),
    t!(
        "msg_nle_why_no_meta",
        "file không có metadata Sony NonRealTimeMeta (không phải clip Sony, hoặc đã bị xuất lại)",
        "the file has no Sony NonRealTimeMeta metadata (not a Sony clip, or it was re-exported)",
        "文件中没有 Sony NonRealTimeMeta 元数据（不是 Sony 素材，或已被重新导出）"
    ),
    t!(
        "msg_nle_why_no_tc",
        "metadata Sony không có timecode bắt đầu",
        "the Sony metadata has no start timecode",
        "Sony 元数据中没有起始时间码"
    ),
    t!("lbl_xmp_files", "File XMP", "XMP Files", "XMP 文件"),
    t!("lbl_all_files", "Tất cả file", "All files", "所有文件"),
    t!("btn_browse_file", "Chọn file", "Select file", "选择文件"),
    t!("lbl_c1x_params", "Thông số đồng bộ & bù trừ (+/-)", "Sync parameters & offsets (+/-)", "同步参数与补偿 (+/-)"),
    t!(
        "lbl_c1x_flow",
        "Lấy thông số từ các file .cos trong thư mục, cộng bù trừ rồi ghi vào bản sao của file XMP mẫu: mỗi file .cos ra một file .xmp mới trong thư mục bạn chọn. File .xmp trùng tên có sẵn được sao lưu vào thư mục backup_... trong đó.",
        "Takes the settings from the .cos files in the folder, adds your offsets and writes them into a copy of the template XMP: each .cos file produces a new .xmp in the folder you choose. Existing .xmp files with the same name are backed up to a backup_... subfolder first.",
        "从文件夹中的 .cos 文件读取参数，加上补偿后写入 XMP 模板的副本：每个 .cos 文件在您选择的文件夹中生成一个新的 .xmp。已存在的同名 .xmp 文件会先备份到其中的 backup_... 子文件夹。"
    ),
    t!(
        "lbl_preset_lrc1",
        "Chuyển các file preset Lightroom (.xmp, .lrtemplate) trong thư mục thành style Capture One (.costyle), lưu ngay trong thư mục đó. Mỗi file được máy chủ chuyển và trừ phí riêng; file .costyle trùng tên có sẵn được sao lưu vào thư mục backup_... trong đó.",
        "Converts the Lightroom preset files (.xmp, .lrtemplate) in the folder into Capture One styles (.costyle), saved in that same folder. The server converts and bills each file separately; an existing .costyle with the same name is backed up to a backup_... subfolder first.",
        "将文件夹中的 Lightroom 预设文件（.xmp、.lrtemplate）转换为 Capture One 样式（.costyle），并保存在同一文件夹中。服务器逐个文件转换并分别计费；已存在的同名 .costyle 会先备份到其中的 backup_... 子文件夹。"
    ),
    t!(
        "lbl_preset_c1c1",
        "Chỉnh trực tiếp các file .cos trong thư mục. Bản gốc được sao lưu vào thư mục backup_... nằm trong đó.",
        "Edits the .cos files in the folder in place. Originals are backed up to a backup_... subfolder.",
        "直接修改文件夹中的 .cos 文件。原文件会备份到其中的 backup_... 子文件夹。"
    ),
    t!(
        "lbl_preset_lrlr",
        "Chỉnh trực tiếp các file .xmp trong thư mục. Bản gốc được sao lưu vào thư mục backup_... nằm trong đó.",
        "Edits the .xmp files in the folder in place. Originals are backed up to a backup_... subfolder.",
        "直接修改文件夹中的 .xmp 文件。原文件会备份到其中的 backup_... 子文件夹。"
    ),
];

static TOOLTIPS: &[(&str, [&str; 3])] = &[
    t!(
        "tt_btn_toggle",
        "Đổi cách tính: Chọn từ trên xuống dưới HOẶC Thuật toán nhét đầy nhất",
        "Toggle sequential or smart packing algorithm",
        "切换顺序或智能打包算法"
    ),
    t!(
        "tt_btn_scan_opt",
        "Tính toán tổ hợp các file sao cho vừa vặn nhất với hạn mức",
        "Calculate optimal file combination to fit the limit perfectly",
        "计算最适合限制的文件组合"
    ),
    t!(
        "tt_entry_start_file",
        "Nhập tên file bắt đầu quét, không cần đuôi mở rộng (VD: C1643). Các file đứng trước nó theo thứ tự tên sẽ bị bỏ qua. Để trống nếu muốn quét từ file đầu tiên.",
        "Enter the filename to start scanning from, without extension (e.g. C1643). Files that come before it in name order will be skipped. Leave blank to scan from the first file.",
        "输入开始扫描的文件名，不含扩展名（例如 C1643）。按名称顺序排在它之前的文件将被跳过。留空则从第一个文件开始扫描。"
    ),
    t!(
        "tt_btn_open_exp",
        "Mở File Explorer và tự động select các file trong danh sách",
        "Open File Explorer and auto-select files in the list",
        "打开文件资源管理器并自动选择列表中的文件"
    ),
    t!(
        "tt_btn_swap",
        "Đảo ngược chiều chuyển đổi (XML sang CapCut HOẶC ngược lại)",
        "Swap conversion direction (XML to CapCut OR vice versa)",
        "交换转换方向（XML 到 CapCut 或相反）"
    ),
    t!(
        "tt_btn_trash",
        "Dời tạm file rác vào thư mục con Trash để an toàn",
        "Temporarily move junk files into a Trash subfolder for safety",
        "暂时将垃圾文件移至 Trash 子文件夹以保安全"
    ),
    t!(
        "tt_btn_delete",
        "Cảnh báo: Thao tác xóa vĩnh viễn không thể khôi phục!",
        "Warning: Permanent deletion cannot be undone!",
        "警告：永久删除无法撤销！"
    ),
    t!(
        "tt_rad_sidecar",
        "Xóa các file XMP, XML... rác không còn file gốc đi kèm",
        "Delete orphaned XMP, XML sidecar files",
        "删除孤立的 XMP, XML sidecar 文件"
    ),
    t!(
        "tt_rad_nonraw",
        "Xóa ảnh JPG/PNG nếu đã có file RAW gốc tương ứng trong thư mục",
        "Delete JPG/PNG if original RAW exists",
        "如果存在原始 RAW，则删除 JPG/PNG"
    ),
    t!(
        "tt_rad_dup",
        "Dọn dẹp các file ảnh bị trùng lặp nội dung hoặc tên (giữ lại 1 bản)",
        "Clean up duplicate image files",
        "清理重复的图像文件"
    ),
    t!(
        "tt_tr_list",
        "Chỉ lấy các file có tên nằm trong danh sách: file .txt (mỗi tên một hàng, hoặc cách nhau bởi dấu phẩy) hoặc một thư mục (lấy tên mọi file trong đó). Để trống thì lấy toàn bộ file khớp đuôi đã chọn (hoặc mọi file nếu chọn \"Tất cả\"). Cũng có thể kéo-thả file .txt hoặc thư mục vào cửa sổ.",
        "Only take files whose names are in the list: a .txt file (one name per line, or comma-separated) or a folder (the names of all files in it). Leave it empty to take every file with a selected extension (or every file if \"All\" is ticked). You can also drop a .txt file or a folder onto the window.",
        "只取名称在列表中的文件：.txt 文件（每行一个名称，或用逗号分隔）或文件夹（其中所有文件的名称）。留空则取所有扩展名匹配的文件（勾选“全部”则取所有文件）。也可以把 .txt 文件或文件夹拖放到窗口中。"
    ),
    t!(
        "tt_tr_source",
        "Thư mục chứa các file cần lọc. Kéo-thả thư mục vào cửa sổ cũng được: thư mục đầu tiên thành thư mục nguồn, thư mục tiếp theo thành danh sách lọc (file .txt luôn thành danh sách lọc).",
        "The folder holding the files to filter. You can also drop folders onto the window: the first folder becomes the source, the next one the filter list (a .txt file is always the filter list).",
        "存放待过滤文件的文件夹。也可以把文件夹拖放到窗口中：第一个文件夹作为源文件夹，下一个作为过滤列表（.txt 文件始终作为过滤列表）。"
    ),
    t!(
        "tt_tr_pick_txt",
        "Chọn file .txt làm danh sách lọc",
        "Pick a .txt file as the filter list",
        "选择 .txt 文件作为过滤列表"
    ),
    t!(
        "tt_tr_pick_list_dir",
        "Chọn thư mục làm danh sách lọc (lấy tên mọi file trong đó, kể cả thư mục con)",
        "Pick a folder as the filter list (the names of all files in it, subfolders included)",
        "选择文件夹作为过滤列表（其中所有文件的名称，包括子文件夹）"
    ),
    t!(
        "tt_tr_clear_list",
        "Bỏ danh sách lọc (lấy toàn bộ file khớp đuôi)",
        "Clear the filter list (take every file with a matching extension)",
        "清除过滤列表（取所有扩展名匹配的文件）"
    ),
    t!(
        "tt_tr_match",
        "Chỉ có tác dụng khi có danh sách lọc. \"Chỉ trùng tên\": mục DSC0001 hay DSC0001.JPG đều khớp DSC0001.ARW (và DSC0001.ARW.cos của Capture One).",
        "Only matters when there is a filter list. \"Name only\": an entry DSC0001 or DSC0001.JPG matches DSC0001.ARW (and Capture One's DSC0001.ARW.cos).",
        "仅在有过滤列表时生效。“仅文件名相同”：条目 DSC0001 或 DSC0001.JPG 都匹配 DSC0001.ARW（以及 Capture One 的 DSC0001.ARW.cos）。"
    ),
    t!(
        "tt_tr_all_exts",
        "Không phân biệt đuôi file: quét mọi file trong thư mục nguồn (trừ file rác của hệ điều hành như Thumbs.db, .DS_Store). Chỉ danh sách lọc quyết định file nào được lấy; không có danh sách thì lấy mọi file.",
        "Ignore file extensions: scan every file in the source folder (except OS junk such as Thumbs.db and .DS_Store). Only the filter list decides which files are taken; with no list, every file is taken.",
        "不区分扩展名：扫描源文件夹中的所有文件（Thumbs.db、.DS_Store 等系统垃圾文件除外）。只有过滤列表决定取哪些文件；没有列表则取所有文件。"
    ),
    t!(
        "tt_list_all_exts",
        "Không phân biệt đuôi file: liệt kê mọi file của thư mục dự án (trừ file rác của hệ điều hành như Thumbs.db, .DS_Store và các file danh sách .txt do công cụ này đã xuất). Cây thư mục thì gồm mọi file của cả thư mục con.",
        "Ignore file extensions: list every file of the project folder (except OS junk such as Thumbs.db and .DS_Store, and the .txt lists this tool exported earlier). The folder tree includes every file of the subfolders too.",
        "不区分扩展名：列出项目文件夹中的所有文件（Thumbs.db、.DS_Store 等系统垃圾文件，以及本工具之前导出的 .txt 列表除外）。目录树则包含所有子文件夹中的所有文件。"
    ),
    t!(
        "tt_custom_exts",
        "Gõ thêm các đuôi file không có ô tick, cách nhau bằng dấu phẩy hoặc khoảng trắng (có hay không có dấu chấm đều được): cr2, mov, .txt. File .jpg cũng gõ ở đây: ô .jpeg chỉ khớp đúng đuôi .jpeg.",
        "Type extra file extensions that have no tick box, separated by commas or spaces (with or without the dot): cr2, mov, .txt. Type .jpg here too: the .jpeg box matches only the .jpeg extension.",
        "输入没有勾选框的其他文件扩展名，用逗号或空格分隔（带不带点均可）：cr2, mov, .txt。.jpg 文件也在此输入：.jpeg 选项只匹配 .jpeg 扩展名。"
    ),
    t!(
        "tt_tr_recursive",
        "Quét cả các thư mục con của thư mục nguồn. File vẫn được lưu phẳng vào thư mục lưu.",
        "Also scan the subfolders of the source folder. Files are still saved flat into the destination folder.",
        "同时扫描源文件夹的子文件夹。文件仍会平铺保存到目标文件夹。"
    ),
    t!(
        "tt_tr_move",
        "Di chuyển: file gốc bị xoá khỏi thư mục nguồn sau khi sang thư mục lưu",
        "Move: the originals are removed from the source folder once they are in the destination",
        "移动：文件到达目标文件夹后，将从源文件夹中删除原文件"
    ),
    t!(
        "tt_tr_overwrite",
        "Cẩn thận: file cùng tên đã có ở thư mục lưu sẽ bị thay bằng file nguồn",
        "Careful: a file with the same name already in the destination is replaced by the source file",
        "注意：目标文件夹中已有的同名文件将被源文件替换"
    ),
    t!(
        "tt_tr_keep_both",
        "File nguồn được lưu với tên mới: DSC0001_1.ARW, DSC0001_2.ARW...",
        "The source file is saved under a new name: DSC0001_1.ARW, DSC0001_2.ARW...",
        "源文件将以新名称保存：DSC0001_1.ARW、DSC0001_2.ARW……"
    ),
    t!(
        "tt_tr_start",
        "Quét thư mục nguồn, lọc theo danh sách rồi hỏi thư mục lưu để sao chép/di chuyển",
        "Scan the source folder, filter by the list, then ask where to save and copy/move",
        "扫描源文件夹，按列表过滤，然后询问保存位置并复制/移动"
    ),
    t!(
        "tt_chk_autostart",
        "Tự động mở ứng dụng khi khởi động máy tính",
        "Automatically run the app when Windows starts",
        "Windows 启动时自动运行应用程序"
    ),
    t!(
        "tt_chk_tray",
        "Khi bấm nút X, ứng dụng sẽ chạy ngầm dưới góc phải màn hình",
        "App will run in background system tray when closed",
        "关闭时应用程序将在后台系统托盘中运行"
    ),
    t!(
        "tt_chk_nle_relink",
        "Tự động dò tìm file gốc trên máy để lấy Timecode chính xác",
        "Auto-detect local original files for precise Timecode",
        "自动检测本地原始文件以获得准确的时间码"
    ),
    t!(
        "tt_btn_browse_nle",
        "Mở hộp thoại chọn thư mục/file gốc cần chuyển đổi",
        "Select the source folder/file for conversion",
        "选择要转换的源文件夹/文件"
    ),
    t!(
        "tt_btn_run_nle",
        "Tiến hành chuyển đổi định dạng Project",
        "Proceed to convert project format",
        "继续转换项目格式"
    ),
    t!(
        "tt_btn_c1x_convert",
        "Xử lý từng file .cos trong thư mục và ghi vào bản sao của XMP mẫu (White Balance do máy chủ tính, phí tính 1 lần/lô)",
        "Process each .cos file in the folder and write it into a copy of the template XMP (White Balance is computed by the server, billed once per batch)",
        "处理文件夹中的每个 .cos 文件并写入 XMP 模板的副本（白平衡由服务器计算，每批仅收费一次）"
    ),
    t!(
        "tt_btn_preset_lrc1",
        "Chuyển từng file Lightroom trong thư mục sang .costyle (máy chủ xử lý và trừ phí từng file)",
        "Convert each Lightroom file in the folder to .costyle (the server processes and bills each file)",
        "将文件夹中的每个 Lightroom 文件转换为 .costyle（由服务器处理并逐个文件计费）"
    ),
    t!(
        "tt_btn_preset_inplace",
        "Cộng bù trừ vào từng file trong thư mục (bản gốc được sao lưu trước, phí tính 1 lần/lô)",
        "Apply the offsets to each file in the folder (originals are backed up first, billed once per batch)",
        "将补偿应用到文件夹中的每个文件（先备份原文件，每批仅收费一次）"
    ),
    t!("tt_chk_c1x_saturation", "Saturation — độ bão hoà màu", "Saturation — color intensity", "饱和度 — 颜色浓度"),
    t!(
        "tt_chk_c1x_rotation",
        "Chép góc xoay ảnh trong .cos sang tiff:Orientation của XMP mẫu (XMP mẫu phải có thuộc tính này)",
        "Copy the image rotation in the .cos into tiff:Orientation of the XMP template (the template must have that attribute)",
        "将 .cos 中的图像旋转角度复制到 XMP 模板的 tiff:Orientation（模板必须包含该属性）"
    ),
    // ---- Gợi ý của từng tab (trước đây là `bind_notebook_tooltips`) ----
    t!(
        "tt_tab_opt",
        "Tìm tổ hợp có dung lượng gần hạn mức nhất. VD: Cần copy để nhét vừa USB hay tải file lên Drive",
        "Calculate copy to fit drive perfectly",
        "计算复制以完美适应驱动器"
    ),
    t!(
        "tt_tab_clean",
        "Dọn dẹp các file rác, sidecar lẻ và ảnh trùng lặp",
        "Clean trash, orphaned sidecars, and dupes",
        "清理垃圾，孤立的sidecar和重复项"
    ),
    t!(
        "tt_tab_list",
        "Liệt kê tên file (hoặc vẽ cây thư mục) theo đuôi đã chọn: xuất ra .txt hoặc chép vào clipboard",
        "List file names (or draw the folder tree) by extension: export to .txt or copy to the clipboard",
        "按所选扩展名列出文件名（或绘制目录树）：导出为 .txt 或复制到剪贴板"
    ),
    t!(
        "tt_btn_list",
        "Ghi kết quả (đúng cách xuất đang chọn) ra file trong thư mục dự án: <tên thư mục>.txt cho danh sách file, <tên thư mục>_tree.txt cho cây thư mục",
        "Write the result (as selected) to a file inside the project folder: <folder name>.txt for the file list, <folder name>_tree.txt for the folder tree",
        "将结果（按所选方式）写入项目文件夹中的文件：文件列表为 <文件夹名>.txt，目录树为 <文件夹名>_tree.txt"
    ),
    t!(
        "tt_btn_copy_list",
        "Chép kết quả (đúng cách xuất đang chọn) vào clipboard, không tạo file .txt. Tính phí như XUẤT .TXT",
        "Copy the result (as selected) to the clipboard without creating a .txt file. Same fee as EXPORT .TXT",
        "将结果（按所选方式）复制到剪贴板，不创建 .txt 文件。费用与“导出 .TXT”相同"
    ),
    t!(
        "tt_list_mode_files",
        "Liệt kê tên các file nằm thẳng trong thư mục dự án (không đi vào thư mục con)",
        "List the names of the files directly inside the project folder (subfolders are not entered)",
        "列出项目文件夹中直接包含的文件名（不进入子文件夹）"
    ),
    t!(
        "tt_list_mode_tree",
        "Vẽ cây thư mục của thư mục dự án, cả thư mục con: chỉ gồm các file khớp đuôi đã chọn và những thư mục chứa chúng (thư mục không có file khớp thì bị bỏ)",
        "Draw the folder tree of the project folder, subfolders included: only the files with the selected extensions and the folders that contain them (folders without a match are left out)",
        "绘制项目文件夹的目录树（含子文件夹）：只包含符合所选扩展名的文件及其所在的文件夹（没有匹配文件的文件夹会被省略）"
    ),
    t!(
        "tt_list_format",
        "Cách nối các tên file khi xuất danh sách file. Cây thư mục luôn mỗi mục một hàng nên không dùng cài đặt này",
        "How the file names are joined when exporting a file list. A folder tree always has one entry per line, so it does not use this setting",
        "导出文件列表时文件名的连接方式。目录树始终每项一行，不使用此设置"
    ),
    t!(
        "tt_list_separator",
        "Ký tự (hoặc chuỗi) đặt giữa hai tên file, cả danh sách nằm trên một hàng. Mặc định là dấu phẩy. Muốn cách bằng khoảng trắng thì nhập một dấu cách. Tab Lọc file chỉ đọc lại được danh sách ngăn bằng dấu phẩy, chấm phẩy, khoảng trắng hoặc xuống dòng",
        "Character (or text) placed between two file names; the whole list sits on one line. The default is a comma. For spaces, type a single space. The Filter tab can only read back lists separated by commas, semicolons, spaces or line breaks",
        "放在两个文件名之间的字符（或文本），整个列表在同一行。默认为逗号。要用空格分隔，请输入一个空格。“过滤”标签页只能读回以逗号、分号、空格或换行分隔的列表"
    ),
    t!(
        "tt_list_newline",
        "Mỗi tên file một hàng (xuống dòng giữa hai tên)",
        "One file name per line (a line break between two names)",
        "每个文件名一行（文件名之间换行）"
    ),
    t!(
        "tt_tab_tools",
        "Lọc file theo danh sách (.txt hoặc thư mục) rồi sao chép/di chuyển sang thư mục bạn chọn",
        "Filter files by a list (.txt or folder) and copy/move them to a folder you choose",
        "按列表（.txt 或文件夹）过滤文件，并复制/移动到你选择的文件夹"
    ),
    t!(
        "tt_tab_preset",
        "Chuyển đổi hàng loạt các file preset trong một thư mục: LR → C1, C1 → C1, LR → LR",
        "Batch-convert the preset files in a folder: LR → C1, C1 → C1, LR → LR",
        "批量转换文件夹中的预设文件：LR → C1、C1 → C1、LR → LR"
    ),
    t!(
        "tt_tab_c1_xmp",
        "Lấy thông số từ .cos, cộng bù trừ rồi ghi vào bản sao của file XMP mẫu",
        "Take the settings from .cos files, add your offsets and write them into a copy of the template XMP",
        "从 .cos 文件读取参数，加上补偿后写入 XMP 模板的副本"
    ),
    t!(
        "tt_tab_nle",
        "Chuyển đổi project Video giữa các phần mềm",
        "Video NLE Project Converter",
        "视频 NLE 项目转换器"
    ),
    t!("tt_tab_about", "Thông tin phần mềm, cài đặt hệ thống", "Software Info and Settings", "软件信息和设置"),
];

fn build(table: &'static [(&'static str, [&'static str; 3])]) -> HashMap<&'static str, [&'static str; 3]> {
    let mut map = HashMap::with_capacity(table.len());
    for (k, v) in table {
        map.insert(*k, *v);
    }
    map
}

fn texts() -> &'static HashMap<&'static str, [&'static str; 3]> {
    static MAP: OnceLock<HashMap<&'static str, [&'static str; 3]>> = OnceLock::new();
    MAP.get_or_init(|| build(TEXTS))
}

fn tooltips() -> &'static HashMap<&'static str, [&'static str; 3]> {
    static MAP: OnceLock<HashMap<&'static str, [&'static str; 3]>> = OnceLock::new();
    MAP.get_or_init(|| build(TOOLTIPS))
}

/// Văn bản theo ngôn ngữ; thiếu khoá thì trả lại chính khoá.
pub fn tr(lang: Lang, key: &str) -> &str {
    match texts().get(key) {
        Some(v) => v[lang.index()],
        None => key,
    }
}

/// Gợi ý (tooltip); thiếu khoá thì chuỗi rỗng.
pub fn tooltip(lang: Lang, key: &str) -> &'static str {
    tooltips().get(key).map(|v| v[lang.index()]).unwrap_or("")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_duplicate_keys() {
        for table in [TEXTS, TOOLTIPS] {
            let mut seen = std::collections::HashSet::new();
            for (k, _) in table {
                assert!(seen.insert(*k), "khoá trùng: {k}");
            }
        }
    }

    #[test]
    fn every_entry_is_filled_for_all_languages() {
        for (k, v) in TEXTS.iter().chain(TOOLTIPS.iter()) {
            for (i, s) in v.iter().enumerate() {
                assert!(!s.is_empty(), "khoá {k} thiếu bản dịch thứ {i}");
            }
        }
    }

    #[test]
    fn lookup_and_fallback() {
        assert_eq!(tr(Lang::Vi, "btn_login"), "ĐĂNG NHẬP");
        assert_eq!(tr(Lang::En, "btn_login"), "LOGIN");
        assert_eq!(tr(Lang::Cn, "btn_login"), "登录");
        assert_eq!(tr(Lang::En, "khong_ton_tai"), "khong_ton_tai");
        assert_eq!(tooltip(Lang::En, "tt_btn_delete"), "Warning: Permanent deletion cannot be undone!");
        assert_eq!(tooltip(Lang::Vi, "khong_ton_tai"), "");
    }

    #[test]
    fn language_codes_round_trip() {
        for l in Lang::ALL {
            assert_eq!(Lang::from_code(l.code()), l);
        }
        assert_eq!(Lang::from_code("xx"), Lang::Vi);
    }
}
