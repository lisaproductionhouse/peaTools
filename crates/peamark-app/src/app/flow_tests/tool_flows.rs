//! Luồng của các công cụ: bấm nút -> việc nền -> server giả -> log, số dư, hộp thoại.
//!
//! Giao diện từng trang được kiểm tra riêng ở `every_page_renders_in_every_state_theme_and_language`; ở đây gọi thẳng
//! các hàm xử lý nút bấm (`click_*`) để kiểm chứng thứ tự: kiểm tra đầu vào -> trừ phí -> làm việc -> ghi log sử dụng.

use std::{
    fs,
    path::{Path, PathBuf},
};

use peamark_core::{
    i18n::tooltip,
    tools::{
        clean::CleanMode,
        convert::{self as convert_core, BatchItem, C1Checks, C1Mode, C1OffsetText, C1Offsets, PresetMode},
        filter::{ListFormat, ListOutput, newline},
        nle::{self as nle_core, NleApp},
        pytext,
        transfer::{MatchMode, QUICK_EXTS},
        wbquery,
    },
};

use super::{
    transfer_flows::{find_text, page_texts, render_at_size},
    *,
};
use crate::tools::{
    LogBox, LogKind, fill,
    filter::{ExtPick, FilterState, ListJoin, ListMode},
    nle::Unsaved as NleUnsaved,
};
use crate::ui::{SETTINGS_COLUMN_WIDTH, SETTINGS_GUEST_COLUMN_WIDTH};

const MIB: u64 = 1024 * 1024;

// ----- Công cụ phụ -----------------------------------------------------------------------------------------------

/// File thưa có đúng kích thước `size` (không tốn đĩa).
fn sparse(path: &Path, size: u64) {
    fs::File::create(path).unwrap().set_len(size).unwrap();
}

pub(super) fn write(path: &Path, text: &str) {
    fs::write(path, text).unwrap();
}

/// App đã đăng nhập (token `jwt.new`, 12 Gold) và đã tải bảng giá `costs` từ server.
pub(super) fn logged_in(name: &str, costs: Value) -> Harness {
    let config = json!({"latest_version": "0.0.1", "notifications": [], "costs": costs}).to_string();
    let mut h = Harness::new(name, Setup::default(), Script { config, ..Script::default() });
    h.pump_sync_done();
    h.enter(Scenario::LoggedIn);
    h
}

pub(super) fn text(key: &'static str) -> &'static str {
    tr(Lang::Vi, key)
}

pub(super) fn dir_text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn info_dialog(h: &Harness) -> (&'static str, String) {
    match &h.app.dialog {
        Some(Dialog::Info { title_key, text }) => (title_key, text.clone()),
        other => panic!("cần hộp thoại thông báo, thấy {other:?}"),
    }
}

// ----- Dung lượng ------------------------------------------------------------------------------------------------

/// Bốn file RAW 4+5+3+4 MiB, hạn mức 9 MiB, chế độ Lần lượt (mặc định của tab, không đặt lại ở đây; chọn A rồi B vì 4+5 = 9
/// vừa đủ).
fn space_fixture(h: &mut Harness) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (name, mib) in [("A.ARW", 4), ("B.ARW", 5), ("C.ARW", 3), ("D.ARW", 4)] {
        sparse(&dir.path().join(name), mib * MIB);
    }
    let st = &mut h.app.tools.space;
    st.dirs = vec![dir_text(dir.path())];
    st.include_dirs = false;
    st.include_raw = true;
    st.limit = "0.0087890625".into(); // đúng 9 MiB
    dir
}

/// `true` nếu dòng chữ `label` được vẽ bằng font đậm: trên thanh chọn chế độ, đó là ô đang được chọn.
fn text_is_bold(out: &egui::FullOutput, label: &str) -> bool {
    fn find(shape: &egui::epaint::Shape, label: &str) -> Option<bool> {
        match shape {
            egui::epaint::Shape::Text(t) if t.galley.text() == label => Some(
                t.galley.job.sections.first().is_some_and(|s| s.format.font_id.family == crate::theme::bold_family()),
            ),
            egui::epaint::Shape::Vec(list) => list.iter().find_map(|s| find(s, label)),
            _ => None,
        }
    }
    out.shapes
        .iter()
        .find_map(|clipped| find(&clipped.shape, label))
        .unwrap_or_else(|| panic!("không thấy chữ {label:?}"))
}

/// Thanh chọn cách tính của tab Dung lượng: "Lần lượt" đứng trước và được chọn sẵn, "Tổ hợp" đứng sau, cùng một hàng, ở mọi
/// ngôn ngữ và cỡ cửa sổ. Bấm "Tổ hợp" thì chuyển sang chế độ đó (và bấm "Lần lượt" thì quay lại).
#[test]
fn the_space_tab_lists_sequential_first_and_starts_in_it() {
    for lang in Lang::ALL {
        let code = lang.code();
        let mut h = Harness::new(&format!("space_modes_{code}"), Setup { lang, ..Setup::default() }, Script::default());
        h.enter(Scenario::LoggedIn);
        h.app.page = Page::Space;
        assert!(h.app.tools.space.sequential, "{code}: vừa mở app là chế độ Lần lượt");
        let (seq, knap) = (tr(lang, "btn_toggle_seq"), tr(lang, "btn_toggle_knap"));

        for (width, height) in [(1120.0, 740.0), (900.0, 620.0)] {
            let out = render_at_size(&mut h, width, height);
            let what = format!("{code}/{width}x{height}");
            let (seq_at, seq_rect) = find_text(&out, seq);
            let (knap_at, knap_rect) = find_text(&out, knap);
            assert!(seq_at.x < knap_at.x, "{what}: {seq:?} phải đứng trước {knap:?}: {seq_at:?} / {knap_at:?}");
            assert!((seq_at.y - knap_at.y).abs() < 2.0, "{what}: hai ô phải cùng một hàng: {seq_at:?} / {knap_at:?}");
            // Chữ Hán không có nét vẽ trong bộ font của test (xem `find_text`): khung chỉ kiểm tra được ở tiếng Việt và Anh.
            if let (Some(a), Some(b)) = (seq_rect, knap_rect) {
                assert!(a.max.x <= b.min.x, "{what}: hai nhãn không được chồng lên nhau: {a:?} / {b:?}");
            }
            assert!(text_is_bold(&out, seq), "{what}: Lần lượt phải là ô đang chọn");
            assert!(!text_is_bold(&out, knap), "{what}: Tổ hợp không được chọn sẵn");
            out.drop_without_applying_deltas();
        }

        // Bấm "Tổ hợp" -> chế độ Tổ hợp, ô đậm đổi theo; bấm "Lần lượt" -> quay lại. Bản Trung không bấm được theo chữ: bộ font
        // của test không có chữ Hán nên nhãn không có nét vẽ để nhắm tới (xem `find_text`).
        if lang == Lang::Cn {
            continue;
        }
        h.click_label(knap);
        assert!(!h.app.tools.space.sequential, "{code}: bấm Tổ hợp phải đổi chế độ");
        let out = render_at_size(&mut h, 1120.0, 740.0);
        assert!(text_is_bold(&out, knap) && !text_is_bold(&out, seq), "{code}: ô đậm phải chuyển sang Tổ hợp");
        out.drop_without_applying_deltas();
        h.click_label(seq);
        assert!(h.app.tools.space.sequential, "{code}: bấm Lần lượt phải quay lại chế độ Lần lượt");
    }
}

/// Chế độ chọn ở thanh chọn là chế độ mà lần quét kế tiếp dùng và ghi vào log sử dụng (`sequential_mode`): mặc định là Lần
/// lượt, bấm "Tổ hợp" thì lần quét sau ghi `false`.
#[test]
fn the_space_scan_uses_the_mode_picked_on_the_bar() {
    let mut h = logged_in("space_mode_bar", json!({}));
    let _dir = space_fixture(&mut h);
    h.app.page = Page::Space;
    h.app.click_space_scan();
    h.pump_until("Dung lượng xong", |a| !a.tools.space.busy);
    h.pump_until_requests("log_usage", |r| r.iter().any(|x| x.path == "/log_usage.php"));
    let first = h.server.requests_to("/log_usage.php").pop().unwrap();
    assert_has(&field(&first, "details"), "\"sequential_mode\": true", "mặc định là Lần lượt");

    h.click_label(text("btn_toggle_knap"));
    h.app.click_space_scan();
    h.pump_until("Dung lượng xong lần hai", |a| !a.tools.space.busy);
    h.pump_until_requests("log_usage lần hai", |r| r.iter().filter(|x| x.path == "/log_usage.php").count() == 2);
    let second = h.server.requests_to("/log_usage.php").pop().unwrap();
    assert_has(&field(&second, "details"), "\"sequential_mode\": false", "đã chọn Tổ hợp");
}

#[test]
fn space_free_run_picks_logs_and_records_usage_without_charging() {
    let mut h = logged_in("space_free", json!({}));
    let _dir = space_fixture(&mut h);
    h.app.tools.space.selected = Vec::new();

    h.app.click_space_scan();
    assert!(h.app.tools.space.busy, "nút phải bị khoá ngay khi bấm");
    h.pump_until_requests("log_usage", |r| r.iter().any(|x| x.path == "/log_usage.php"));
    h.pump_until("Dung lượng xong", |a| !a.tools.space.busy);

    let st = &h.app.tools.space;
    let names: Vec<&str> = st.selected.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(names, ["A.ARW", "B.ARW"]);
    let log = st.log.text();
    assert_has(&log, " • A.ARW (0.0039 GB)", "dòng file A");
    assert_has(&log, " • B.ARW (0.0049 GB)", "dòng file B");
    assert_has(&log, &format!("{}: 0.0088 GB", text("lbl_total_caps")), "dòng tổng");
    assert_eq!(st.log.lines().last().map(|l| l.kind), Some(LogKind::Total));

    // Miễn phí: không gọi deduct_balance.php; log_usage đúng khoá và đúng thứ tự trường như json.dumps của Python.
    assert!(h.server.requests_to("/deduct_balance.php").is_empty());
    let usage = h.server.requests_to("/log_usage.php");
    assert_eq!(usage.len(), 1);
    assert_eq!(usage[0].header("authorization"), Some("Bearer jwt.new"));
    assert_eq!(field(&usage[0], "tool_name"), "optimize");
    assert_eq!(field(&usage[0], "gold_deducted"), "0");
    assert_eq!(field(&usage[0], "coin_deducted"), "0");
    assert_eq!(
        field(&usage[0], "details"),
        r#"{"limit_gb": "0.0087890625", "sequential_mode": true, "start_file": "", "files_selected": 2}"#
    );
}

#[test]
fn space_combination_mode_fills_the_limit_exactly() {
    let mut h = logged_in("space_knap", json!({}));
    let _dir = space_fixture(&mut h);
    let st = &mut h.app.tools.space;
    st.sequential = false;
    st.limit = "0.0078125".into(); // 8 MiB: A+D hoặc B+C đều đủ 8

    h.app.click_space_scan();
    h.pump_until("Dung lượng xong", |a| !a.tools.space.busy && !a.tools.space.selected.is_empty());
    let total: u64 = h.app.tools.space.selected.iter().map(|i| i.size).sum();
    assert_eq!(total, 8 * MIB);
    assert_has(&h.app.tools.space.log.text(), &format!("{}: 0.0078 GB", text("lbl_total_caps")), "dòng tổng");
}

#[test]
fn space_paid_run_charges_first_then_applies_balance_and_logs_the_amounts() {
    let mut h = logged_in("space_paid", json!({"opt": 2}));
    let _dir = space_fixture(&mut h);
    h.set_script(|s| s.deduct = ok_deduct(10, 3, 2, 0));

    h.app.click_space_scan();
    h.pump_until_requests("log_usage", |r| r.iter().any(|x| x.path == "/log_usage.php"));
    h.pump_until("Dung lượng xong", |a| !a.tools.space.busy);

    // Trừ phí trước, ghi log sau; số vừa trừ đi cùng log của đúng lần chạy này.
    let order = paths(&h.server.requests());
    let deduct_at = order.iter().position(|p| p == "POST /deduct_balance.php").unwrap();
    let usage_at = order.iter().position(|p| p == "POST /log_usage.php").unwrap();
    assert!(deduct_at < usage_at, "thứ tự request: {order:?}");
    let deduct = &h.server.requests_to("/deduct_balance.php")[0];
    assert_eq!(deduct.header("authorization"), Some("Bearer jwt.new"));
    assert_eq!(field(deduct, "tool_key"), "opt");
    let usage = &h.server.requests_to("/log_usage.php")[0];
    assert_eq!(field(usage, "gold_deducted"), "2");
    assert_eq!(field(usage, "coin_deducted"), "0");

    let account = h.app.session.account();
    assert_eq!((account.gold, account.coin), (10, 3));
    assert_eq!(h.app.tools.space.selected.len(), 2);
}

#[test]
fn space_payment_rejected_shows_the_server_message_and_does_nothing_else() {
    let mut h = logged_in("space_rejected", json!({"opt": 2}));
    let _dir = space_fixture(&mut h);
    h.set_script(|s| s.deduct = json!({"status": "error", "message": "Không đủ số dư"}).to_string());

    h.app.click_space_scan();
    h.pump_until("hộp thoại lỗi", |a| a.dialog.is_some());
    h.pump_until("Dung lượng xong", |a| !a.tools.space.busy);
    h.settle(100);

    assert_eq!(info_dialog(&h), ("title_payment_failed", "Không đủ số dư".to_string()));
    assert!(h.app.tools.space.selected.is_empty());
    assert!(h.server.requests_to("/log_usage.php").is_empty(), "thất bại thì không ghi log sử dụng");
    assert_eq!(h.app.session.account().gold, 12, "số dư giữ nguyên");

    // Server không trả lý do: dùng câu "Lỗi không xác định!".
    h.app.dialog = None;
    h.set_script(|s| s.deduct = json!({"status": "error"}).to_string());
    h.app.click_space_scan();
    h.pump_until("hộp thoại lỗi", |a| a.dialog.is_some());
    assert_eq!(info_dialog(&h), ("title_payment_failed", text("msg_unknown_error").to_string()));
}

#[test]
fn space_payment_connection_error_is_reported_separately() {
    let mut h = logged_in("space_conn", json!({"opt": 2}));
    let _dir = space_fixture(&mut h);
    h.set_script(|s| {
        s.deduct = "{}".into();
        s.deduct_status = 500;
    });

    h.app.click_space_scan();
    h.pump_until("hộp thoại lỗi", |a| a.dialog.is_some());
    let (title, body) = info_dialog(&h);
    assert_eq!(title, "title_conn_error");
    assert!(body.starts_with(text("msg_cannot_deduct")), "nội dung: {body}");
    h.pump_until("Dung lượng xong", |a| !a.tools.space.busy);
    assert!(h.app.tools.space.selected.is_empty());
}

#[test]
fn space_invalid_limits_warn_before_scanning_or_charging() {
    let mut h = logged_in("space_invalid", json!({"opt": 2}));
    let _dir = space_fixture(&mut h);

    let cases = [
        ("abc", "0", "msg_invalid_value"),
        ("0", "0", "msg_invalid_value"),
        ("1", "2", "msg_invalid_value"), // đã dùng nhiều hơn hạn mức
        ("3000", "0", "msg_limit_too_large"),
    ];
    for (limit, minus, key) in cases {
        h.app.dialog = None;
        // Python xoá lựa chọn cũ ngay khi bấm nút, kể cả khi giá trị nhập sai.
        h.app.tools.space.selected = vec![peamark_core::tools::space::PoolItem {
            dir: PathBuf::from("x"),
            name: "x".into(),
            size: 1,
            group: vec!["x".into()],
            explorer: Arc::new(vec!["x".into()]),
        }];
        h.app.tools.space.limit = limit.into();
        h.app.tools.space.minus = minus.into();
        h.app.click_space_scan();
        assert_eq!(info_dialog(&h), ("dlg_warning", text(key).to_string()), "limit={limit} minus={minus}");
        assert!(!h.app.tools.space.busy);
        assert!(h.app.tools.space.selected.is_empty(), "lựa chọn cũ phải bị xoá");
    }
    h.settle(100);
    assert!(h.server.requests_to("/deduct_balance.php").is_empty());
    assert!(h.server.requests_to("/log_usage.php").is_empty());
}

#[test]
fn space_empty_result_is_free_and_selecting_nothing_still_costs() {
    let mut h = logged_in("space_empty", json!({"opt": 2}));
    let empty = tempfile::tempdir().unwrap();
    let st = &mut h.app.tools.space;
    st.dirs = vec![dir_text(empty.path())];
    st.include_dirs = false;
    st.include_raw = true;

    // Không có file hợp lệ: báo ngay, không trừ phí.
    h.app.click_space_scan();
    h.pump_until("Dung lượng xong", |a| !a.tools.space.busy);
    assert_eq!(h.app.tools.space.log.text(), text("msg_no_valid_files"));
    assert_eq!(h.app.tools.space.log.lines()[0].kind, LogKind::Hint);
    h.settle(100);
    assert!(h.server.requests_to("/deduct_balance.php").is_empty());

    // Có file nhưng không file nào vừa hạn mức: vẫn trừ phí và ghi log với files_selected = 0 (như Python).
    sparse(&empty.path().join("BIG.ARW"), 5 * MIB);
    h.app.tools.space.limit = "0.0009765625".into(); // 1 MiB
    h.app.click_space_scan();
    h.pump_until_requests("log_usage", |r| r.iter().any(|x| x.path == "/log_usage.php"));
    h.pump_until("Dung lượng xong", |a| !a.tools.space.busy);
    assert!(h.app.tools.space.selected.is_empty());
    assert_has(&h.app.tools.space.log.text(), &format!("{}: 0.0000 GB", text("lbl_total_caps")), "dòng tổng");
    assert_eq!(h.server.requests_to("/deduct_balance.php").len(), 1);
    let usage = &h.server.requests_to("/log_usage.php")[0];
    assert!(field(usage, "details").ends_with(r#""files_selected": 0}"#));
}

#[test]
fn space_start_file_skips_earlier_names_and_is_logged_without_extension() {
    let mut h = logged_in("space_start", json!({}));
    let _dir = space_fixture(&mut h);
    h.app.tools.space.start_file = "C.ARW".into();
    h.app.tools.space.limit = "1".into();

    h.app.click_space_scan();
    h.pump_until_requests("log_usage", |r| r.iter().any(|x| x.path == "/log_usage.php"));
    h.pump_until("Dung lượng xong", |a| !a.tools.space.busy);
    let names: Vec<&str> = h.app.tools.space.selected.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(names, ["C.ARW", "D.ARW"]);
    let usage = &h.server.requests_to("/log_usage.php")[0];
    assert_eq!(
        field(usage, "details"),
        r#"{"limit_gb": "1", "sequential_mode": true, "start_file": "C", "files_selected": 2}"#
    );
}

#[test]
fn space_explorer_button_hands_the_selection_to_the_hook_and_reports_failures() {
    let mut h = logged_in("space_reveal", json!({}));
    let _dir = space_fixture(&mut h);

    // Chưa có lựa chọn thì nút không làm gì.
    h.app.click_space_reveal();
    assert!(!h.app.tools.space.busy);
    assert!(h.picks.lock().unwrap().reveals.is_empty());

    h.app.click_space_scan();
    h.pump_until("Dung lượng xong", |a| !a.tools.space.busy && !a.tools.space.selected.is_empty());
    h.app.click_space_reveal();
    assert!(h.app.tools.space.busy);
    let out = h.frame();
    assert!(commands_of(&out).contains(&ViewportCommand::Minimized(true)), "cửa sổ phải thu nhỏ như iconify()");
    out.drop_without_applying_deltas();
    h.pump_until("Explorer xong", |a| !a.tools.space.busy);
    {
        let picks = h.picks.lock().unwrap();
        assert_eq!(picks.reveals.len(), 1);
        assert_eq!(picks.reveals[0].len(), 1);
        assert_eq!(picks.reveals[0][0].names, ["A.ARW", "B.ARW"]);
    }
    assert!(h.app.toast.is_none());

    // Lỗi từ hệ điều hành hiện thành thông báo nhanh.
    h.picks.lock().unwrap().reveal_error = Some("boom".into());
    h.app.click_space_reveal();
    h.pump_until("thông báo lỗi", |a| a.toast.is_some());
    assert_eq!(h.app.toast.as_ref().unwrap().text, fill(text("msg_explorer_failed"), &[("e", "boom")]));
    h.pump_until("Explorer xong", |a| !a.tools.space.busy);
}

#[test]
fn space_browse_fills_the_row_with_the_normalised_path_and_cancel_keeps_it() {
    let mut h = logged_in("space_browse", json!({}));
    let target = tempfile::tempdir().unwrap();
    h.app.tools.space.dirs = vec!["C:\\cu".into()];
    h.app.space_add_dir();
    assert_eq!(h.app.tools.space.dirs.len(), 2);

    // Người dùng huỷ hộp chọn: giữ nguyên.
    h.app.browse_dir(BrowseTarget::Space(1));
    assert_eq!(h.app.tools.space.dirs[1], "");
    // Chọn thư mục: ô nhận đường dẫn đã chuẩn hoá, hộp chọn mở sẵn ở giá trị cũ của ô.
    let picked = PathBuf::from(format!("{}{}", target.path().display(), std::path::MAIN_SEPARATOR));
    h.picks.lock().unwrap().folders.push_back(Some(picked));
    h.app.browse_dir(BrowseTarget::Space(0));
    assert_eq!(h.app.tools.space.dirs[0], dir_text(target.path()));
    let calls = h.picks.lock().unwrap().folder_calls.clone();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[1], (text("title_pick_dir").to_string(), "C:\\cu".to_string()));

    // Luôn giữ ít nhất một ô.
    h.app.space_remove_dir(1);
    h.app.space_remove_dir(0);
    assert_eq!(h.app.tools.space.dirs.len(), 1);
}

#[test]
fn tools_do_nothing_for_guests() {
    let mut h = Harness::new("tool_guest", Setup::default(), Script::default());
    h.pump_sync_done();
    let _dir = space_fixture(&mut h);
    h.app.click_space_scan();
    assert!(!h.app.tools.space.busy);
    h.app.click_clean_scan();
    assert!(!h.app.tools.clean.busy);
    h.app.click_build_list();
    h.app.click_transfer_start();
    assert!(!h.app.tools.filter.busy);
    assert!(h.picks.lock().unwrap().folder_calls.is_empty(), "khách vãng lai thì chưa hỏi nơi lưu");
    h.settle(100);
    assert!(h.server.requests_to("/deduct_balance.php").is_empty());
}

// ----- Dọn dẹp ---------------------------------------------------------------------------------------------------

/// RAW có sidecar (giữ lại) và hai sidecar mồ côi (rác).
fn clean_fixture(h: &mut Harness) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    write(&dir.path().join("IMG_1.ARW"), "raw");
    write(&dir.path().join("IMG_1.XMP"), "xmp");
    write(&dir.path().join("LOST_1.XMP"), "x");
    write(&dir.path().join("LOST_2.XMP"), "xx");
    h.app.tools.clean.dir = dir_text(dir.path());
    h.app.tools.clean.mode = CleanMode::Sidecar;
    dir
}

fn clean_header(n: usize) -> String {
    fill(text("msg_clean_found"), &[("n", &n.to_string()), ("mb", "0.00")])
}

#[test]
fn clean_scan_lists_orphans_and_logs_usage() {
    let mut h = logged_in("clean_scan", json!({}));
    let _dir = clean_fixture(&mut h);

    // Chưa quét thì hai nút dời/xoá bị khoá.
    assert!(!h.app.tools.clean.can_act());
    h.app.click_clean_scan();
    assert!(h.app.tools.clean.busy);
    h.pump_until_requests("log_usage", |r| r.iter().any(|x| x.path == "/log_usage.php"));
    h.pump_until("Dọn dẹp xong", |a| !a.tools.clean.busy);

    let st = &h.app.tools.clean;
    assert!(st.can_act());
    let mut names: Vec<&str> = st.scan.files.iter().map(|f| f.name.as_str()).collect();
    names.sort_unstable();
    assert_eq!(names, ["LOST_1.XMP", "LOST_2.XMP"]);
    let lines: Vec<&str> = st.log.lines().iter().map(|l| l.text.as_str()).collect();
    assert_eq!(lines[0], clean_header(2));
    assert_eq!(st.log.lines()[0].kind, LogKind::Header);
    assert!(lines.contains(&" • LOST_1.XMP") && lines.contains(&" • LOST_2.XMP"), "log: {lines:?}");

    let usage = &h.server.requests_to("/log_usage.php")[0];
    assert_eq!(field(usage, "tool_name"), "clean");
    assert_eq!(field(usage, "details"), r#"{"mode": "SIDECAR", "files_found": 2}"#);
    assert!(h.server.requests_to("/deduct_balance.php").is_empty());
}

#[test]
fn clean_invalid_directory_is_reported_without_charging() {
    let mut h = logged_in("clean_invalid", json!({"clean": 1}));
    h.app.tools.clean.dir = dir_text(&PathBuf::from("/khong/ton/tai/dau"));
    h.app.click_clean_scan();
    assert!(!h.app.tools.clean.busy);
    assert_eq!(h.app.tools.clean.log.text(), text("msg_invalid_dir"));
    assert_eq!(h.app.tools.clean.log.lines()[0].kind, LogKind::Error);
    h.settle(100);
    assert!(h.server.requests_to("/deduct_balance.php").is_empty());
}

#[test]
fn clean_move_to_trash_rescans_without_charging_or_logging_again() {
    let mut h = logged_in("clean_move", json!({"clean": 1}));
    let dir = clean_fixture(&mut h);
    h.set_script(|s| s.deduct = ok_deduct(11, 3, 1, 0));

    h.app.click_clean_scan();
    h.pump_until_requests("log_usage", |r| r.iter().any(|x| x.path == "/log_usage.php"));
    h.pump_until("quét xong", |a| !a.tools.clean.busy);
    assert_eq!(h.app.session.account().gold, 11);

    h.app.click_clean_trash();
    assert!(h.app.tools.clean.busy);
    h.pump_until("dời xong", |a| !a.tools.clean.busy);

    // File đã sang Trash; sidecar có RAW đi kèm còn nguyên.
    assert!(!dir.path().join("LOST_1.XMP").exists());
    assert!(dir.path().join("Trash").join("LOST_1.XMP").exists());
    assert!(dir.path().join("IMG_1.XMP").exists(), "sidecar có RAW đi kèm phải còn nguyên");
    // Giống Python: `os.walk` đi cả vào Trash, ở đó hai sidecar không còn RAW nào nên lại bị coi là rác. Danh sách
    // quét lại vì vậy vẫn có hai file, giờ nằm trong Trash (bấm tiếp sẽ lồng thêm một tầng Trash).
    assert_eq!(h.app.tools.clean.log.lines()[0].text, clean_header(2));
    assert!(h.app.tools.clean.scan.files.iter().all(|f| f.dir.ends_with("Trash")));
    assert!(h.app.tools.clean.can_act());
    h.settle(150);
    assert_eq!(h.server.requests_to("/deduct_balance.php").len(), 1, "chỉ nút QUÉT tính phí");
    assert_eq!(h.server.requests_to("/log_usage.php").len(), 1, "quét lại sau khi dời không ghi log");
}

/// Thư mục tạm của nút dời tên là `Trash` (không còn `To_Delete`), và nhãn lẫn gợi ý của nút nói đúng như vậy ở cả ba
/// ngôn ngữ, không còn khoá i18n của tên cũ.
#[test]
fn the_clean_move_button_and_its_folder_are_called_trash_in_every_language() {
    assert_eq!(peamark_core::tools::TRASH_DIR, "Trash");
    for (lang, code) in [(Lang::Vi, "vi"), (Lang::En, "en"), (Lang::Cn, "zh")] {
        let label = tr(lang, "btn_trash");
        let tip = tooltip(lang, "tt_btn_trash");
        assert!(label.to_lowercase().contains("trash"), "{code}: nhãn nút phải gọi là Trash, đang là {label:?}");
        assert!(tip.contains("Trash"), "{code}: gợi ý phải nhắc thư mục Trash, đang là {tip:?}");
        for shown in [label, tip] {
            let lower = shown.to_lowercase();
            assert!(
                !lower.contains("to_delete") && !lower.contains("to delete"),
                "{code}: còn nhắc tên cũ To_Delete trong {shown:?}"
            );
        }
    }
    // Khoá của tên cũ đã bị bỏ: tra ra chính khoá (không có bản dịch) thay vì một câu cũ còn sót.
    assert_eq!(tr(Lang::Vi, "btn_predel"), "btn_predel");
    assert!(tooltip(Lang::Vi, "tt_btn_predel").is_empty());
}

#[test]
fn clean_non_raw_mode_moves_copies_next_to_their_raw_and_the_rescan_comes_back_empty() {
    let mut h = logged_in("clean_nonraw", json!({}));
    let dir = tempfile::tempdir().unwrap();
    for name in ["IMG_1.ARW", "IMG_1.JPG", "IMG_2.ARW", "IMG_2.PNG", "IMG_3.JPG"] {
        write(&dir.path().join(name), "x");
    }
    let st = &mut h.app.tools.clean;
    st.dir = dir_text(dir.path());
    st.mode = CleanMode::NonRaw;
    st.keep.png = true; // PNG được giữ lại

    h.app.click_clean_scan();
    h.pump_until("quét xong", |a| !a.tools.clean.busy && a.tools.clean.can_act());
    let names: Vec<&str> = h.app.tools.clean.scan.files.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["IMG_1.JPG"], "chỉ JPG có RAW gốc mới là rác; IMG_3.JPG không có RAW; PNG được giữ");
    let usage = &h.server.requests_to("/log_usage.php")[0];
    assert_eq!(field(usage, "details"), r#"{"mode": "NON_RAW", "files_found": 1}"#);

    h.app.click_clean_trash();
    h.pump_until("dời xong", |a| !a.tools.clean.busy);
    assert!(dir.path().join("Trash").join("IMG_1.JPG").exists());
    assert!(dir.path().join("IMG_1.ARW").exists() && dir.path().join("IMG_3.JPG").exists());
    assert_eq!(h.app.tools.clean.log.lines()[0].text, clean_header(0));
    assert!(!h.app.tools.clean.can_act(), "danh sách trống thì hai nút dời/xoá bị khoá");
}

#[test]
fn clean_delete_needs_confirmation_and_rescans_for_free() {
    let mut h = logged_in("clean_delete", json!({"clean": 1}));
    let dir = clean_fixture(&mut h);
    h.app.click_clean_scan();
    h.pump_until("quét xong", |a| !a.tools.clean.busy && a.tools.clean.can_act());

    h.app.click_clean_delete();
    assert_eq!(
        h.app.dialog,
        Some(Dialog::Confirm {
            title_key: "title_confirm",
            text: tooltip(Lang::Vi, "tt_btn_delete").to_string(),
            action: ConfirmAction::CleanDelete,
        })
    );
    assert!(dir.path().join("LOST_1.XMP").exists(), "chưa xác nhận thì chưa xoá");

    // Trả lời Không: không có gì xảy ra.
    h.app.dialog = None;
    h.app.answer_confirm(ConfirmAction::CleanDelete, false);
    assert!(!h.app.tools.clean.busy);
    assert!(dir.path().join("LOST_1.XMP").exists());

    // Trả lời Có: xoá hẳn rồi quét lại.
    h.app.answer_confirm(ConfirmAction::CleanDelete, true);
    h.pump_until("xoá xong", |a| !a.tools.clean.busy);
    assert!(!dir.path().join("LOST_1.XMP").exists() && !dir.path().join("LOST_2.XMP").exists());
    assert!(!dir.path().join("Trash").exists());
    assert_eq!(h.app.tools.clean.log.lines()[0].text, clean_header(0));
    h.settle(150);
    assert_eq!(h.server.requests_to("/deduct_balance.php").len(), 1);
    assert_eq!(h.server.requests_to("/log_usage.php").len(), 1);
}

#[test]
fn clean_dialog_is_drawn_with_yes_no_and_escape_means_no() {
    let mut h = logged_in("clean_dialog", json!({}));
    let dir = clean_fixture(&mut h);
    h.app.click_clean_scan();
    h.pump_until("quét xong", |a| !a.tools.clean.busy && a.tools.clean.can_act());
    h.app.click_clean_delete();
    let shown = h.render(3);
    assert_has(&shown, text("title_confirm"), "tiêu đề");
    assert_has(&shown, tooltip(Lang::Vi, "tt_btn_delete"), "nội dung cảnh báo");
    assert_has(&shown, text("dlg_yes"), "nút Có");
    assert_has(&shown, text("dlg_no"), "nút Không");

    // Esc đóng hộp thoại và coi như trả lời Không.
    let mut input = raw();
    input.events.push(egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: Some(egui::Key::Escape),
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    });
    h.frame_with(input).drop_without_applying_deltas();
    h.step();
    assert!(h.app.dialog.is_none());
    h.settle(100);
    assert!(dir.path().join("LOST_1.XMP").exists());
    assert!(!h.app.tools.clean.busy);
}

#[test]
fn clean_payment_rejected_keeps_the_previous_state() {
    let mut h = logged_in("clean_rejected", json!({"clean": 1}));
    let _dir = clean_fixture(&mut h);
    h.set_script(|s| s.deduct = json!({"status": "error", "message": "Hết Gold"}).to_string());
    h.app.click_clean_scan();
    h.pump_until("hộp thoại lỗi", |a| a.dialog.is_some());
    h.pump_until("Dọn dẹp xong", |a| !a.tools.clean.busy);
    assert_eq!(info_dialog(&h), ("title_payment_failed", "Hết Gold".to_string()));
    assert!(h.app.tools.clean.scan.files.is_empty());
    assert!(h.app.tools.clean.log.is_empty());
    h.settle(100);
    assert!(h.server.requests_to("/log_usage.php").is_empty());
}

// ----- Dữ liệu mẫu của hai tab nhóm file (Tạo list, Lọc file) ---------------------------------------------------

/// `root/proj` có RAW (một cái kèm sidecar) và `root/client` là thư mục khách trả về (có một ảnh không có RAW).
struct Shoot {
    root: tempfile::TempDir,
}

impl Shoot {
    fn proj(&self) -> PathBuf {
        self.root.path().join("proj")
    }
    fn client(&self) -> PathBuf {
        self.root.path().join("client")
    }
}

fn shoot() -> Shoot {
    let shoot = Shoot { root: tempfile::tempdir().unwrap() };
    fs::create_dir_all(shoot.proj()).unwrap();
    fs::create_dir_all(shoot.client()).unwrap();
    for name in ["IMG_0001.ARW", "IMG_0001.XMP", "IMG_0002.ARW", "IMG_0003.ARW"] {
        write(&shoot.proj().join(name), name);
    }
    for name in ["IMG_0001.JPG", "IMG_0003.JPG", "IMG_0009.JPG"] {
        write(&shoot.client().join(name), name);
    }
    shoot
}

fn a_log_is_empty(h: &Harness) -> bool {
    h.app.tools.filter.log.is_empty()
}

#[test]
fn build_list_writes_the_txt_charges_and_logs_the_extensions() {
    let mut h = logged_in("build_list", json!({"tools": 1}));
    let shoot = shoot();
    h.set_script(|s| s.deduct = ok_deduct(11, 3, 1, 0));
    h.app.tools.filter.list_dir = dir_text(&shoot.client());

    h.app.click_build_list();
    h.pump_until_requests("log_usage", |r| r.iter().any(|x| x.path == "/log_usage.php"));
    h.pump_until("Tạo list xong", |a| !a.tools.filter.busy);

    let out = shoot.client().join("client.txt");
    assert_eq!(default_list_names(&out), CLIENT_JPGS, "chưa đổi gì thì các tên cách nhau bởi dấu phẩy");
    assert!(!fs::read_to_string(&out).unwrap().contains('\n'), "cả danh sách nằm trên một hàng");
    assert_eq!(h.app.tools.filter.list_log.text(), fill(text("msg_list_created"), &[("path", &out.to_string_lossy())]));
    assert!(a_log_is_empty(&h), "kết quả Tạo list không được ghi vào log của tab Lọc file");
    assert_eq!(h.app.session.account().gold, 11);
    let usage = &h.server.requests_to("/log_usage.php")[0];
    assert_eq!(field(usage, "tool_name"), "Build List");
    assert_eq!(field(usage, "details"), r#"{"extensions": [".JPG"]}"#);
    assert_eq!(field(usage, "gold_deducted"), "1");
}

#[test]
fn build_list_without_matches_still_charges_but_logs_no_usage() {
    let mut h = logged_in("build_empty", json!({"tools": 1}));
    let shoot = shoot();
    h.app.tools.filter.list_dir = dir_text(&shoot.proj()); // chỉ có .ARW/.XMP, không có .JPG

    h.app.click_build_list();
    h.pump_until("Tạo list xong", |a| !a.tools.filter.busy);
    assert_eq!(h.app.tools.filter.list_log.text(), text("msg_list_empty"));
    assert_eq!(h.app.tools.filter.list_log.lines()[0].kind, LogKind::Hint);
    h.settle(150);
    assert_eq!(h.server.requests_to("/deduct_balance.php").len(), 1, "Python trừ phí trước khi biết có file hay không");
    assert!(h.server.requests_to("/log_usage.php").is_empty());
    assert!(!shoot.proj().join("proj.txt").exists());
}

#[test]
fn build_list_needs_an_extension_and_a_real_folder_before_charging() {
    let mut h = logged_in("build_checks", json!({"tools": 1}));
    let shoot = shoot();

    h.app.tools.filter.list_exts = ExtPick::default(); // không tick ô nào, ô "Đuôi khác" trống
    h.app.click_build_list();
    assert_eq!(h.app.tools.filter.list_log.text(), text("msg_no_ext"));
    assert!(!h.app.tools.filter.busy);

    h.app.tools.filter.list_dir = dir_text(&shoot.root.path().join("khong_co"));
    h.app.click_build_list();
    assert_eq!(h.app.tools.filter.list_log.text(), text("msg_invalid_dir"));
    h.settle(100);
    assert!(h.server.requests_to("/deduct_balance.php").is_empty());
    assert!(a_log_is_empty(&h), "lỗi đầu vào của Tạo list chỉ hiện ở tab Tạo list");

    // Đuôi nhập tay được thêm vào danh sách (viết hoa, có dấu chấm).
    let pick = &mut h.app.tools.filter.list_exts;
    pick.ticks = [false; QUICK_EXTS.len()];
    pick.custom = "raf, xmp".into();
    assert_eq!(pick.filter().labels(), [".RAF", ".XMP"]);
}

/// Mở app là tab Tạo list không tick ô nào và có sẵn `jpg` ở ô "Đuôi khác" (vẫn liệt kê `.JPG` như trước, vì ô `.jpeg` không
/// gộp `.jpg`); tab Lọc file tick sẵn bốn đuôi RAW (`.arw .cr3 .dng .nef`) và để trống ô "Đuôi khác". Cả hai không bật "Tất cả".
#[test]
fn each_file_tab_starts_with_its_own_default_extensions() {
    let h = logged_in("filter_defaults", json!({}));
    let st = &h.app.tools.filter;
    assert_eq!(st.list_exts, ExtPick::list_default());
    assert!(!st.list_exts.all && st.list_exts.ticks.iter().all(|on| !on) && st.list_exts.custom == "jpg");
    assert_eq!(st.list_exts.filter().labels(), [".JPG"]);

    assert_eq!(st.transfer.exts, ExtPick::transfer_default());
    assert!(!st.transfer.exts.all && st.transfer.exts.custom.is_empty());
    assert_eq!(st.transfer.exts.ticks, [true, true, true, false, false, true, false]);
    assert_eq!(st.transfer.exts.filter().labels(), [".ARW", ".CR3", ".DNG", ".NEF"]);
}

// ----- Tách tab Tạo list khỏi Lọc file ---------------------------------------------------------------------------

/// Hai tab có log riêng: việc ở tab này không để dấu ở tab kia, dù chung cờ "đang chạy".
#[test]
fn create_list_and_filter_tabs_keep_separate_logs() {
    let mut h = logged_in("list_filter_logs", json!({"tools": 1}));
    let shoot = shoot();
    h.app.tools.filter.list_dir = dir_text(&shoot.client());

    h.app.click_build_list();
    h.pump_until_requests("log_usage", |r| r.iter().any(|x| x.path == "/log_usage.php"));
    h.pump_until("Tạo list xong", |a| !a.tools.filter.busy);
    let created = fill(text("msg_list_created"), &[("path", &shoot.client().join("client.txt").to_string_lossy())]);
    assert_eq!(h.app.tools.filter.list_log.text(), created);
    assert!(a_log_is_empty(&h), "tab Lọc file phải còn trống sau khi tạo list");

    // Lỗi đầu vào của tab Lọc file (thư mục nguồn không có thật) ghi vào log của tab Lọc file, log của Tạo list vẫn
    // nguyên.
    h.app.tools.filter.transfer.source = dir_text(&shoot.root.path().join("khong_co"));
    h.app.click_transfer_start();
    assert_eq!(h.app.tools.filter.log.text(), text("msg_invalid_dir"));
    assert_eq!(h.app.tools.filter.list_log.text(), created);
}

/// Hai tab dùng chung một cờ "đang chạy" (bản Python chạy tuần tự trong một tab): việc của tab này chạy thì nút của tab
/// kia bị bỏ qua, cả khi bấm thẳng vào hàm xử lý.
#[test]
fn a_running_job_of_one_file_tab_blocks_the_other_tab() {
    let mut h = logged_in("list_filter_lock", json!({"tools": 1}));
    let shoot = shoot();
    let dest = shoot.root.path().join("luu");
    h.app.tools.filter.list_dir = dir_text(&shoot.proj()); // chỉ có .ARW/.XMP, không có ảnh .JPG nào
    h.app.tools.filter.transfer.source = dir_text(&shoot.proj());

    // Lọc & Sao chép đang chạy (cờ bật ngay khi bấm): TẠO LIST bị bỏ qua, không trừ phí.
    h.picks.lock().unwrap().folders.push_back(Some(dest.clone()));
    h.app.click_transfer_start();
    assert!(h.app.tools.filter.busy);
    h.app.click_build_list();
    h.pump_until("lọc xong", |a| !a.tools.filter.busy);
    assert!(dest.join("IMG_0001.ARW").exists(), "việc lọc vẫn chạy xong");
    h.settle(100);
    assert!(h.app.tools.filter.list_log.is_empty());
    assert!(h.server.requests_to("/deduct_balance.php").is_empty());

    // TẠO LIST đang chạy: BẮT ĐẦU bị bỏ qua (không hỏi nơi lưu), log của tab Lọc file không đổi.
    h.app.tools.filter.log.clear();
    let asked = h.picks.lock().unwrap().folder_calls.len();
    h.app.click_build_list();
    assert!(h.app.tools.filter.busy);
    h.app.click_transfer_start();
    h.pump_until("Tạo list xong", |a| !a.tools.filter.busy);
    assert_eq!(h.app.tools.filter.list_log.text(), text("msg_list_empty"));
    h.settle(100);
    assert!(a_log_is_empty(&h));
    assert_eq!(h.picks.lock().unwrap().folder_calls.len(), asked, "BẮT ĐẦU bấm lúc đang chạy không được mở hộp chọn");
    assert_eq!(h.server.requests_to("/deduct_balance.php").len(), 1);
}

/// Giá `tools` chỉ gắn với TẠO LIST (nút duy nhất tính phí) nên chỉ tab Tạo list hiện giá; tab Lọc file luôn "MIỄN PHÍ".
#[test]
fn only_the_create_list_tab_shows_the_tools_price() {
    let mut h = logged_in("page_prices", json!({"tools": 3}));
    let price = {
        let costs = h.app.session.costs();
        assert!(costs.is_paid("tools"));
        format!("⚡ {}", cost_label(Lang::Vi, costs.cost("tools"), costs.mode("tools")))
    };

    h.app.page = Page::BuildList;
    let list = h.render(3);
    assert_has(&list, &price, "giá ở tab Tạo list");
    assert_lacks(&list, text("lbl_free"), "nhãn miễn phí ở tab Tạo list");

    h.app.page = Page::Filter;
    let filter = h.render(3);
    assert_has(&filter, text("lbl_free"), "nhãn miễn phí ở tab Lọc file");
    assert_lacks(&filter, &price, "giá ở tab Lọc file");
}

/// Mỗi trang hiện ô nhập của chính nó (thư mục dự án và đuôi nhập tay của Tạo list; thư mục nguồn và đuôi nhập tay của
/// Lọc file), không hiện của trang kia. Dùng `.CR3` và `.NEF` viết hoa để khác với chữ của các ô tick (viết thường).
#[test]
fn each_file_tab_shows_its_own_folder_and_extensions() {
    let mut h = logged_in("own_dir_own_exts", json!({}));
    h.app.tools.filter.list_dir = "D:/Khach/Dam_cuoi_Lan".into();
    h.app.tools.filter.transfer.source = "E:/Luu_tru/Chup_san_pham".into();
    h.app.tools.filter.list_exts.custom = ".CR3".into();
    h.app.tools.filter.transfer.exts.custom = ".NEF".into();
    let pages = [
        (Page::BuildList, "D:/Khach/Dam_cuoi_Lan", "E:/Luu_tru/Chup_san_pham", ".CR3", ".NEF"),
        (Page::Filter, "E:/Luu_tru/Chup_san_pham", "D:/Khach/Dam_cuoi_Lan", ".NEF", ".CR3"),
    ];
    for (page, dir, other_dir, own, other) in pages {
        h.app.page = page;
        let shown = h.render(3);
        assert_has(&shown, dir, &format!("thư mục của chính trang ({page:?})"));
        assert_lacks(&shown, other_dir, &format!("thư mục của trang kia ({page:?})"));
        assert_has(&shown, own, &format!("đuôi nhập tay của chính trang ({page:?})"));
        assert_lacks(&shown, other, &format!("đuôi nhập tay của trang kia ({page:?})"));
        // Cả hai trang hiện cùng bảy ô đuôi.
        for ext in QUICK_EXTS {
            assert_has(&shown, ext, &format!("ô đuôi file {ext} ({page:?})"));
        }
    }

    // Ô nhập tay để trống thì cả hai trang hiện cùng chữ gợi ý.
    h.app.tools.filter.list_exts.custom.clear();
    h.app.tools.filter.transfer.exts.custom.clear();
    for page in [Page::BuildList, Page::Filter] {
        h.app.page = page;
        assert_has(&h.render(3), text("ph_custom_exts"), &format!("gợi ý của ô nhập tay ({page:?})"));
    }
}

/// Tab Tạo list khởi đầu ở thư mục làm việc hiện tại (như `tools_dir_var` của bản Python); tab Lọc file không có thư mục
/// dự án: ô nguồn và ô danh sách để trống.
#[test]
fn the_create_list_tab_starts_in_the_working_folder_and_the_filter_tab_starts_empty() {
    let st = FilterState::new("D:/Bat_dau");
    assert_eq!(st.list_dir, "D:/Bat_dau");
    assert!(st.transfer.source.is_empty() && st.transfer.list.is_empty());
}

/// TẠO LIST chỉ đọc thư mục của chính tab Tạo list, bất kể thư mục nguồn của tab Lọc file là gì (kể cả một thư mục không
/// tồn tại), và không để dấu gì ở log của tab Lọc file.
#[test]
fn build_list_reads_only_its_own_folder_whatever_the_filter_tab_holds() {
    let mut h = logged_in("own_dirs", json!({"tools": 1}));
    let shoot = shoot();
    h.set_script(|s| s.deduct = ok_deduct(11, 3, 1, 0));
    let missing = dir_text(&shoot.root.path().join("khong_co"));
    let created = fill(text("msg_list_created"), &[("path", &shoot.client().join("client.txt").to_string_lossy())]);

    // Thư mục nguồn của tab Lọc file hỏng không làm hỏng Tạo list: nó liệt kê thư mục của chính nó (`client`).
    h.app.tools.filter.transfer.source = missing.clone();
    h.app.tools.filter.list_dir = dir_text(&shoot.client());
    h.app.click_build_list();
    wait_for_list_job(&mut h, 1);
    assert_eq!(default_list_names(&shoot.client().join("client.txt")), CLIENT_JPGS);
    assert_eq!(h.app.tools.filter.list_log.text(), created);
    assert!(a_log_is_empty(&h), "tab Lọc file không có dấu vết nào của việc Tạo list");

    // Ngược lại: thư mục của tab Tạo list hỏng thì chỉ tab Tạo list báo lỗi (trước khi trừ phí), dù tab Lọc file đang
    // trỏ vào một thư mục tốt.
    h.app.tools.filter.transfer.source = dir_text(&shoot.proj());
    h.app.tools.filter.list_dir = missing;
    h.app.click_build_list();
    assert_eq!(h.app.tools.filter.list_log.text(), text("msg_invalid_dir"));
    assert!(!h.app.tools.filter.busy && a_log_is_empty(&h));
    h.settle(100);
    assert_eq!(h.server.requests_to("/deduct_balance.php").len(), 1, "lần lỗi thư mục không bị trừ phí");
}

/// Nút 📁 của mỗi trang chỉ điền thư mục của chính trang đó (đã chuẩn hoá), hộp chọn mở sẵn ở thư mục đang có của trang
/// đó; huỷ hộp chọn thì giữ nguyên. Ở trang Lọc file, nút 📁 đầu tiên là của ô thư mục nguồn.
#[test]
fn each_browse_button_fills_only_its_own_tabs_folder() {
    let mut h = logged_in("own_dirs_browse", json!({}));
    let for_list = tempfile::tempdir().unwrap();
    let for_source = tempfile::tempdir().unwrap();
    h.app.tools.filter.list_dir = "D:/Khach/Tao_list".into();
    h.app.tools.filter.transfer.source = "E:/Khach/Loc_file".into();

    h.app.page = Page::BuildList;
    h.render(3);
    h.picks.lock().unwrap().folders.push_back(Some(for_list.path().to_path_buf()));
    h.click_label("📁");
    assert_eq!(h.app.tools.filter.list_dir, dir_text(for_list.path()));
    assert_eq!(
        h.app.tools.filter.transfer.source, "E:/Khach/Loc_file",
        "nút của tab Tạo list không đổi thư mục nguồn của tab Lọc file"
    );

    h.app.page = Page::Filter;
    h.render(3);
    h.picks.lock().unwrap().folders.push_back(Some(for_source.path().to_path_buf()));
    h.click_label("📁");
    assert_eq!(h.app.tools.filter.transfer.source, dir_text(for_source.path()));
    assert_eq!(
        h.app.tools.filter.list_dir,
        dir_text(for_list.path()),
        "nút của tab Lọc file không đổi thư mục tab Tạo list"
    );

    // Huỷ hộp chọn: giữ nguyên, ở cả hai tab.
    h.click_label("📁");
    assert_eq!(h.app.tools.filter.transfer.source, dir_text(for_source.path()));
    h.app.page = Page::BuildList;
    h.render(3);
    h.click_label("📁");
    assert_eq!(h.app.tools.filter.list_dir, dir_text(for_list.path()));

    let title = text("title_pick_dir").to_string();
    let calls = h.picks.lock().unwrap().folder_calls.clone();
    assert_eq!(
        calls,
        [
            (title.clone(), "D:/Khach/Tao_list".to_string()),
            (title.clone(), "E:/Khach/Loc_file".to_string()),
            (title.clone(), dir_text(for_source.path())),
            (title, dir_text(for_list.path())),
        ],
        "mỗi hộp chọn mở ở thư mục đang có của đúng tab bấm nút"
    );
}

/// Mỗi tab một bộ đuôi file riêng: TẠO LIST chỉ đọc bộ của tab Tạo list, bất kể bộ của tab Lọc file đang chọn gì, và
/// ghi đúng bộ đó vào log sử dụng.
#[test]
fn build_list_reads_only_the_create_list_tabs_extensions() {
    let mut h = logged_in("list_own_exts", json!({"tools": 1}));
    let shoot = shoot();
    h.set_script(|s| s.deduct = ok_deduct(11, 3, 1, 0));

    // Tab Lọc file đổi sang "Tất cả" và `.RAF` tay: TẠO LIST vẫn liệt kê `.JPG` của chính nó.
    h.app.tools.filter.list_dir = dir_text(&shoot.client());
    h.app.tools.filter.transfer.exts.all = true;
    h.app.tools.filter.transfer.exts.custom = "raf".into();
    h.app.click_build_list();
    h.pump_until_requests("log_usage", |r| r.iter().any(|x| x.path == "/log_usage.php"));
    h.pump_until("Tạo list xong", |a| !a.tools.filter.busy);
    assert_eq!(default_list_names(&shoot.client().join("client.txt")), CLIENT_JPGS);
    assert_eq!(field(&h.server.requests_to("/log_usage.php")[0], "details"), r#"{"extensions": [".JPG"]}"#);

    // Đổi bộ của chính tab Tạo list (`.ARW` + `.XMP` tay) thì danh sách đổi theo, còn bộ của tab Lọc file không bị đụng.
    let filter_before = h.app.tools.filter.transfer.clone();
    h.app.tools.filter.list_dir = dir_text(&shoot.proj());
    h.app.tools.filter.list_exts.ticks = [true, false, false, false, false, false, false]; // chỉ .arw
    h.app.tools.filter.list_exts.custom = "xmp".into();
    h.app.click_build_list();
    h.pump_until_requests("log_usage lần hai", |r| r.iter().filter(|x| x.path == "/log_usage.php").count() == 2);
    h.pump_until("Tạo list xong", |a| !a.tools.filter.busy);
    assert_eq!(
        default_list_names(&shoot.proj().join("proj.txt")),
        ["IMG_0001.ARW", "IMG_0001.XMP", "IMG_0002.ARW", "IMG_0003.ARW"]
    );
    assert_eq!(field(&h.server.requests_to("/log_usage.php")[1], "details"), r#"{"extensions": [".ARW", ".XMP"]}"#);
    assert_eq!(h.app.tools.filter.transfer, filter_before);
    assert!(a_log_is_empty(&h), "tab Lọc file không có dấu vết nào của việc Tạo list");
}

/// Hết đuôi file thì chỉ tab có bộ trống phàn nàn (log riêng của tab đó); tab kia vẫn chạy bình thường với bộ của nó.
#[test]
fn only_the_tab_with_an_empty_extension_set_complains() {
    let mut h = logged_in("own_exts_missing", json!({"tools": 1}));
    let shoot = shoot();

    // Tab Tạo list hết đuôi, tab Lọc file vẫn còn đuôi: TẠO LIST dừng trước khi trừ phí.
    h.app.tools.filter.list_exts = ExtPick::default();
    h.app.click_build_list();
    assert_eq!(h.app.tools.filter.list_log.text(), text("msg_no_ext"));
    assert!(!h.app.tools.filter.busy && a_log_is_empty(&h));
    h.settle(100);
    assert!(h.server.requests_to("/deduct_balance.php").is_empty());

    // Tab Lọc file hết đuôi (không tick ô nào, không nhập tay, không "Tất cả"), tab Tạo list đã có đuôi trở lại: chỉ
    // BẮT ĐẦU phàn nàn, và chưa hỏi nơi lưu.
    h.app.tools.filter.list_log.clear();
    h.app.tools.filter.list_exts = ExtPick::list_default();
    h.app.tools.filter.transfer.source = dir_text(&shoot.proj());
    h.app.tools.filter.transfer.exts = ExtPick::default();
    h.app.click_transfer_start();
    assert_eq!(h.app.tools.filter.log.text(), text("msg_no_ext"));
    assert!(h.app.tools.filter.list_log.is_empty());
    assert!(h.picks.lock().unwrap().folder_calls.is_empty(), "thiếu đuôi thì chưa hỏi nơi lưu");

    // Cùng lúc đó TẠO LIST (bộ đuôi của nó vẫn đủ) chạy được, không bị ảnh hưởng bởi bộ trống của tab Lọc file.
    h.set_script(|s| s.deduct = ok_deduct(11, 3, 1, 0));
    h.app.tools.filter.list_dir = dir_text(&shoot.client());
    h.app.click_build_list();
    h.pump_until("Tạo list xong", |a| !a.tools.filter.busy);
    assert_eq!(
        h.app.tools.filter.list_log.text(),
        fill(text("msg_list_created"), &[("path", &shoot.client().join("client.txt").to_string_lossy())])
    );
}

// ----- Tạo list: dấu phân cách, cây thư mục, XUẤT .TXT và SAO CHÉP ---------------------------------------------------

/// Ba ảnh khách trong thư mục `client` của `shoot`, theo thứ tự chữ cái.
const CLIENT_JPGS: [&str; 3] = ["IMG_0001.JPG", "IMG_0003.JPG", "IMG_0009.JPG"];

/// Tên file trong nội dung một danh sách: tách theo đúng dấu phân cách của `format` rồi sắp xếp (thứ tự của `read_dir`
/// tuỳ hệ điều hành). Dấu phân cách thừa ở đầu hay cuối cho ra phần tử rỗng nên test bắt được.
fn list_entries(content: &str, format: &ListFormat) -> Vec<String> {
    let mut names: Vec<String> = content.split(format.separator()).map(str::to_string).collect();
    names.sort();
    names
}

/// Tên file trong file `.txt` mà XUẤT .TXT đã ghi khi chưa ai đổi cách xuất: các tên cách nhau bởi dấu phẩy.
fn default_list_names(path: &Path) -> Vec<String> {
    list_entries(&fs::read_to_string(path).unwrap(), &ListFormat::default())
}

/// Các cách nối tên file để vòng lặp thử: mặc định (dấu phẩy), dấu phân cách tự điền (có khoảng trắng, nhiều ký tự, không
/// phải ASCII) và xuống dòng.
fn list_formats() -> [ListFormat; 6] {
    [
        ListFormat::default(),
        ListFormat::Separator("; ".into()),
        ListFormat::Separator(" ".into()),
        ListFormat::Separator(" | ".into()),
        ListFormat::Separator("、".into()),
        ListFormat::Newline,
    ]
}

/// Chọn `format` ở tab Tạo list như người dùng chọn: chế độ danh sách file, kiểu nối và chữ trong ô dấu phân cách.
fn choose_format(h: &mut Harness, format: &ListFormat) {
    let st = &mut h.app.tools.filter;
    st.list_mode = ListMode::Files;
    match format {
        ListFormat::Separator(text) => {
            st.list_join = ListJoin::Separator;
            st.list_separator = text.clone();
        }
        ListFormat::Newline => st.list_join = ListJoin::Newline,
    }
}

/// Thư mục `Album` nhiều tầng cho test cây thư mục: `c.JPG` ở gốc; `2024` có `b.JPG`, `notes.txt` và thư mục con `Day_1`
/// (một `a.JPG`); `Raw` chỉ có `.ARW`; `Empty` rỗng.
fn album(shoot: &Shoot) -> PathBuf {
    let album = shoot.root.path().join("Album");
    for name in ["c.JPG", "2024/b.JPG", "2024/notes.txt", "2024/Day_1/a.JPG", "Raw/x.ARW"] {
        let path = album.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        write(&path, name);
    }
    fs::create_dir_all(album.join("Empty")).unwrap();
    album
}

/// Cây của `album` với đuôi `.JPG`: thư mục đứng trước file, `Raw` và `Empty` (không có `.JPG` nào bên trong) không có mặt.
fn album_tree() -> String {
    ["Album", "├── 2024", "│   ├── Day_1", "│   │   └── a.JPG", "│   └── b.JPG", "└── c.JPG"].join(newline())
}

/// Chờ việc nền của Tạo list xong hẳn: server đã nhận đủ `usages` log sử dụng (tính từ đầu test) và các nút đã mở lại.
fn wait_for_list_job(h: &mut Harness, usages: usize) {
    h.pump_until_requests("log_usage", |r| r.iter().filter(|x| x.path == "/log_usage.php").count() == usages);
    h.pump_until("Tạo list xong", |a| !a.tools.filter.busy);
}

/// Bấm XUẤT .TXT rồi chờ xong.
fn export_list_and_wait(h: &mut Harness, usages: usize) {
    h.app.click_build_list();
    wait_for_list_job(h, usages);
}

/// Bấm SAO CHÉP rồi chờ xong.
fn copy_list_and_wait(h: &mut Harness, usages: usize) {
    h.app.click_copy_list();
    wait_for_list_job(h, usages);
}

/// Gõ `typed` vào ô đang giữ bàn phím: một khung hình có sự kiện chữ, như người dùng gõ thật.
fn type_text(h: &mut Harness, typed: &str) {
    let mut input = raw();
    input.events = vec![egui::Event::Text(typed.to_string())];
    h.frame_with(input).drop_without_applying_deltas();
    h.render(1);
}

/// Mỗi lần xuất (XUẤT .TXT hay SAO CHÉP, danh sách file hay cây thư mục) đi cùng một vòng với server: trừ phí `tools` rồi
/// ghi log sử dụng "Build List" kèm bộ đuôi file; `jobs` lần liên tiếp.
fn assert_list_billing(h: &Harness, jobs: usize) {
    let billing: Vec<String> = paths(&h.server.requests())
        .into_iter()
        .filter(|p| p.ends_with("/deduct_balance.php") || p.ends_with("/log_usage.php"))
        .collect();
    let expected: Vec<&str> = (0..jobs).flat_map(|_| ["POST /deduct_balance.php", "POST /log_usage.php"]).collect();
    assert_eq!(billing, expected);
    for deduct in h.server.requests_to("/deduct_balance.php") {
        assert_eq!(field(&deduct, "tool_key"), "tools");
    }
    for usage in h.server.requests_to("/log_usage.php") {
        assert_eq!(field(&usage, "tool_name"), "Build List");
        assert_eq!(field(&usage, "details"), r#"{"extensions": [".JPG"]}"#);
        assert_eq!(field(&usage, "gold_deducted"), "1");
        assert_eq!(field(&usage, "coin_deducted"), "0");
    }
}

/// Tab Tạo list mở ra ở chế độ danh sách file, các tên cách nhau bởi dấu phẩy (ô dấu phân cách ghi sẵn ","). `list_output`
/// đưa đúng cách xuất đang chọn cho XUẤT .TXT và SAO CHÉP: dấu phân cách dùng đúng như gõ, "Xuống dòng" bỏ qua ô nhập,
/// cây thư mục không dùng dấu phân cách; ô trống chỉ không hợp lệ khi thật sự dùng tới.
#[test]
fn the_create_list_tab_starts_as_a_comma_separated_file_list() {
    let mut st = FilterState::new("");
    assert_eq!((st.list_mode, st.list_join, st.list_separator.as_str()), (ListMode::Files, ListJoin::Separator, ","));
    assert_eq!(st.list_output(), ListOutput::Names(ListFormat::Separator(",".into())));
    assert_eq!(ListFormat::default(), ListFormat::Separator(",".into()), "dấu phẩy, không kèm khoảng trắng");

    st.list_separator = " | ".into();
    assert_eq!(st.list_output(), ListOutput::Names(ListFormat::Separator(" | ".into())), "dùng đúng như gõ");
    st.list_join = ListJoin::Newline;
    assert_eq!(st.list_output(), ListOutput::Names(ListFormat::Newline));
    assert_eq!(st.list_separator, " | ", "chữ trong ô được giữ để quay lại");

    st.list_mode = ListMode::Tree;
    assert_eq!(st.list_output(), ListOutput::Tree);
    st.list_join = ListJoin::Separator;
    assert_eq!(st.list_output(), ListOutput::Tree, "cây thư mục không dùng dấu phân cách");

    st.list_mode = ListMode::Files;
    st.list_separator.clear();
    assert!(!st.list_output().is_valid(), "dấu phân cách trống không dùng được");
    st.list_separator = " ".into();
    assert!(st.list_output().is_valid(), "một dấu cách là dấu phân cách hợp lệ");
}

/// Mặc định các tên cách nhau bởi dấu phẩy; XUẤT .TXT ghi `<tên thư mục>.txt` đúng dấu phân cách đang chọn (kể cả dấu tự
/// điền nhiều ký tự, có khoảng trắng hay không phải ASCII) và không để dấu phân cách thừa ở cuối.
#[test]
fn export_txt_writes_the_list_with_the_chosen_separator() {
    let mut h = logged_in("list_format_export", json!({"tools": 1}));
    let shoot = shoot();
    h.set_script(|s| s.deduct = ok_deduct(11, 3, 1, 0));
    h.app.tools.filter.list_dir = dir_text(&shoot.client());
    assert_eq!(h.app.tools.filter.list_output(), ListOutput::default(), "mặc định: dấu phẩy");

    let out = shoot.client().join("client.txt");
    for (i, format) in list_formats().iter().enumerate() {
        choose_format(&mut h, format);
        export_list_and_wait(&mut h, i + 1);

        let content = fs::read_to_string(&out).unwrap();
        assert_eq!(list_entries(&content, format), CLIENT_JPGS, "{format:?}: {content:?}");
        assert_eq!(content.matches(format.separator()).count(), 2, "{format:?}: dấu phân cách thừa trong {content:?}");
        let created = fill(text("msg_list_created"), &[("path", &out.to_string_lossy())]);
        assert_eq!(h.app.tools.filter.list_log.text(), created, "{format:?}");
    }
    assert!(h.copied.is_empty(), "XUẤT .TXT không đụng tới clipboard");
}

/// SAO CHÉP chép vào clipboard đúng nội dung mà XUẤT .TXT sẽ ghi ở cùng cách nối, và không ghi file `.txt`.
#[test]
fn copy_puts_the_list_on_the_clipboard_in_the_chosen_format_without_writing_a_file() {
    let mut h = logged_in("list_format_copy", json!({"tools": 1}));
    let shoot = shoot();
    h.set_script(|s| s.deduct = ok_deduct(11, 3, 1, 0));
    h.app.tools.filter.list_dir = dir_text(&shoot.client());

    for (i, format) in list_formats().iter().enumerate() {
        choose_format(&mut h, format);
        copy_list_and_wait(&mut h, i + 1);

        assert_eq!(h.copied.len(), i + 1, "mỗi lần bấm SAO CHÉP chép đúng một lần ({format:?})");
        let pasted = h.copied.last().unwrap();
        assert_eq!(list_entries(pasted, format), CLIENT_JPGS, "{format:?}: {pasted:?}");
        assert_eq!(pasted.matches(format.separator()).count(), 2, "{format:?}: dấu phân cách thừa trong {pasted:?}");
        assert_eq!(h.app.tools.filter.list_log.text(), fill(text("msg_list_copied"), &[("n", "3")]), "{format:?}");
        assert_eq!(h.app.tools.filter.list_log.lines()[0].kind, LogKind::Success);
    }
    assert!(!shoot.client().join("client.txt").exists(), "SAO CHÉP không xuất file .txt");
    assert!(a_log_is_empty(&h), "kết quả của Tạo list không được ghi vào log của tab Lọc file");
}

/// Dấu phân cách trống ghép các tên vào nhau nên cả hai nút báo lỗi ở log của tab Tạo list và dừng trước khi trừ phí (không
/// ghi file, không chép). Chỉ khi thật sự dùng tới: "Xuống dòng" và cây thư mục không cần dấu phân cách nên chạy bình thường.
#[test]
fn an_empty_separator_is_rejected_before_charging_but_only_where_it_is_used() {
    let mut h = logged_in("list_empty_separator", json!({"tools": 1}));
    let shoot = shoot();
    h.set_script(|s| s.deduct = ok_deduct(11, 3, 1, 0));
    h.app.tools.filter.list_dir = dir_text(&shoot.client());
    h.app.tools.filter.list_separator.clear();

    for click in [PeaMarkApp::click_build_list, PeaMarkApp::click_copy_list] {
        h.app.tools.filter.list_log.clear();
        click(&mut h.app);
        assert_eq!(h.app.tools.filter.list_log.text(), text("msg_list_sep_empty"));
        assert_eq!(h.app.tools.filter.list_log.lines()[0].kind, LogKind::Error);
        assert!(!h.app.tools.filter.busy);
    }
    h.settle(100);
    assert!(h.server.requests_to("/deduct_balance.php").is_empty(), "lỗi đầu vào: chưa trừ phí");
    assert!(h.copied.is_empty());
    assert!(!shoot.client().join("client.txt").exists());
    assert!(a_log_is_empty(&h), "lỗi của Tạo list chỉ hiện ở tab Tạo list");

    // Ô vẫn trống nhưng chọn "Xuống dòng": không dùng tới dấu phân cách nên chạy được.
    h.app.tools.filter.list_join = ListJoin::Newline;
    export_list_and_wait(&mut h, 1);
    let content = fs::read_to_string(shoot.client().join("client.txt")).unwrap();
    assert_eq!(list_entries(&content, &ListFormat::Newline), CLIENT_JPGS);

    // Cây thư mục cũng vậy, kể cả khi đang chọn kiểu "Dấu phân cách".
    h.app.tools.filter.list_join = ListJoin::Separator;
    h.app.tools.filter.list_mode = ListMode::Tree;
    copy_list_and_wait(&mut h, 2);
    let tree = ["client", "├── IMG_0001.JPG", "├── IMG_0003.JPG", "└── IMG_0009.JPG"].join(newline());
    assert_eq!(h.copied, [tree]);
}

/// Chế độ cây thư mục: XUẤT .TXT ghi `<tên thư mục>_tree.txt` (không đụng tới `<tên thư mục>.txt` của danh sách file) với đúng
/// cây của các file khớp đuôi, cả ở thư mục con, thư mục đứng trước file; thư mục không có file khớp không có mặt.
#[test]
fn export_txt_writes_the_folder_tree_to_its_own_file() {
    let mut h = logged_in("list_tree_export", json!({"tools": 1}));
    let shoot = shoot();
    let album = album(&shoot);
    h.set_script(|s| s.deduct = ok_deduct(11, 3, 1, 0));
    h.app.tools.filter.list_dir = dir_text(&album);
    h.app.tools.filter.list_mode = ListMode::Tree;

    export_list_and_wait(&mut h, 1);
    let tree_file = album.join("Album_tree.txt");
    assert_eq!(fs::read_to_string(&tree_file).unwrap(), album_tree());
    assert!(!album.join("Album.txt").exists(), "cây thư mục không ghi vào file danh sách");
    let created = fill(text("msg_list_created"), &[("path", &tree_file.to_string_lossy())]);
    assert_eq!(h.app.tools.filter.list_log.text(), created);
    assert!(h.copied.is_empty(), "XUẤT .TXT không đụng tới clipboard");

    // Danh sách file của cùng thư mục vẫn ghi vào file riêng của nó, chỉ lấy file nằm thẳng trong thư mục; hai file không
    // ghi đè lên nhau.
    h.app.tools.filter.list_mode = ListMode::Files;
    export_list_and_wait(&mut h, 2);
    assert_eq!(default_list_names(&album.join("Album.txt")), ["c.JPG"]);
    assert_eq!(fs::read_to_string(&tree_file).unwrap(), album_tree(), "file cây không đổi");
}

/// SAO CHÉP ở chế độ cây thư mục: chép đúng cây mà XUẤT .TXT sẽ ghi, không ghi file nào, báo số file của cây (cả file ở thư
/// mục con); kiểu nối và dấu phân cách không ảnh hưởng tới cây.
#[test]
fn copy_puts_the_folder_tree_on_the_clipboard_without_writing_a_file() {
    let mut h = logged_in("list_tree_copy", json!({"tools": 1}));
    let shoot = shoot();
    let album = album(&shoot);
    h.set_script(|s| s.deduct = ok_deduct(11, 3, 1, 0));
    h.app.tools.filter.list_dir = dir_text(&album);
    h.app.tools.filter.list_mode = ListMode::Tree;
    h.app.tools.filter.list_join = ListJoin::Newline;
    h.app.tools.filter.list_separator = "#".into();

    copy_list_and_wait(&mut h, 1);
    assert_eq!(h.copied, [album_tree()]);
    assert_eq!(h.app.tools.filter.list_log.text(), fill(text("msg_tree_copied"), &[("n", "3")]));
    assert_eq!(h.app.tools.filter.list_log.lines()[0].kind, LogKind::Success);
    assert!(!album.join("Album_tree.txt").exists() && !album.join("Album.txt").exists(), "SAO CHÉP không ghi file");
    assert!(a_log_is_empty(&h), "kết quả của Tạo list không được ghi vào log của tab Lọc file");
}

/// Cây thư mục tính phí và ghi log sử dụng giống hệt danh sách file, ở cả hai nút: trừ phí `tools` trước, log "Build List"
/// kèm bộ đuôi file sau.
#[test]
fn the_folder_tree_is_charged_and_logged_exactly_like_the_list() {
    let mut h = logged_in("list_tree_billing", json!({"tools": 1}));
    let shoot = shoot();
    let album = album(&shoot);
    h.app.tools.filter.list_dir = dir_text(&album);
    h.app.tools.filter.list_mode = ListMode::Tree;

    h.set_script(|s| s.deduct = ok_deduct(11, 3, 1, 0));
    export_list_and_wait(&mut h, 1);
    h.set_script(|s| s.deduct = ok_deduct(10, 3, 1, 0));
    copy_list_and_wait(&mut h, 2);

    assert_list_billing(&h, 2);
    let account = h.app.session.account();
    assert_eq!((account.gold, account.coin), (10, 3), "số dư theo phản hồi của lần trừ phí thứ hai");
}

/// Cây không có file nào khớp: vẫn bị tính phí (như danh sách file và TẠO LIST của bản Python) nhưng không ghi file, không
/// chép clipboard và không ghi log sử dụng; log báo không có file khớp.
#[test]
fn a_folder_tree_without_matches_still_charges_but_writes_and_copies_nothing() {
    let mut h = logged_in("list_tree_empty", json!({"tools": 1}));
    let shoot = shoot();
    let album = album(&shoot);
    h.app.tools.filter.list_dir = dir_text(&album);
    h.app.tools.filter.list_mode = ListMode::Tree;
    h.app.tools.filter.list_exts.ticks = [false; QUICK_EXTS.len()];
    h.app.tools.filter.list_exts.custom = "mp4".into(); // `Album` chỉ có .JPG, .TXT và .ARW

    for click in [PeaMarkApp::click_build_list, PeaMarkApp::click_copy_list] {
        h.app.tools.filter.list_log.clear();
        click(&mut h.app);
        h.pump_until("Tạo list xong", |a| !a.tools.filter.busy);
        assert_eq!(h.app.tools.filter.list_log.text(), text("msg_list_empty"));
        assert_eq!(h.app.tools.filter.list_log.lines()[0].kind, LogKind::Hint);
    }
    h.settle(150);
    assert_eq!(h.server.requests_to("/deduct_balance.php").len(), 2, "trừ phí trước khi biết có file hay không");
    assert!(h.server.requests_to("/log_usage.php").is_empty());
    assert!(h.copied.is_empty());
    assert!(!album.join("Album_tree.txt").exists());
}

/// SAO CHÉP đi cùng quy trình với XUẤT .TXT: trừ phí `tools` trước, ghi log sau, và dòng log sử dụng "Build List" (kèm bộ
/// đuôi file) giống hệt nhau.
#[test]
fn copy_is_charged_and_logged_exactly_like_export_txt() {
    let mut h = logged_in("list_copy_billing", json!({"tools": 1}));
    let shoot = shoot();
    h.app.tools.filter.list_dir = dir_text(&shoot.client());

    h.set_script(|s| s.deduct = ok_deduct(11, 3, 1, 0));
    export_list_and_wait(&mut h, 1);
    h.set_script(|s| s.deduct = ok_deduct(10, 3, 1, 0));
    copy_list_and_wait(&mut h, 2);

    assert_list_billing(&h, 2);
    let account = h.app.session.account();
    assert_eq!((account.gold, account.coin), (10, 3), "số dư theo phản hồi của lần trừ phí thứ hai");
}

/// Không có file nào khớp: SAO CHÉP vẫn bị tính phí (như TẠO LIST của bản Python) nhưng không chép gì và không ghi log
/// sử dụng.
#[test]
fn copy_without_matches_still_charges_but_leaves_the_clipboard_alone() {
    let mut h = logged_in("list_copy_empty", json!({"tools": 1}));
    let shoot = shoot();
    h.app.tools.filter.list_dir = dir_text(&shoot.proj()); // chỉ có .ARW/.XMP, không có .JPG

    h.app.click_copy_list();
    h.pump_until("Tạo list xong", |a| !a.tools.filter.busy);
    assert_eq!(h.app.tools.filter.list_log.text(), text("msg_list_empty"));
    assert_eq!(h.app.tools.filter.list_log.lines()[0].kind, LogKind::Hint);
    h.settle(150);
    assert_eq!(h.server.requests_to("/deduct_balance.php").len(), 1, "trừ phí trước khi biết có file hay không");
    assert!(h.server.requests_to("/log_usage.php").is_empty());
    assert!(h.copied.is_empty(), "không có danh sách thì không chép gì");
    assert!(!shoot.proj().join("proj.txt").exists());
}

/// Thiếu đuôi file hoặc thư mục không có thật: báo lỗi ở log của tab Tạo list và dừng trước khi trừ phí, không chép gì.
#[test]
fn copy_needs_an_extension_and_a_real_folder_before_charging() {
    let mut h = logged_in("list_copy_checks", json!({"tools": 1}));
    let shoot = shoot();

    h.app.tools.filter.list_exts = ExtPick::default();
    h.app.click_copy_list();
    assert_eq!(h.app.tools.filter.list_log.text(), text("msg_no_ext"));
    assert!(!h.app.tools.filter.busy);

    h.app.tools.filter.list_dir = dir_text(&shoot.root.path().join("khong_co"));
    h.app.click_copy_list();
    assert_eq!(h.app.tools.filter.list_log.text(), text("msg_invalid_dir"));
    h.settle(100);
    assert!(h.server.requests_to("/deduct_balance.php").is_empty());
    assert!(h.copied.is_empty());
    assert!(a_log_is_empty(&h), "lỗi đầu vào của Tạo list chỉ hiện ở tab Tạo list");
}

/// Khách chưa đăng nhập không dùng được cả hai nút: SAO CHÉP không phải đường vòng để lấy danh sách mà khỏi qua kiểm tra
/// đăng nhập và trừ phí.
#[test]
fn guests_can_neither_export_nor_copy_the_list() {
    let mut h = Harness::new("list_guest", Setup::default(), Script::default());
    h.pump_sync_done();
    let shoot = shoot();
    h.app.tools.filter.list_dir = dir_text(&shoot.client());

    h.app.click_copy_list();
    h.app.click_build_list();
    assert!(!h.app.tools.filter.busy);
    h.settle(100);
    assert!(h.copied.is_empty());
    assert!(!shoot.client().join("client.txt").exists());
    assert!(h.app.tools.filter.list_log.is_empty());
    assert!(h.server.requests_to("/deduct_balance.php").is_empty());
}

/// Server từ chối trừ phí thì không có danh sách nào ra khỏi app: không ghi file, không chép clipboard, không log sử dụng.
#[test]
fn rejected_payment_exports_and_copies_nothing() {
    let mut h = logged_in("list_rejected", json!({"tools": 1}));
    let shoot = shoot();
    h.set_script(|s| s.deduct = json!({"status": "error", "message": "Không đủ số dư"}).to_string());
    h.app.tools.filter.list_dir = dir_text(&shoot.client());

    for click in [PeaMarkApp::click_copy_list, PeaMarkApp::click_build_list] {
        h.app.dialog = None;
        click(&mut h.app);
        h.pump_until("hộp thoại lỗi", |a| a.dialog.is_some());
        h.pump_until("Tạo list xong", |a| !a.tools.filter.busy);
        assert_eq!(info_dialog(&h), ("title_payment_failed", "Không đủ số dư".to_string()));
    }
    h.settle(100);
    assert!(h.copied.is_empty(), "chưa trả phí thì không chép gì");
    assert!(!shoot.client().join("client.txt").exists(), "chưa trả phí thì không ghi file");
    assert!(h.server.requests_to("/log_usage.php").is_empty());
    assert_eq!(h.server.requests_to("/deduct_balance.php").len(), 2);
    assert_eq!(h.app.session.account().gold, 12, "số dư giữ nguyên");
}

/// Hai nút xuất danh sách dùng chung cờ "đang chạy" với nút BẮT ĐẦU của tab Lọc file: lúc có việc đang chạy thì bấm nút
/// khác bị bỏ qua (không trừ phí, không chép, không ghi file, không hỏi nơi lưu).
#[test]
fn copy_and_export_cannot_start_while_another_job_runs() {
    let mut h = logged_in("list_copy_busy", json!({"tools": 1}));
    let shoot = shoot();
    h.set_script(|s| s.deduct = ok_deduct(11, 3, 1, 0));
    h.app.tools.filter.list_dir = dir_text(&shoot.client());
    h.app.tools.filter.transfer.source = dir_text(&shoot.proj());

    // SAO CHÉP đang chạy (cờ bật ngay khi bấm): XUẤT .TXT và BẮT ĐẦU bị bỏ qua.
    h.app.click_copy_list();
    assert!(h.app.tools.filter.busy);
    h.app.click_build_list();
    h.app.click_transfer_start();
    wait_for_list_job(&mut h, 1);
    h.settle(100);
    assert_eq!(h.copied.len(), 1);
    assert!(!shoot.client().join("client.txt").exists(), "XUẤT .TXT bấm lúc đang chạy phải bị bỏ qua");
    assert_eq!(h.server.requests_to("/deduct_balance.php").len(), 1);
    assert!(a_log_is_empty(&h), "BẮT ĐẦU bấm lúc đang chạy phải bị bỏ qua");
    assert!(h.picks.lock().unwrap().folder_calls.is_empty(), "BẮT ĐẦU bị bỏ qua thì không mở hộp chọn nơi lưu");

    // Lọc & Sao chép đang chạy: SAO CHÉP bị bỏ qua, không trừ phí, không chép.
    h.picks.lock().unwrap().folders.push_back(Some(shoot.root.path().join("luu")));
    h.app.click_transfer_start();
    assert!(h.app.tools.filter.busy);
    h.app.click_copy_list();
    h.pump_until("lọc xong", |a| !a.tools.filter.busy);
    h.settle(100);
    assert_eq!(h.copied.len(), 1, "SAO CHÉP bấm lúc Lọc & Sao chép đang chạy phải bị bỏ qua");
    assert_eq!(h.server.requests_to("/deduct_balance.php").len(), 1);
}

/// SAO CHÉP đọc bộ đuôi file của tab Tạo list (không phải của tab Lọc file), như XUẤT .TXT, và ghi đúng bộ đó vào log
/// sử dụng.
#[test]
fn copy_reads_only_the_create_list_tabs_extensions() {
    let mut h = logged_in("list_copy_own_exts", json!({"tools": 1}));
    let shoot = shoot();
    h.set_script(|s| s.deduct = ok_deduct(11, 3, 1, 0));
    h.app.tools.filter.list_dir = dir_text(&shoot.proj());

    // Tab Lọc file chọn "Tất cả" thì SAO CHÉP vẫn chỉ lấy `.ARW` + `.XMP` của chính tab Tạo list.
    h.app.tools.filter.transfer.exts.all = true;
    h.app.tools.filter.list_exts.ticks = [true, false, false, false, false, false, false]; // chỉ .arw
    h.app.tools.filter.list_exts.custom = "xmp".into();
    h.app.tools.filter.list_separator = "|".into();
    copy_list_and_wait(&mut h, 1);

    let pasted = h.copied.last().unwrap();
    assert_eq!(
        list_entries(pasted, &ListFormat::Separator("|".into())),
        ["IMG_0001.ARW", "IMG_0001.XMP", "IMG_0002.ARW", "IMG_0003.ARW"]
    );
    assert_eq!(field(&h.server.requests_to("/log_usage.php")[0], "details"), r#"{"extensions": [".ARW", ".XMP"]}"#);
}

/// Danh sách ở mọi cách nối mà bộ đọc tách được (dấu phẩy mặc định, dấu phẩy kèm khoảng trắng, chấm phẩy, khoảng trắng,
/// xuống dòng), xuất bằng XUẤT .TXT hoặc chép bằng SAO CHÉP rồi dán vào một file .txt, đều nạp lại được làm danh sách lọc của
/// tab Lọc file và ra cùng một kết quả (chỉ trùng tên): ba ảnh khách -> hai RAW khớp (IMG_0001, IMG_0003), còn IMG_0009.JPG
/// không có RAW nên vào danh sách không tìm thấy.
#[test]
fn every_readable_list_format_loads_back_as_the_filter_list() {
    let mut h = logged_in("list_as_filter_list", json!({"tools": 1}));
    let shoot = shoot();
    h.set_script(|s| s.deduct = ok_deduct(11, 3, 1, 0));
    let exported = shoot.client().join("client.txt");
    let pasted = shoot.root.path().join("da_dan.txt");
    let formats = [
        ListFormat::default(),
        ListFormat::Separator(", ".into()),
        ListFormat::Separator(";".into()),
        ListFormat::Separator(" ".into()),
        ListFormat::Newline,
    ];

    let mut usages = 0;
    let mut runs = 0;
    for format in &formats {
        choose_format(&mut h, format);
        h.app.tools.filter.list_dir = dir_text(&shoot.client());
        usages += 1;
        export_list_and_wait(&mut h, usages);
        usages += 1;
        copy_list_and_wait(&mut h, usages);
        write(&pasted, h.copied.last().unwrap());

        for (how, list) in [("XUẤT .TXT", &exported), ("SAO CHÉP rồi dán", &pasted)] {
            runs += 1;
            let dest = shoot.root.path().join(format!("luu_{runs}"));
            let st = &mut h.app.tools.filter.transfer;
            st.source = dir_text(&shoot.proj());
            st.list = dir_text(list);
            st.match_mode = MatchMode::NameOnly;
            h.app.tools.filter.log.clear();
            h.picks.lock().unwrap().folders.push_back(Some(dest.clone()));
            h.app.click_transfer_start();
            h.pump_until("lọc xong", |a| !a.tools.filter.busy);

            let mut got: Vec<String> = fs::read_dir(&dest)
                .unwrap()
                .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            got.sort();
            assert_eq!(got, ["IMG_0001.ARW", "IMG_0003.ARW"], "{format:?} / {how}");
            let log = h.app.tools.filter.log.text();
            assert!(log.contains("IMG_0009.JPG"), "{format:?} / {how}: phải nêu IMG_0009.JPG, thấy {log:?}");
            assert!(!log.contains("IMG_0001.JPG") && !log.contains("IMG_0003.JPG"), "{format:?} / {how}: {log:?}");
        }
    }
    assert!(shoot.proj().join("IMG_0001.ARW").exists() && shoot.proj().join("IMG_0003.ARW").exists());
}

/// Giao diện nối đúng vào hành động: bấm từng lựa chọn đổi đúng trạng thái; ô dấu phân cách nhận chữ gõ vào; SAO CHÉP chép vào
/// clipboard còn XUẤT .TXT ghi file, cả hai theo cách xuất đang chọn (dấu phân cách, xuống dòng, cây thư mục); chế độ cây
/// thư mục làm mờ hàng định dạng danh sách nên bấm vào đó không đổi gì và chữ đã gõ vẫn còn khi quay lại.
#[test]
fn the_create_list_page_wires_radios_separator_box_and_buttons_to_their_actions() {
    let mut h = logged_in("list_page_wiring", json!({"tools": 1}));
    let shoot = shoot();
    let album = album(&shoot);
    h.set_script(|s| s.deduct = ok_deduct(11, 3, 1, 0));
    h.app.tools.filter.list_dir = dir_text(&shoot.client());
    h.app.page = Page::BuildList;
    h.render(3);
    let choice = |h: &Harness| (h.app.tools.filter.list_mode, h.app.tools.filter.list_join);
    assert_eq!(choice(&h), (ListMode::Files, ListJoin::Separator), "mặc định");

    // Bấm "Xuống dòng" rồi "Dấu phân cách": kiểu nối đổi theo từng cú bấm.
    h.click_label(text("opt_list_newline"));
    assert_eq!(choice(&h), (ListMode::Files, ListJoin::Newline));
    h.click_label(text("opt_list_separator"));
    assert_eq!(choice(&h), (ListMode::Files, ListJoin::Separator));

    // Ô dấu phân cách nhận chữ gõ vào: xoá ô cho gợi ý hiện ra, bấm vào gợi ý rồi gõ ";".
    h.app.tools.filter.list_separator.clear();
    h.render(2);
    h.click_label(text("ph_list_separator"));
    type_text(&mut h, ";");
    assert_eq!(h.app.tools.filter.list_separator, ";");

    // Mỗi nút dùng đúng cách xuất đang chọn: SAO CHÉP -> clipboard, XUẤT .TXT -> file.
    let semicolon = ListFormat::Separator(";".into());
    h.click_label(text("btn_copy_list"));
    wait_for_list_job(&mut h, 1);
    assert_eq!(list_entries(h.copied.last().unwrap(), &semicolon), CLIENT_JPGS);
    assert!(!shoot.client().join("client.txt").exists(), "SAO CHÉP không ghi file");

    h.click_label(text("btn_list"));
    wait_for_list_job(&mut h, 2);
    let content = fs::read_to_string(shoot.client().join("client.txt")).unwrap();
    assert_eq!(list_entries(&content, &semicolon), CLIENT_JPGS);
    assert_eq!(h.copied.len(), 1, "XUẤT .TXT không chép vào clipboard");

    // "Xuống dòng": cùng nút, mỗi tên một hàng.
    h.click_label(text("opt_list_newline"));
    h.click_label(text("btn_copy_list"));
    wait_for_list_job(&mut h, 3);
    assert_eq!(list_entries(h.copied.last().unwrap(), &ListFormat::Newline), CLIENT_JPGS);

    // "Cây thư mục": cùng hai nút, nội dung là cây; XUẤT .TXT ghi file `_tree.txt`.
    h.app.tools.filter.list_dir = dir_text(&album);
    h.click_label(text("opt_list_mode_tree"));
    assert_eq!(choice(&h), (ListMode::Tree, ListJoin::Newline));
    h.click_label(text("btn_copy_list"));
    wait_for_list_job(&mut h, 4);
    assert_eq!(h.copied.last().unwrap(), &album_tree());
    h.click_label(text("btn_list"));
    wait_for_list_job(&mut h, 5);
    assert_eq!(fs::read_to_string(album.join("Album_tree.txt")).unwrap(), album_tree());

    // Ở chế độ cây thư mục, hàng định dạng bị khoá: bấm vào đó không đổi gì. Quay lại "Danh sách file" thì chọn lại được và
    // chữ đã gõ trong ô vẫn còn.
    h.click_label(text("opt_list_separator"));
    assert_eq!(choice(&h), (ListMode::Tree, ListJoin::Newline), "hàng bị làm mờ không nhận bấm");
    h.click_label(text("opt_list_mode_files"));
    h.click_label(text("opt_list_separator"));
    assert_eq!(choice(&h), (ListMode::Files, ListJoin::Separator));
    assert_eq!(h.app.tools.filter.list_separator, ";", "chữ trong ô được giữ lại");
}

/// Cửa sổ nhỏ nhất (900×620): trang Tạo list có hai hàng chọn cách xuất và hai nút, nhưng dòng đầu của ô log (nơi hai nút
/// báo kết quả) và dòng "Đang xử lý..." vẫn phải nằm trong tầm nhìn, không bắt người dùng cuộn trang mới thấy, ở cả chế độ danh
/// sách file lẫn cây thư mục. Chữ nằm ngoài vùng nhìn thấy không được vẽ nên không có trong khung hình.
#[test]
fn the_create_list_result_and_busy_lines_stay_in_view_in_the_smallest_window() {
    let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 620.0));
    for lang in Lang::ALL {
        let name = format!("list_small_{}", lang.code());
        let mut h = logged_in_with(&name, Setup { lang, ..Setup::default() }, "me@example.com", 12, 3);
        h.app.page = Page::BuildList;

        for (mode, done) in [(ListMode::Files, "msg_list_copied"), (ListMode::Tree, "msg_tree_copied")] {
            let result = fill(tr(lang, done), &[("n", "128")]);
            h.app.tools.filter.list_mode = mode;
            h.app.tools.filter.list_log.write(LogKind::Success, &result, true);

            for busy in [false, true] {
                h.app.tools.filter.busy = busy;
                let out = render_at_size(&mut h, 900.0, 620.0);
                // Rảnh thì phải thấy dòng kết quả; đang chạy thì phải thấy dòng "Đang xử lý..." (kết quả chỉ hiện khi xong việc).
                let (what, label) = if busy {
                    ("dòng đang xử lý", tr(lang, "lbl_working"))
                } else {
                    ("dòng kết quả", result.as_str())
                };
                let rect = painted_text_rect(&out, label).unwrap_or_else(|| {
                    panic!("{}: {what} nằm ngoài vùng nhìn thấy (busy = {busy}, {mode:?})", lang.code())
                });
                assert!(screen.contains_rect(rect), "{}: {what} {rect:?} tràn khỏi cửa sổ {screen:?}", lang.code());
                out.drop_without_applying_deltas();
            }
        }
    }
}

/// Độ đục (0-255) của màu mà dòng chữ `label` được vẽ: 255 là bình thường, nhỏ hơn là bị làm mờ vì điều khiển đang bị khoá
/// (egui nhân độ trong suốt của màu chữ khi `Ui::disable`).
fn text_alpha(out: &egui::FullOutput, label: &str) -> u8 {
    fn find(shape: &egui::epaint::Shape, label: &str) -> Option<u8> {
        match shape {
            egui::epaint::Shape::Text(t) if t.galley.text() == label => Some(t.fallback_color.a()),
            egui::epaint::Shape::Vec(list) => list.iter().find_map(|s| find(s, label)),
            _ => None,
        }
    }
    out.shapes
        .iter()
        .find_map(|clipped| find(&clipped.shape, label))
        .unwrap_or_else(|| panic!("không thấy chữ {label:?}"))
}

/// Bố cục trang Tạo list ở mọi ngôn ngữ và cỡ cửa sổ, từ đầu vào tới kết quả: "Kiểu xuất" nằm trong thẻ thư mục dự án, ngay dưới ô
/// thư mục và thẳng hàng bên trái với nhãn "Thư mục dự án"; thẻ bên dưới có hàng đuôi file, rồi hàng "Định dạng danh sách" (thẳng
/// hàng bên trái với tiêu đề thẻ), rồi hai nút. Mỗi nhãn đứng cùng dòng với các lựa chọn của nó và mọi nhãn nằm gọn trong cửa sổ.
/// Chế độ cây thư mục làm mờ hàng định dạng (nhãn của hàng vẫn rõ để rê chuột đọc được gợi ý), hàng "Kiểu xuất" luôn rõ.
#[test]
fn the_create_list_page_runs_from_the_input_card_to_the_buttons_in_every_language_and_window() {
    const KEYS: [&str; 10] = [
        "lbl_project_dir",
        "lbl_list_mode",
        "opt_list_mode_files",
        "opt_list_mode_tree",
        "f1_title",
        "chk_all_exts",
        "lbl_list_format",
        "opt_list_separator",
        "opt_list_newline",
        "btn_list",
    ];
    for lang in Lang::ALL {
        let name = format!("list_rows_{}", lang.code());
        let mut h = logged_in_with(&name, Setup { lang, ..Setup::default() }, "me@example.com", 12, 3);
        h.app.page = Page::BuildList;
        for (width, height) in [(900.0, 620.0), (1120.0, 740.0), (1500.0, 900.0)] {
            let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(width, height));
            for mode in [ListMode::Files, ListMode::Tree] {
                h.app.tools.filter.list_mode = mode;
                let out = render_at_size(&mut h, width, height);
                let what = format!("{}/{width}x{height}/{mode:?}", lang.code());
                let at = |key: &str| find_text(&out, tr(lang, key));

                // Nằm gọn trong cửa sổ (nhãn toàn chữ Hán ở bản Trung không có nét vẽ nên không có khung để xét).
                for key in KEYS.into_iter().chain(["btn_copy_list"]) {
                    if let Some(rect) = at(key).1 {
                        assert!(screen.contains_rect(rect), "{what}: {key} {rect:?} tràn khỏi cửa sổ {screen:?}");
                    }
                }

                let project = at("lbl_project_dir").0;
                let folder_button = find_text(&out, "📁").0;
                let (mode_label, files, tree) =
                    (at("lbl_list_mode").0, at("opt_list_mode_files").0, at("opt_list_mode_tree").0);
                let (title, all) = (at("f1_title").0, at("chk_all_exts").0);
                let (format_label, separator, newline) =
                    (at("lbl_list_format").0, at("opt_list_separator").0, at("opt_list_newline").0);
                let (export, copy) = (at("btn_list").0, at("btn_copy_list").0);
                let same_line = |a: f32, b: f32| (a - b).abs() < 6.0;

                // Thẻ thư mục dự án: "Kiểu xuất" dưới ô thư mục, thẳng cột bên trái với nhãn của thẻ, lựa chọn nằm bên phải nhãn.
                assert!(mode_label.y > folder_button.y + 10.0, "{what}: Kiểu xuất phải nằm dưới ô thư mục");
                assert!(
                    (mode_label.x - project.x).abs() < 1.5,
                    "{what}: Kiểu xuất lệch trái: {mode_label:?} / {project:?}"
                );
                assert!(files.x > mode_label.x && tree.x > files.x, "{what}: lựa chọn phải nằm bên phải nhãn");
                assert!(same_line(mode_label.y, files.y) && same_line(mode_label.y, tree.y), "{what}: hàng Kiểu xuất");

                // Thẻ thứ hai nằm dưới thẻ thư mục: tiêu đề, hàng đuôi file, hàng định dạng rồi hai nút.
                assert!(title.y > mode_label.y + 15.0, "{what}: thẻ tạo danh sách nằm dưới Kiểu xuất");
                assert!(all.y > title.y + 10.0, "{what}: hàng đuôi nằm dưới tiêu đề thẻ");
                assert!(format_label.y > all.y + 15.0, "{what}: hàng định dạng nằm dưới hàng đuôi");
                assert!((format_label.x - title.x).abs() < 1.5, "{what}: hàng định dạng lệch trái: {format_label:?}");
                assert!(separator.x > format_label.x && newline.x > separator.x, "{what}: thứ tự trong hàng định dạng");
                assert!(
                    same_line(format_label.y, separator.y) && same_line(format_label.y, newline.y),
                    "{what}: hàng Định dạng danh sách"
                );
                assert!(export.y > format_label.y + 15.0 && same_line(export.y, copy.y), "{what}: hai nút nằm dưới");

                let dimmed = mode == ListMode::Tree;
                for key in ["opt_list_separator", "opt_list_newline"] {
                    let alpha = text_alpha(&out, tr(lang, key));
                    assert_eq!(alpha < 255, dimmed, "{what}: {key} có độ đục {alpha}/255");
                }
                for key in ["lbl_list_mode", "opt_list_mode_files", "opt_list_mode_tree", "lbl_list_format"] {
                    assert_eq!(text_alpha(&out, tr(lang, key)), 255, "{what}: {key} luôn rõ");
                }
                out.drop_without_applying_deltas();
            }
        }
    }
}

// ----- Bộ đuôi file dùng chung của hai tab: "Tất cả", ô .jpeg và ô "Đuôi khác" ---------------------------------------

/// Thư mục `Everything` cho các test "Tất cả": bốn file thường ở gốc (`a.ARW`, `b.JPG`, `c.mp4`, `notes.txt`), hai file rác của
/// hệ điều hành (`Thumbs.db`, `._b.JPG`), thư mục `Folder.JPG` (tên giống một ảnh, bên trong có `inner.txt`) và thư mục con `sub`
/// (có `d.png`).
fn everything(shoot: &Shoot) -> PathBuf {
    let dir = shoot.root.path().join("Everything");
    for name in ["a.ARW", "b.JPG", "c.mp4", "notes.txt", "Thumbs.db", "._b.JPG", "Folder.JPG/inner.txt", "sub/d.png"] {
        let path = dir.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        write(&path, name);
    }
    dir
}

/// Bốn file thường nằm thẳng trong [`everything`], theo thứ tự chữ.
const EVERYTHING_FILES: [&str; 4] = ["a.ARW", "b.JPG", "c.mp4", "notes.txt"];

/// Cây của [`everything`] khi lấy mọi file: cả hai thư mục con (kể cả `Folder.JPG`) có mặt và đứng trước các file; file rác thì không.
fn everything_tree() -> String {
    [
        "Everything",
        "├── Folder.JPG",
        "│   └── inner.txt",
        "├── sub",
        "│   └── d.png",
        "├── a.ARW",
        "├── b.JPG",
        "├── c.mp4",
        "└── notes.txt",
    ]
    .join(newline())
}

/// "Tất cả" ở tab Tạo list: chỉ cần bật ô đó là đủ (bình thường không chọn đuôi nào thì báo thiếu đuôi), các ô tick và ô "Đuôi khác"
/// không còn tác dụng; XUẤT .TXT và SAO CHÉP liệt kê mọi file thường nằm thẳng trong thư mục: không có thư mục (kể cả `Folder.JPG`),
/// không có file rác của hệ điều hành, không có `<tên thư mục>.txt` do chính lần xuất trước ghi ra. Log sử dụng ghi `*` thay cho
/// danh sách đuôi.
#[test]
fn create_list_all_lists_every_regular_file_of_the_folder_and_nothing_else() {
    let mut h = logged_in("list_all_flat", json!({"tools": 1}));
    let shoot = shoot();
    let dir = everything(&shoot);
    let out = dir.join("Everything.txt");
    h.set_script(|s| s.deduct = ok_deduct(11, 3, 1, 0));
    h.app.tools.filter.list_dir = dir_text(&dir);

    // Không chọn gì thì thiếu đuôi; chỉ bật "Tất cả" (không tick, không nhập tay) là chạy được.
    h.app.tools.filter.list_exts = ExtPick::default();
    h.app.click_build_list();
    assert_eq!(h.app.tools.filter.list_log.text(), text("msg_no_ext"));
    assert!(!h.app.tools.filter.busy && !out.exists());
    h.app.tools.filter.list_exts.all = true;
    export_list_and_wait(&mut h, 1);
    assert_eq!(default_list_names(&out), EVERYTHING_FILES);
    let created = fill(text("msg_list_created"), &[("path", &out.to_string_lossy())]);
    assert_eq!(h.app.tools.filter.list_log.text(), created);
    let usage = &h.server.requests_to("/log_usage.php")[0];
    assert_eq!(field(usage, "tool_name"), "Build List");
    assert_eq!(field(usage, "details"), r#"{"extensions": ["*"]}"#);

    // Ô tick và ô "Đuôi khác" (ở đây `.png` và `xyz`) không có tác dụng khi bật "Tất cả"; `Everything.txt` vừa ghi nằm sẵn trong
    // thư mục nhưng không lọt vào danh sách mới, cả khi xuất lại lẫn khi chép.
    let pick = &mut h.app.tools.filter.list_exts;
    pick.ticks = [false, false, false, false, false, false, true];
    pick.custom = "xyz".into();
    export_list_and_wait(&mut h, 2);
    assert_eq!(default_list_names(&out), EVERYTHING_FILES);
    copy_list_and_wait(&mut h, 3);
    assert_eq!(list_entries(h.copied.last().unwrap(), &ListFormat::default()), EVERYTHING_FILES);
    assert_eq!(h.app.tools.filter.list_log.text(), fill(text("msg_list_copied"), &[("n", "4")]));
    for usage in h.server.requests_to("/log_usage.php") {
        assert_eq!(field(&usage, "details"), r#"{"extensions": ["*"]}"#);
    }
    assert!(a_log_is_empty(&h), "kết quả của Tạo list không được ghi vào log của tab Lọc file");
}

/// "Tất cả" ở chế độ cây thư mục: cây gồm mọi file của mọi thư mục con (thư mục đứng trước file, file rác không có mặt); các file
/// `Everything.txt` và `Everything_tree.txt` mà lần xuất trước ghi vào thư mục gốc không lọt vào cây hay danh sách của lần sau.
#[test]
fn create_list_all_draws_the_tree_of_every_file_and_never_lists_its_own_exports() {
    let mut h = logged_in("list_all_tree", json!({"tools": 1}));
    let shoot = shoot();
    let dir = everything(&shoot);
    let (list_file, tree_file) = (dir.join("Everything.txt"), dir.join("Everything_tree.txt"));
    h.set_script(|s| s.deduct = ok_deduct(11, 3, 1, 0));
    h.app.tools.filter.list_dir = dir_text(&dir);
    h.app.tools.filter.list_exts.all = true;
    h.app.tools.filter.list_mode = ListMode::Tree;

    copy_list_and_wait(&mut h, 1);
    assert_eq!(h.copied.last().unwrap(), &everything_tree());
    assert_eq!(h.app.tools.filter.list_log.text(), fill(text("msg_tree_copied"), &[("n", "6")]));
    assert!(!list_file.exists() && !tree_file.exists(), "SAO CHÉP không ghi file");

    // Xuất cây ra file rồi xuất danh sách file: mỗi cái vào file riêng, và cái nọ không lọt vào cái kia.
    export_list_and_wait(&mut h, 2);
    assert_eq!(fs::read_to_string(&tree_file).unwrap(), everything_tree());
    h.app.tools.filter.list_mode = ListMode::Files;
    export_list_and_wait(&mut h, 3);
    assert_eq!(default_list_names(&list_file), EVERYTHING_FILES);

    // Cả hai file nay nằm sẵn trong thư mục gốc, nhưng cây và danh sách xuất lại vẫn y như cũ.
    h.app.tools.filter.list_mode = ListMode::Tree;
    copy_list_and_wait(&mut h, 4);
    assert_eq!(h.copied.last().unwrap(), &everything_tree());
    export_list_and_wait(&mut h, 5);
    assert_eq!(fs::read_to_string(&tree_file).unwrap(), everything_tree());
    h.app.tools.filter.list_mode = ListMode::Files;
    copy_list_and_wait(&mut h, 6);
    assert_eq!(list_entries(h.copied.last().unwrap(), &ListFormat::default()), EVERYTHING_FILES);
    for usage in h.server.requests_to("/log_usage.php") {
        assert_eq!(field(&usage, "details"), r#"{"extensions": ["*"]}"#);
    }
}

/// Thư mục không có file nào để liệt kê ("Tất cả" ở thư mục rỗng, chỉ có file rác, hoặc chỉ có thư mục con ở kiểu danh sách file):
/// log nói "không có file nào" (không phải "không khớp đuôi nào"), vẫn bị tính phí như mọi lần Tạo list không ra gì, không ghi
/// file, không chép, không ghi log sử dụng. Cây của thư mục chỉ có thư mục con thì có nội dung.
#[test]
fn create_list_all_in_a_folder_without_files_says_so_and_still_charges() {
    let mut h = logged_in("list_all_empty", json!({"tools": 1}));
    let shoot = shoot();
    let root = shoot.root.path();
    let (empty, junk, only_folders) = (root.join("Empty"), root.join("OnlyJunk"), root.join("OnlyFolders"));
    fs::create_dir_all(&empty).unwrap();
    fs::create_dir_all(&junk).unwrap();
    for name in ["Thumbs.db", "._a.ARW", ".DS_Store"] {
        write(&junk.join(name), name);
    }
    fs::create_dir_all(only_folders.join("sub")).unwrap();
    write(&only_folders.join("sub").join("x.txt"), "x");
    h.app.tools.filter.list_exts.all = true;

    let runs = [
        (&empty, ListMode::Files),
        (&junk, ListMode::Files),
        (&only_folders, ListMode::Files),
        (&empty, ListMode::Tree),
        (&junk, ListMode::Tree),
    ];
    let mut clicks = 0;
    for (dir, mode) in runs {
        h.app.tools.filter.list_dir = dir_text(dir);
        h.app.tools.filter.list_mode = mode;
        for click in [PeaMarkApp::click_build_list, PeaMarkApp::click_copy_list] {
            h.app.tools.filter.list_log.clear();
            click(&mut h.app);
            h.pump_until("Tạo list xong", |a| !a.tools.filter.busy);
            clicks += 1;
            let what = format!("{} ({mode:?})", dir.display());
            assert_eq!(h.app.tools.filter.list_log.text(), text("msg_list_empty_all"), "{what}");
            assert_eq!(h.app.tools.filter.list_log.lines()[0].kind, LogKind::Hint, "{what}");
        }
    }
    h.settle(150);
    assert_eq!(h.server.requests_to("/deduct_balance.php").len(), clicks, "mỗi lần bấm đều bị trừ phí");
    assert!(h.server.requests_to("/log_usage.php").is_empty());
    assert!(h.copied.is_empty(), "không có gì để chép");
    for (dir, name) in [(&empty, "Empty"), (&junk, "OnlyJunk"), (&only_folders, "OnlyFolders")] {
        assert!(!dir.join(format!("{name}.txt")).exists() && !dir.join(format!("{name}_tree.txt")).exists(), "{name}");
    }

    // Chế độ cây: thư mục chỉ có thư mục con thì đã có file bên trong, nên có cây.
    h.app.tools.filter.list_dir = dir_text(&only_folders);
    h.app.tools.filter.list_mode = ListMode::Tree;
    copy_list_and_wait(&mut h, 1);
    assert_eq!(h.copied.last().unwrap(), &["OnlyFolders", "└── sub", "    └── x.txt"].join(newline()));
}

/// Ô `.jpeg` chỉ khớp đúng đuôi `.jpeg` (không gộp `.jpg`); muốn lấy `.jpg` thì gõ `jpg` ở ô "Đuôi khác" (vì vậy tab Tạo list mở ra
/// với ô này ghi sẵn `jpg`). Log sử dụng ghi đúng bộ đuôi đã dùng: ô tick trước, ô nhập tay sau.
#[test]
fn the_jpeg_box_matches_only_jpeg_and_jpg_goes_in_the_other_extensions_box() {
    let mut h = logged_in("list_jpeg_vs_jpg", json!({"tools": 1}));
    let shoot = shoot();
    let pics = shoot.root.path().join("Pics");
    fs::create_dir_all(&pics).unwrap();
    for name in ["a.jpeg", "B.JPEG", "c.jpg", "D.JPG", "e.png"] {
        write(&pics.join(name), name);
    }
    h.set_script(|s| s.deduct = ok_deduct(11, 3, 1, 0));
    h.app.tools.filter.list_dir = dir_text(&pics);

    let (none, jpeg, png) = (
        [false; 7],
        [false, false, false, true, false, false, false],
        [false, false, false, false, false, false, true],
    );
    let cases: [([bool; 7], &str, &[&str], &str); 4] = [
        (jpeg, "", &["B.JPEG", "a.jpeg"], r#"[".JPEG"]"#),
        (jpeg, "jpg", &["B.JPEG", "D.JPG", "a.jpeg", "c.jpg"], r#"[".JPEG", ".JPG"]"#),
        (none, "jpg", &["D.JPG", "c.jpg"], r#"[".JPG"]"#), // lựa chọn khởi đầu của tab Tạo list
        (png, "", &["e.png"], r#"[".PNG"]"#),
    ];
    for (i, (ticks, custom, expected, labels)) in cases.into_iter().enumerate() {
        let pick = &mut h.app.tools.filter.list_exts;
        pick.ticks = ticks;
        pick.custom = custom.into();
        copy_list_and_wait(&mut h, i + 1);
        let pasted = list_entries(h.copied.last().unwrap(), &ListFormat::default());
        assert_eq!(pasted, expected, "ticks {ticks:?} + ô nhập {custom:?}");
        let details = field(&h.server.requests_to("/log_usage.php")[i], "details");
        assert_eq!(details, format!(r#"{{"extensions": {labels}}}"#), "ticks {ticks:?} + ô nhập {custom:?}");
    }
}

/// Ô "Đuôi khác" nhận đuôi gõ theo mọi cách quen tay: có hay không có dấu chấm, hoa hay thường, cách nhau bằng dấu phẩy, chấm phẩy,
/// khoảng trắng hay tab, kể cả dạng `*.jpg`; chữ gợi ý `cr2, mov, .txt` dùng được nguyên văn. Ô tick và ô nhập tay cộng lại với nhau.
/// Chỉ có dấu sao, dấu chấm hay dấu chấm phẩy thì chưa phải đuôi nào: báo thiếu đuôi, chưa trừ phí.
#[test]
fn the_other_extensions_box_takes_extensions_however_they_are_typed() {
    let mut h = logged_in("list_typed_exts", json!({"tools": 1}));
    let shoot = shoot();
    let mixed = shoot.root.path().join("Mixed");
    fs::create_dir_all(&mixed).unwrap();
    for name in ["a.CR2", "b.MOV", "c.txt", "d.jpg", "e.arw", "f.doc"] {
        write(&mixed.join(name), name);
    }
    h.set_script(|s| s.deduct = ok_deduct(11, 3, 1, 0));
    h.app.tools.filter.list_dir = dir_text(&mixed);

    let (none, arw) = ([false; 7], [true, false, false, false, false, false, false]);
    let cases: [(&str, [bool; 7], &[&str]); 6] = [
        ("cr2, mov, .txt", none, &["a.CR2", "b.MOV", "c.txt"]), // đúng chữ gợi ý
        ("*.jpg; mov", none, &["b.MOV", "d.jpg"]),
        ("  .CR2 ,, cr2;  Cr2 ", none, &["a.CR2"]),
        ("DOC\tTXT", none, &["c.txt", "f.doc"]),
        ("cr2", arw, &["a.CR2", "e.arw"]),
        ("MOV", arw, &["b.MOV", "e.arw"]),
    ];
    for (i, (custom, ticks, expected)) in cases.into_iter().enumerate() {
        let pick = &mut h.app.tools.filter.list_exts;
        pick.ticks = ticks;
        pick.custom = custom.into();
        copy_list_and_wait(&mut h, i + 1);
        let pasted = list_entries(h.copied.last().unwrap(), &ListFormat::default());
        assert_eq!(pasted, expected, "ô nhập {custom:?}");
    }

    let charged = h.server.requests_to("/deduct_balance.php").len();
    for custom in ["*", ".", ";", " ; * ", "*."] {
        h.app.tools.filter.list_exts.ticks = [false; 7];
        h.app.tools.filter.list_exts.custom = custom.into();
        h.app.click_copy_list();
        assert_eq!(h.app.tools.filter.list_log.text(), text("msg_no_ext"), "ô nhập {custom:?}");
        assert!(!h.app.tools.filter.busy);
    }
    h.settle(100);
    assert_eq!(h.server.requests_to("/deduct_balance.php").len(), charged, "lỗi đầu vào: chưa trừ phí");
}

/// Gõ bằng bàn phím vào ô "Đuôi khác" ghi vào đúng bộ đuôi của tab đang mở (Tạo list hay Lọc file); khi "Tất cả" đang bật thì ô bị khoá
/// nên gõ vào không đổi gì.
#[test]
fn typing_in_the_other_extensions_box_fills_the_extension_set_of_its_own_tab() {
    let mut h = logged_in("typing_exts", json!({}));
    h.app.tools.filter.list_exts.custom.clear();
    h.app.tools.filter.transfer.exts.custom.clear();

    // Tab Tạo list với "Tất cả" bật: ô bị khoá, bấm vào rồi gõ không có tác dụng.
    h.app.page = Page::BuildList;
    h.app.tools.filter.list_exts.all = true;
    h.render(3);
    h.click_label(text("ph_custom_exts"));
    type_text(&mut h, "xyz");
    assert!(h.app.tools.filter.list_exts.custom.is_empty(), "ô bị khoá không nhận chữ");

    // Tắt "Tất cả": gõ được; mỗi tab nhận chữ của riêng mình.
    h.app.tools.filter.list_exts.all = false;
    h.render(3);
    h.click_label(text("ph_custom_exts"));
    type_text(&mut h, "cr2, mov");
    assert_eq!(h.app.tools.filter.list_exts.custom, "cr2, mov");
    assert!(h.app.tools.filter.transfer.exts.custom.is_empty());

    h.app.page = Page::Filter;
    h.render(3);
    h.click_label(text("ph_custom_exts"));
    type_text(&mut h, ".txt");
    assert_eq!(h.app.tools.filter.transfer.exts.custom, ".txt");
    assert_eq!(h.app.tools.filter.list_exts.custom, "cr2, mov", "tab Tạo list không đổi");
}

/// Ô "Tất cả" của tab Tạo list: bật thì các ô đuôi và ô "Đuôi khác" bị làm mờ và không nhận bấm (lựa chọn của chúng vẫn được giữ),
/// tắt thì dùng lại; ô "Tất cả" thì luôn rõ.
#[test]
fn the_create_list_all_checkbox_turns_the_other_extension_boxes_off_and_keeps_their_choices() {
    let mut h = logged_in("list_all_checkbox", json!({}));
    h.app.page = Page::BuildList;
    let ticks = |h: &Harness| h.app.tools.filter.list_exts.ticks;
    let alpha = |h: &mut Harness, label: &str| {
        let out = render_at_size(h, 1120.0, 740.0);
        let a = text_alpha(&out, label);
        out.drop_without_applying_deltas();
        a
    };
    h.render(3);

    // Chưa bật "Tất cả": ô đuôi nhận bấm (khởi đầu không tick ô nào).
    assert_eq!(ticks(&h), [false; 7]);
    h.click_label(".arw");
    h.click_label(".jpeg");
    assert_eq!(ticks(&h), [true, false, false, true, false, false, false]);
    assert_eq!(alpha(&mut h, ".cr3"), 255);

    // Bật "Tất cả": các ô đuôi không nhận bấm nữa, ô nhập tay giữ nguyên chữ `jpg` ghi sẵn.
    h.click_label(text("chk_all_exts"));
    assert!(h.app.tools.filter.list_exts.all);
    h.render(3);
    h.click_label(".arw");
    h.click_label(".cr3");
    assert_eq!(ticks(&h), [true, false, false, true, false, false, false], "lúc chọn Tất cả, các ô đuôi không đổi");
    assert_eq!(h.app.tools.filter.list_exts.custom, "jpg");
    assert_eq!(alpha(&mut h, text("chk_all_exts")), 255, "ô Tất cả luôn rõ");
    for label in [".cr3", ".jpeg", text("lbl_custom_exts")] {
        assert!(alpha(&mut h, label) < 255, "{label:?} phải bị làm mờ khi chọn Tất cả");
    }

    // Tắt lại: lựa chọn cũ còn nguyên và các ô dùng được trở lại.
    h.click_label(text("chk_all_exts"));
    assert!(!h.app.tools.filter.list_exts.all);
    h.render(3);
    assert_eq!(ticks(&h), [true, false, false, true, false, false, false]);
    h.click_label(".cr3");
    assert_eq!(ticks(&h), [true, true, false, true, false, false, false]);
    assert_eq!(alpha(&mut h, ".cr3"), 255);
}

/// Hai tab dùng chung một hàng đuôi file: cùng các ô theo cùng thứ tự ("Tất cả", rồi `.arw .cr3 .dng .jpeg .mp4 .nef .png`, rồi nhãn
/// và ô "Đuôi khác" với cùng chữ gợi ý), và khoảng cách giữa các phần tử giống hệt nhau ở mọi ngôn ngữ và cỡ cửa sổ.
#[test]
fn both_file_tabs_draw_the_same_extension_row_in_every_language() {
    for lang in Lang::ALL {
        let name = format!("same_ext_row_{}", lang.code());
        let mut h = logged_in_with(&name, Setup { lang, ..Setup::default() }, "me@example.com", 12, 3);
        // Để trống ô "Đuôi khác" ở cả hai tab thì chữ gợi ý hiện ra ở cả hai (Tạo list mở ra với `jpg` ghi sẵn).
        h.app.tools.filter.list_exts.custom.clear();
        h.app.tools.filter.transfer.exts.custom.clear();
        let row = [
            tr(lang, "chk_all_exts"),
            ".arw",
            ".cr3",
            ".dng",
            ".jpeg",
            ".mp4",
            ".nef",
            ".png",
            tr(lang, "lbl_custom_exts"),
            tr(lang, "ph_custom_exts"),
        ];
        for (width, height) in [(1120.0, 740.0), (1500.0, 900.0)] {
            let mut rows: Vec<Vec<egui::Pos2>> = Vec::new();
            for page in [Page::BuildList, Page::Filter] {
                h.app.page = page;
                let out = render_at_size(&mut h, width, height);
                rows.push(row.iter().map(|label| find_text(&out, label).0).collect());
                out.drop_without_applying_deltas();
            }
            let (list, filter) = (&rows[0], &rows[1]);
            for (i, label) in row.iter().enumerate() {
                let (a, b) = (list[i] - list[0], filter[i] - filter[0]);
                assert!(
                    (a - b).length() < 0.5,
                    "{}/{width}x{height}: {label:?} cách ô \"Tất cả\" {a:?} ở Tạo list nhưng {b:?} ở Lọc file",
                    lang.code()
                );
            }
        }
    }
}

/// Chữ và gợi ý của hàng đuôi file dùng chung có đủ ở ba ngôn ngữ; gợi ý của ô "Đuôi khác" nêu `cr2, mov, .txt` và nói rõ `.jpg` gõ ở ô
/// này còn ô `.jpeg` chỉ khớp `.jpeg`.
#[test]
fn the_extension_row_texts_and_tooltips_exist_in_every_language() {
    for lang in Lang::ALL {
        let code = lang.code();
        for key in ["chk_all_exts", "lbl_custom_exts", "ph_custom_exts", "msg_list_empty_all"] {
            assert_ne!(tr(lang, key), key, "{code}: thiếu chữ {key}");
        }
        assert!(tr(lang, "ph_custom_exts").contains("cr2, mov, .txt"), "{code}: gợi ý của ô Đuôi khác");
        for key in ["tt_tr_all_exts", "tt_list_all_exts", "tt_custom_exts"] {
            assert!(!tooltip(lang, key).is_empty(), "{code}: thiếu gợi ý {key}");
        }
        let tip = tooltip(lang, "tt_custom_exts");
        for needed in ["cr2, mov, .txt", ".jpg", ".jpeg"] {
            assert!(tip.contains(needed), "{code}: gợi ý của ô Đuôi khác phải nêu {needed:?}: {tip}");
        }
    }
}

/// Mở app là vào tab đầu tiên của thanh bên (NLE Convert).
#[test]
fn a_fresh_app_opens_on_the_first_sidebar_tab() {
    let h = Harness::new("first_tab", Setup::default(), Script::default());
    assert_eq!(h.app.page, Page::Nle);
    assert_eq!(h.app.page, Page::TOOLS[0]);
}

// ----- Preset: LR → C1 (cả thư mục) --------------------------------------------------------------------------------

/// Nội dung `.costyle` mà server giả trả về cho file `name`: nhiều dòng, có tiếng Việt, mang tên file để thấy mỗi file
/// nhận đúng kết quả của mình.
fn costyle_of(name: &str) -> String {
    format!("<?xml version=\"1.0\"?>\n<Style name=\"Màu phim {name}\">\n</Style>\n")
}

/// Nội dung file ghi ra đĩa: mỗi `\n` thành xuống dòng của hệ điều hành (`os.linesep`), như `open(..., "w")` của Python.
fn on_disk(content: &str) -> String {
    content.replace('\n', pytext::OS_NEWLINE)
}

/// Danh sách "loại file" của hộp mở/lưu, dạng chuỗi có chủ sở hữu để so sánh với lần gọi đã ghi.
fn types(entries: &[(&str, &[&str])]) -> OwnedTypes {
    entries.iter().map(|(name, exts)| (name.to_string(), exts.iter().map(|e| e.to_string()).collect())).collect()
}

fn log_of(log: &LogBox) -> Vec<(LogKind, String)> {
    log.lines().iter().map(|line| (line.kind, line.text.clone())).collect()
}

/// Tên mọi mục trong `dir` (file lẫn thư mục), đã sắp xếp.
fn dir_listing(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> =
        fs::read_dir(dir).unwrap().map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

/// Nội dung (LF) của file Lightroom `name`: có tiếng Việt, mang tên file để mỗi file gửi lên một nội dung riêng.
fn lr_source_lf(name: &str) -> String {
    format!("<x:xmpmeta>\n  <crs:Name>{name} Tiếng Việt</crs:Name>\n</x:xmpmeta>\n")
}

/// Thư mục nguồn của tab Preset ở chế độ LR → C1: các file `names` (xuống dòng CRLF như file tạo trên Windows) cộng vài
/// mục phải bị bỏ qua (một file `.txt`, một thư mục tên `Thu_muc.xmp`). Đã chọn chế độ LR → C1 và điền ô thư mục nguồn.
fn lr_box(h: &mut Harness, names: &[&str]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for name in names {
        fs::write(dir.path().join(name), lr_source_lf(name).replace('\n', "\r\n")).unwrap();
    }
    write(&dir.path().join("ghi_chu.txt"), "bỏ qua");
    fs::create_dir_all(dir.path().join("Thu_muc.xmp")).unwrap();
    let preset = &mut h.app.tools.preset;
    preset.select_mode(PresetMode::LrToC1);
    preset.folder = dir_text(dir.path());
    dir
}

/// Mỗi file của `names` nhận `.costyle` của riêng nó; số dư mới giảm 1 Gold sau mỗi file, bắt đầu từ `start_gold - 1`.
fn serve_costyles(h: &mut Harness, names: &[&str], start_gold: i64) {
    h.set_script(|s| {
        for (i, name) in names.iter().enumerate() {
            s.lr_by_file.insert(name.to_string(), ok_lr(&costyle_of(name), start_gold - 1 - i as i64, 1));
        }
    });
}

/// Bấm nút bắt đầu của tab Preset rồi chờ hộp thoại kết quả và ít nhất `usage` lần log sử dụng.
fn run_preset(h: &mut Harness, usage: usize) {
    h.app.click_preset_start();
    assert!(h.app.tools.preset.busy, "nút phải bị khoá ngay khi bấm");
    h.pump_until("hộp thoại kết quả", |a| a.dialog.is_some());
    h.pump_until_requests("log_usage", |r| r.iter().filter(|x| x.path == "/log_usage.php").count() >= usage);
}

/// Tên các file đã gửi lên `lr_xmp_to_c1.php`, theo thứ tự gửi.
fn lr_sent_names(h: &Harness) -> Vec<String> {
    h.server.requests_to("/lr_xmp_to_c1.php").iter().map(|req| field(req, "filename")).collect()
}

#[test]
fn preset_lr_to_c1_converts_every_lightroom_file_of_the_folder_and_the_server_bills_each_one() {
    let mut h = logged_in("preset_lr_ok", json!({"lr_c1": 1}));
    // `B.lrtemplate` và `B.xmp` cùng tên gốc; `c.XMP` viết hoa đuôi vẫn được nhận. File khác đuôi và thư mục bị bỏ qua.
    let dir = lr_box(&mut h, &["B.xmp", "A.xmp", "B.lrtemplate", "c.XMP"]);
    let names = ["A.xmp", "B.lrtemplate", "B.xmp", "c.XMP"];
    serve_costyles(&mut h, &names, 12);

    run_preset(&mut h, 4);

    // Mỗi file một request, theo thứ tự sắp xếp: xuống dòng về `\n` (như `open(..., "r")`), kèm token và tên file.
    let sent = h.server.requests_to("/lr_xmp_to_c1.php");
    assert_eq!(sent.len(), 4);
    for (req, name) in sent.iter().zip(names) {
        assert_eq!(req.header("authorization"), Some("Bearer jwt.new"));
        assert_eq!(field(req, "filename"), name);
        assert_eq!(field(req, "file_data"), lr_source_lf(name));
    }

    // `.costyle` nằm ngay cạnh file nguồn; hai file cùng tên gốc không đè nhau; file nguồn không bị đụng tới.
    let outputs = ["A_Converted.costyle", "B_Converted.costyle", "B_xmp_Converted.costyle", "c_Converted.costyle"];
    for (name, out) in names.iter().zip(outputs) {
        assert_eq!(fs::read_to_string(dir.path().join(out)).unwrap(), on_disk(&costyle_of(name)), "{out}");
        assert_eq!(fs::read_to_string(dir.path().join(name)).unwrap(), lr_source_lf(name).replace('\n', "\r\n"));
    }
    let mut expected_listing: Vec<String> =
        names.iter().chain(&outputs).chain(&["ghi_chu.txt", "Thu_muc.xmp"]).map(|name| name.to_string()).collect();
    expected_listing.sort();
    assert_eq!(dir_listing(dir.path()), expected_listing, "không có thư mục sao lưu vì không file cũ nào bị ghi đè");

    let expected_log: Vec<(LogKind, String)> =
        names.iter().zip(outputs).map(|(name, out)| (LogKind::Success, format!("✅ {name}  ->  {out}"))).collect();
    assert_eq!(log_of(&h.app.tools.preset.log), expected_log);
    let summary = format!("{}: 4/4\n{}", text("msg_c1x_done"), dir_text(dir.path()));
    assert_eq!(info_dialog(&h), ("dlg_success", summary));
    assert!(!h.app.tools.preset.busy && h.app.tools.preset.unsaved.is_empty());

    // Phí do server trừ ngay trong từng request chuyển đổi: không có deduct_balance.php, số dư lấy từ phản hồi cuối.
    assert!(h.server.requests_to("/deduct_balance.php").is_empty());
    let account = h.app.session.account();
    assert_eq!((account.gold, account.coin), (8, 3));

    // Mỗi file một log sử dụng riêng, đi ngay sau request chuyển đổi của chính nó.
    let order: Vec<String> = paths(&h.server.requests())
        .into_iter()
        .filter(|p| p.ends_with("/lr_xmp_to_c1.php") || p.ends_with("/log_usage.php"))
        .collect();
    assert_eq!(order, ["POST /lr_xmp_to_c1.php", "POST /log_usage.php"].repeat(4));
    let usage = h.server.requests_to("/log_usage.php");
    assert_eq!(usage.len(), 4);
    for (req, name) in usage.iter().zip(names) {
        assert_eq!(req.header("authorization"), Some("Bearer jwt.new"));
        assert_eq!(field(req, "tool_name"), "LR to C1");
        assert_eq!(field(req, "details"), format!(r#"{{"filename": "{name}"}}"#));
        assert_eq!(field(req, "gold_deducted"), "1");
        assert_eq!(field(req, "coin_deducted"), "0");
    }

    // Chạy lại: log cũ bị xoá, và các `.costyle` do lần trước tạo ra được sao lưu rồi mới bị ghi đè.
    h.app.dialog = None;
    h.app.click_preset_start();
    h.pump_until("hộp thoại kết quả", |a| a.dialog.is_some());
    let backups = backup_dirs(dir.path());
    assert_eq!(backups.len(), 1);
    let mut backed_up: Vec<String> = outputs.iter().map(|out| out.to_string()).collect();
    backed_up.sort();
    assert_eq!(dir_listing(&backups[0]), backed_up);
    let expected_log: Vec<(LogKind, String)> = names
        .iter()
        .zip(outputs)
        .map(|(&name, out)| (LogKind::Success, fill(text("msg_preset_item_backup"), &[("src", name), ("dst", out)])))
        .collect();
    assert_eq!(log_of(&h.app.tools.preset.log), expected_log, "mọi dòng của lần chạy lại đều nêu việc sao lưu");
    let backup_note = format!("\n{}:\n{}", text("msg_c1x_backup_note"), dir_text(&backups[0]));
    let summary = format!("{}: 4/4\n{}{backup_note}", text("msg_c1x_done"), dir_text(dir.path()));
    assert_eq!(info_dialog(&h), ("dlg_success", summary));
}

#[test]
fn preset_lr_to_c1_backs_up_a_costyle_that_already_exists_before_overwriting_it() {
    let mut h = logged_in("preset_lr_backup", json!({"lr_c1": 1}));
    let dir = lr_box(&mut h, &["A.xmp", "B.xmp"]);
    serve_costyles(&mut h, &["A.xmp", "B.xmp"], 12);
    // `A_Converted.costyle` đã có sẵn (bản người dùng đã chỉnh tay); `B_Converted.costyle` thì chưa.
    let mine = "<Style>bản của người dùng</Style>\r\n";
    fs::write(dir.path().join("A_Converted.costyle"), mine).unwrap();

    run_preset(&mut h, 2);

    // Bản cũ được sao lưu nguyên byte vào thư mục con kèm thời gian rồi mới bị ghi đè; B mới nên không có bản sao lưu.
    let backups = backup_dirs(dir.path());
    assert_eq!(backups.len(), 1);
    assert_eq!(fs::read_to_string(backups[0].join("A_Converted.costyle")).unwrap(), mine);
    assert_eq!(fs::read_dir(&backups[0]).unwrap().count(), 1);
    assert_eq!(fs::read_to_string(dir.path().join("A_Converted.costyle")).unwrap(), on_disk(&costyle_of("A.xmp")));
    assert_eq!(fs::read_to_string(dir.path().join("B_Converted.costyle")).unwrap(), on_disk(&costyle_of("B.xmp")));
    assert_eq!(
        log_of(&h.app.tools.preset.log),
        [
            (
                LogKind::Success,
                fill(text("msg_preset_item_backup"), &[("src", "A.xmp"), ("dst", "A_Converted.costyle")])
            ),
            (LogKind::Success, "✅ B.xmp  ->  B_Converted.costyle".to_string()),
        ]
    );
    let summary = format!(
        "{}: 2/2\n{}\n{}:\n{}",
        text("msg_c1x_done"),
        dir_text(dir.path()),
        text("msg_c1x_backup_note"),
        dir_text(&backups[0])
    );
    assert_eq!(info_dialog(&h), ("dlg_success", summary));
}

#[test]
fn preset_lr_to_c1_server_errors_skip_that_file_only_and_are_not_billed() {
    // (phản hồi của server cho B.xmp, lý do hiện trong log)
    let cases = [
        (json!({"status": "error", "message": "Không đủ số dư"}).to_string(), "Không đủ số dư".to_string()),
        // Không kèm lý do: "Lỗi Server".
        (json!({"status": "error"}).to_string(), text("msg_server_error").to_string()),
        // Phản hồi không phải đối tượng JSON: thông báo giống lỗi của Python.
        ("[1, 2]".to_string(), "'list' object has no attribute 'get'".to_string()),
    ];
    for (reply, shown) in cases {
        let mut h = logged_in("preset_lr_error", json!({"lr_c1": 1}));
        let dir = lr_box(&mut h, &["A.xmp", "B.xmp", "C.xmp"]);
        serve_costyles(&mut h, &["A.xmp", "C.xmp"], 12);
        h.set_script(|s| {
            s.lr_by_file.insert("B.xmp".to_string(), reply);
        });

        run_preset(&mut h, 2);

        // Cả ba file đều được gửi; B bị từ chối nên không có `.costyle`, không bị tính phí và không có log sử dụng.
        assert_eq!(lr_sent_names(&h), ["A.xmp", "B.xmp", "C.xmp"], "{shown}");
        assert!(dir.path().join("A_Converted.costyle").is_file() && dir.path().join("C_Converted.costyle").is_file());
        assert!(!dir.path().join("B_Converted.costyle").exists(), "{shown}");
        assert_eq!(
            log_of(&h.app.tools.preset.log),
            [
                (LogKind::Success, "✅ A.xmp  ->  A_Converted.costyle".to_string()),
                (LogKind::Error, format!("❌ B.xmp: {shown}")),
                (LogKind::Success, "✅ C.xmp  ->  C_Converted.costyle".to_string()),
            ]
        );
        let summary = format!("{}: 2/3\n{}", text("msg_c1x_done"), dir_text(dir.path()));
        assert_eq!(info_dialog(&h), ("dlg_success", summary), "{shown}");
        assert!(!h.app.tools.preset.busy);
        h.settle(100);
        let usage: Vec<String> =
            h.server.requests_to("/log_usage.php").iter().map(|req| field(req, "details")).collect();
        assert_eq!(usage, [r#"{"filename": "A.xmp"}"#, r#"{"filename": "C.xmp"}"#], "{shown}");
        assert!(h.server.requests_to("/deduct_balance.php").is_empty());
        assert_eq!(h.app.session.account().gold, 10, "số dư theo phản hồi của file cuối: {shown}");
    }
}

#[test]
fn preset_lr_to_c1_stops_the_batch_when_the_server_answers_with_something_unreadable() {
    let mut h = logged_in("preset_lr_abort", json!({"lr_c1": 1}));
    let dir = lr_box(&mut h, &["A.xmp", "B.xmp", "C.xmp"]);
    serve_costyles(&mut h, &["A.xmp", "C.xmp"], 12);
    h.set_script(|s| {
        s.lr_by_file.insert("B.xmp".to_string(), "<html>Bad gateway</html>".to_string());
    });

    run_preset(&mut h, 1);

    // A xong; B nhận phản hồi không đọc được nên cả lô dừng (các file sau gần như chắc chắn cũng lỗi), C không được gửi.
    assert_eq!(lr_sent_names(&h), ["A.xmp", "B.xmp"]);
    assert!(dir.path().join("A_Converted.costyle").is_file());
    assert!(!dir.path().join("B_Converted.costyle").exists() && !dir.path().join("C_Converted.costyle").exists());
    let (title, body) = info_dialog(&h);
    assert_eq!(title, "dlg_error");
    let prefix = fill(text("msg_preset_aborted"), &[("done", "1"), ("total", "3"), ("e", "")]);
    assert!(body.starts_with(&prefix) && body.len() > prefix.len(), "{body}");
    let lines = log_of(&h.app.tools.preset.log);
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0], (LogKind::Success, "✅ A.xmp  ->  A_Converted.costyle".to_string()));
    assert_eq!(lines[1].0, LogKind::Error);
    assert!(lines[1].1.starts_with("❌ B.xmp: "), "{}", lines[1].1);
    assert!(!h.app.tools.preset.busy && h.app.tools.preset.unsaved.is_empty());
    h.settle(100);
    assert_eq!(h.server.requests_to("/log_usage.php").len(), 1, "chỉ file đã được trừ phí mới có log sử dụng");
    assert_eq!(h.app.session.account().gold, 11);
}

#[test]
fn preset_lr_to_c1_skips_files_that_are_not_valid_utf8_without_sending_them() {
    let mut h = logged_in("preset_lr_utf8", json!({"lr_c1": 1}));
    let dir = lr_box(&mut h, &["A.xmp", "B.xmp", "C.xmp"]);
    serve_costyles(&mut h, &["A.xmp", "C.xmp"], 12);
    // File không phải UTF-8: Python báo UnicodeDecodeError cho file đó và không gửi gì lên server.
    fs::write(dir.path().join("B.xmp"), b"ab\xff\xfe").unwrap();

    run_preset(&mut h, 2);

    assert_eq!(lr_sent_names(&h), ["A.xmp", "C.xmp"]);
    let reason = "'utf-8' codec can't decode byte 0xff in position 2: invalid start byte";
    assert_eq!(
        log_of(&h.app.tools.preset.log),
        [
            (LogKind::Success, "✅ A.xmp  ->  A_Converted.costyle".to_string()),
            (LogKind::Error, fill(text("msg_c1x_read_fail"), &[("name", "B.xmp"), ("e", reason)])),
            (LogKind::Success, "✅ C.xmp  ->  C_Converted.costyle".to_string()),
        ]
    );
    // Tổng là số file nguồn trong thư mục (3), kể cả file không đọc được.
    let summary = format!("{}: 2/3\n{}", text("msg_c1x_done"), dir_text(dir.path()));
    assert_eq!(info_dialog(&h), ("dlg_success", summary));
    assert!(!dir.path().join("B_Converted.costyle").exists());
    assert_eq!(h.server.requests_to("/log_usage.php").len(), 2);
}

#[test]
fn preset_lr_to_c1_sends_nothing_when_no_file_can_be_read() {
    let mut h = logged_in("preset_lr_none_readable", json!({"lr_c1": 1}));
    let dir = lr_box(&mut h, &["A.xmp", "B.xmp"]);
    for name in ["A.xmp", "B.xmp"] {
        fs::write(dir.path().join(name), b"\xff").unwrap();
    }

    h.app.click_preset_start();
    h.pump_until("hộp thoại lỗi", |a| a.dialog.is_some());

    assert_eq!(info_dialog(&h), ("dlg_error", text("msg_c1x_nothing_readable").to_string()));
    assert_eq!(h.app.tools.preset.log.lines().len(), 2, "mỗi file một dòng báo không đọc được");
    assert!(!h.app.tools.preset.busy);
    h.settle(100);
    for path in ["/lr_xmp_to_c1.php", "/deduct_balance.php", "/log_usage.php"] {
        assert!(h.server.requests_to(path).is_empty(), "{path}");
    }
    assert_eq!(h.app.session.account().gold, 12, "số dư giữ nguyên");
}

#[test]
fn preset_lr_to_c1_keeps_a_paid_result_it_cannot_write_and_saves_it_again_without_the_server() {
    let mut h = logged_in("preset_lr_unsaved", json!({"lr_c1": 1}));
    let dir = lr_box(&mut h, &["A.xmp", "B.xmp"]);
    serve_costyles(&mut h, &["A.xmp", "B.xmp"], 12);
    // Một thư mục chiếm chỗ tên file kết quả của A nên không ghi được (khác với quyền ghi: chạy bằng root vẫn lỗi).
    let blocker = dir.path().join("A_Converted.costyle");
    fs::create_dir_all(&blocker).unwrap();

    run_preset(&mut h, 2);

    // B ghi được; A đã bị server trừ phí nên kết quả được giữ lại, và log sử dụng của cả hai vẫn được ghi.
    assert_eq!(fs::read_to_string(dir.path().join("B_Converted.costyle")).unwrap(), on_disk(&costyle_of("B.xmp")));
    assert!(blocker.is_dir());
    let lines = log_of(&h.app.tools.preset.log);
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0].0, LogKind::Error);
    let write_fail = fill(text("msg_c1x_write_fail"), &[("name", "A.xmp"), ("e", "")]);
    assert!(lines[0].1.starts_with(&write_fail), "{}", lines[0].1);
    assert_eq!(lines[1], (LogKind::Success, "✅ B.xmp  ->  B_Converted.costyle".to_string()));
    let summary = format!("{}: 1/2\n{}\n\n⚠ {}", text("msg_c1x_done"), dir_text(dir.path()), text("msg_lr_unsaved"));
    assert_eq!(info_dialog(&h), ("dlg_success", summary));
    assert_eq!(h.app.session.account().gold, 10, "phí của cả hai file đã bị trừ");
    assert_eq!(h.server.requests_to("/log_usage.php").len(), 2);
    {
        let unsaved = &h.app.tools.preset.unsaved;
        assert_eq!(unsaved.len(), 1);
        assert_eq!(unsaved[0].folder, dir.path());
        assert_eq!(unsaved[0].name, "A_Converted.costyle");
        assert_eq!(unsaved[0].content, costyle_of("A.xmp"));
        assert!(unsaved[0].backup_dir.starts_with(dir.path()));
    }

    // Trang báo kết quả chưa được lưu và có nút lưu lại.
    h.app.page = Page::Preset;
    let shown = h.render(3);
    assert_has(&shown, text("msg_lr_unsaved"), "thông báo chưa lưu");
    assert_has(&shown, text("btn_lr_save_again"), "nút lưu lại");

    // Lưu lại khi vẫn bị chặn: báo lỗi và vẫn giữ kết quả.
    h.app.dialog = None;
    h.app.click_preset_save_again();
    let (title, body) = info_dialog(&h);
    assert_eq!(title, "dlg_error");
    assert!(body.starts_with("A_Converted.costyle: "), "{body}");
    assert_eq!(h.app.tools.preset.unsaved.len(), 1);

    // Hết bị chặn: ghi file mà không gọi server lần nào nữa.
    h.app.dialog = None;
    fs::remove_dir_all(&blocker).unwrap();
    h.app.click_preset_save_again();
    assert_eq!(fs::read_to_string(&blocker).unwrap(), on_disk(&costyle_of("A.xmp")));
    assert!(h.app.tools.preset.unsaved.is_empty());
    let saved = fill(text("msg_preset_saved_again"), &[("n", "1")]);
    assert_eq!(info_dialog(&h), ("dlg_success", format!("{saved}\n{}", dir_text(dir.path()))));
    let shown = h.render(3);
    assert_lacks(&shown, text("msg_lr_unsaved"), "thông báo chưa lưu sau khi đã lưu");
    h.settle(100);
    assert_eq!(lr_sent_names(&h), ["A.xmp", "B.xmp"]);
    assert_eq!(h.server.requests_to("/log_usage.php").len(), 2);

    // Không còn gì để lưu: nút lưu lại không làm gì.
    h.app.dialog = None;
    h.app.click_preset_save_again();
    assert_eq!(h.app.dialog, None);
}

#[test]
fn preset_lr_to_c1_empty_result_is_an_error_line_but_the_server_charge_is_still_recorded() {
    let mut h = logged_in("preset_lr_empty", json!({"lr_c1": 1}));
    let dir = lr_box(&mut h, &["A.xmp", "B.xmp"]);
    let missing_content =
        json!({"status": "success", "new_gold": 10, "new_coin": 3, "gold_deducted": 1, "coin_deducted": 0});
    h.set_script(|s| {
        s.lr_by_file.insert("A.xmp".to_string(), ok_lr("", 11, 1));
        s.lr_by_file.insert("B.xmp".to_string(), missing_content.to_string());
    });

    run_preset(&mut h, 2);

    // Python ghi ra file rỗng; bản này báo lỗi từng file và không ghi file nào. Phí thì server đã trừ nên số dư và log
    // sử dụng vẫn được ghi.
    let empty = text("msg_conv_empty_result");
    assert_eq!(
        log_of(&h.app.tools.preset.log),
        [(LogKind::Error, format!("❌ A.xmp: {empty}")), (LogKind::Error, format!("❌ B.xmp: {empty}"))]
    );
    let summary = format!("{}: 0/2\n{}", text("msg_c1x_done"), dir_text(dir.path()));
    assert_eq!(info_dialog(&h), ("dlg_success", summary));
    assert!(h.app.tools.preset.unsaved.is_empty());
    assert!(!dir_listing(dir.path()).iter().any(|name| name.ends_with(".costyle")));
    assert_eq!(h.app.session.account().gold, 10);
    let usage = h.server.requests_to("/log_usage.php");
    assert_eq!(usage.len(), 2);
    assert_eq!(field(&usage[1], "gold_deducted"), "1");
}

#[test]
fn preset_start_validates_the_folder_and_the_files_before_anything_else() {
    let mut h = logged_in("preset_checks", json!({"lr_c1": 1, "c1_xmp": 2}));
    let warning = |key: &'static str| ("dlg_warning", text(key).to_string());
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("Look.xmp");
    write(&file, "x");
    let empty = root.path().join("empty");
    fs::create_dir_all(&empty).unwrap();
    write(&empty.join("ghi_chu.txt"), "x");

    for mode in PresetMode::ALL {
        h.app.tools.preset.select_mode(mode);
        // Thư mục nguồn không có thật, trống, chỉ có khoảng trắng hay là một file.
        for folder in [dir_text(&root.path().join("none")), String::new(), "   ".to_string(), dir_text(&file)] {
            h.app.dialog = None;
            h.app.tools.preset.folder = folder;
            h.app.click_preset_start();
            assert_eq!(info_dialog(&h), warning("msg_preset_invalid_folder"), "{mode:?}");
            assert!(!h.app.tools.preset.busy, "{mode:?}");
        }
        // Thư mục có thật nhưng không có file nguồn nào (file khác đuôi không tính).
        h.app.dialog = None;
        h.app.tools.preset.folder = dir_text(&empty);
        h.app.click_preset_start();
        assert_eq!(info_dialog(&h), warning("msg_c1x_no_cos"), "{mode:?}");
        assert!(!h.app.tools.preset.busy, "{mode:?}");
    }

    h.settle(100);
    assert!(h.picks.lock().unwrap().folder_calls.is_empty(), "tab Preset không bao giờ hỏi thư mục xuất");
    for path in ["/lr_xmp_to_c1.php", "/c1_to_xmp.php", "/deduct_balance.php", "/log_usage.php"] {
        assert!(h.server.requests_to(path).is_empty(), "{path}");
    }
}

// ----- C1 → XMP Mix --------------------------------------------------------------------------------------------------

/// File XMP mẫu của Lightroom (LF; ghi ra đĩa với CRLF). Có đủ các thuộc tính mà bản chạy ở máy cần ghi vào; thêm một
/// thuộc tính lạ (`crs:Name`) để thấy các byte còn lại của mẫu được giữ nguyên.
const TEMPLATE: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about=""
    xmlns:tiff="http://ns.adobe.com/tiff/1.0/"
    xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"
   tiff:Orientation="1"
   crs:Temperature="5500"
   crs:Tint="+0"
   crs:Exposure2012="+0.50"
   crs:Shadows2012="+10"
   crs:Saturation="-5"
   crs:Name="Mẫu">
  </rdf:Description>
 </rdf:RDF>
</x:xmpmeta>
"#;

/// `root/src` là thư mục nguồn, `root/out` là thư mục xuất của tab C1 → XMP Mix, `root/mau.xmp` là file XMP mẫu. Tab
/// Preset chỉ dùng thư mục nguồn.
struct C1xBox {
    root: tempfile::TempDir,
}

impl C1xBox {
    fn src(&self) -> PathBuf {
        self.root.path().join("src")
    }
    fn out(&self) -> PathBuf {
        self.root.path().join("out")
    }
    fn template(&self) -> PathBuf {
        self.root.path().join("mau.xmp")
    }
}

/// Nội dung (LF) của file nguồn `name` trong các test. Chữ cái đầu của tên quyết định Exposure đang áp dụng (A: -0.3,
/// B: 0.4, còn lại 1.0) để mỗi file ra một kết quả riêng; file `D*` là file hỏng.
///
/// - `.cos`: `AL` ghi đè Exposure; Brightness, Saturation, ShadowRecovery, Rotation (90°) và WhiteBalance chỉ có ở `DL`.
///   File hỏng không phải XML.
/// - `.xmp` (chế độ LR → LR): chính `TEMPLATE`. File hỏng thiếu thuộc tính bắt buộc `crs:Saturation`.
fn source_lf(mode: C1Mode, name: &str) -> String {
    let first = name.as_bytes()[0];
    if mode == C1Mode::LrToLr {
        return match first {
            b'D' => TEMPLATE.replace("   crs:Saturation=\"-5\"\n", ""),
            b'A' => TEMPLATE.replace("+0.50", "-0.30"),
            b'B' => TEMPLATE.replace("+0.50", "+0.40"),
            _ => TEMPLATE.replace("+0.50", "+1.00"),
        };
    }
    let exposure = match first {
        b'D' => return "không phải XML\n".to_string(),
        b'A' => "-0.3",
        b'B' => "0.4",
        _ => "1.0",
    };
    format!(
        r#"<?xml version="1.0"?>
<IMG>
	<VAR Engine="1300">
		<DL>
			<E K="Brightness" V="0" />
			<E K="Exposure" V="0.2" />
			<E K="Rotation" V="90" />
			<E K="Saturation" V="5" />
			<E K="ShadowRecovery" V="15" />
			<E K="WhiteBalance" V="2;1;1.5" />
		</DL>
		<AL>
			<E K="Exposure" V="{exposure}" />
		</AL>
	</VAR>
</IMG>
"#
    )
}

/// Nội dung file nguồn trên đĩa (CRLF, như file tạo trên Windows).
fn source_on_disk(mode: C1Mode, name: &str) -> String {
    source_lf(mode, name).replace('\n', "\r\n")
}

/// Dựng `root/src` có các file `names` của `mode` (cộng một file của kiểu khác, phải bị bỏ qua), thư mục xuất `root/out`
/// và file XMP mẫu `root/mau.xmp`.
fn make_box(mode: C1Mode, names: &[&str]) -> C1xBox {
    let b = C1xBox { root: tempfile::tempdir().unwrap() };
    fs::create_dir_all(b.src()).unwrap();
    fs::create_dir_all(b.out()).unwrap();
    for name in names {
        fs::write(b.src().join(name), source_on_disk(mode, name)).unwrap();
    }
    let other = if mode == C1Mode::LrToLr { "Z.cos" } else { "Z.xmp" };
    write(&b.src().join(other), "bỏ qua");
    fs::write(b.template(), TEMPLATE.replace('\n', "\r\n")).unwrap();
    b
}

/// Dựng thư mục nguồn có các file `.cos` `names` cho tab C1 → XMP Mix và điền thư mục nguồn lẫn file mẫu vào biểu mẫu.
/// Giữ nguyên các ô tick/bù trừ mặc định.
fn c1x_box(h: &mut Harness, names: &[&str]) -> C1xBox {
    let b = make_box(C1Mode::C1ToLr, names);
    let c1x = &mut h.app.tools.c1x;
    c1x.folder = dir_text(&b.src());
    c1x.template = dir_text(&b.template());
    b
}

/// Các giá trị bù trừ dễ nhận ra: dạng chữ của ô nhập và dạng số tương ứng.
fn offset_values() -> (C1OffsetText, C1Offsets) {
    let text = C1OffsetText {
        exposure: "0.3".into(),
        brightness: "-4".into(),
        temp: "50".into(),
        tint: "-2".into(),
        shadows: "5".into(),
        saturation: "0".into(),
    };
    (text, C1Offsets { exposure: 0.3, brightness: -4, temp: 50, tint: -2, shadows: 5, saturation: 0 })
}

/// Đặt các ô bù trừ của tab C1 → XMP Mix về `offset_values`.
fn set_offsets(h: &mut Harness) -> C1Offsets {
    let (text, values) = offset_values();
    h.app.tools.c1x.offsets = text;
    values
}

/// Đặt các ô tick của chế độ C1 → LR: Exposure và Shadows bật, Brightness và Saturation tắt; White Balance và Rotation
/// do từng test chọn.
fn set_checks(h: &mut Harness, wb: bool, rotation: bool) -> C1Checks {
    let checks = C1Checks { exposure: true, brightness: false, wb, shadows: true, saturation: false, rotation };
    h.app.tools.c1x.checks = checks;
    checks
}

/// XMP mong đợi khi chạy C1 → LR với `set_offsets` và `set_checks(.., rotation: true)` (không White Balance): Exposure là
/// `exposure`, Shadows = 15 + 5, Rotation 90° → Orientation 6. Mọi byte còn lại của mẫu giữ nguyên.
fn lr_from_cos(exposure: &str) -> String {
    TEMPLATE
        .replace(r#"crs:Exposure2012="+0.50""#, &format!(r#"crs:Exposure2012="{exposure}""#))
        .replace(r#"crs:Shadows2012="+10""#, r#"crs:Shadows2012="+20""#)
        .replace(r#"tiff:Orientation="1""#, r#"tiff:Orientation="6""#)
}

/// Như `lr_from_cos` nhưng có tick White Balance: Temperature/Tint là của server (đã gồm bù trừ nên được ghi nguyên).
fn lr_with_server_wb(exposure: &str, temperature: &str, tint: &str) -> String {
    lr_from_cos(exposure)
        .replace(r#"crs:Temperature="5500""#, &format!(r#"crs:Temperature="{temperature}""#))
        .replace(r#"crs:Tint="+0""#, &format!(r#"crs:Tint="{tint}""#))
}

/// XMP mà server giả trả về: chỉ Temperature và Tint có nghĩa, các thông số khác cố tình sai để chứng minh bị bỏ qua.
fn server_xmp(temperature: &str, tint: &str) -> String {
    TEMPLATE
        .replace(r#"crs:Temperature="5500""#, &format!(r#"crs:Temperature="{temperature}""#))
        .replace(r#"crs:Tint="+0""#, &format!(r#"crs:Tint="{tint}""#))
        .replace(r#"crs:Exposure2012="+0.50""#, r#"crs:Exposure2012="+4.00""#)
        .replace(r#"crs:Shadows2012="+10""#, r#"crs:Shadows2012="-80""#)
        .replace(r#"tiff:Orientation="1""#, r#"tiff:Orientation="3""#)
}

/// Nội dung mong đợi (CRLF) của file nguồn `name` sau khi chạy một chế độ ghi đè tại chỗ với `set_offsets` và ô tick mặc
/// định của chế độ: đúng các giá trị được chọn đổi, mọi byte khác giữ nguyên.
fn edited_in_place(mode: C1Mode, name: &str) -> String {
    let is_a = name.starts_with('A');
    let swaps: Vec<(&str, &str)> = match mode {
        // `.cos`: Exposure ở `AL` cộng 0.3; Brightness ở `DL` 0 - 4; ShadowRecovery ở `DL` 15 + 5. Saturation + 0 không đổi.
        C1Mode::C1ToC1 => vec![
            if is_a {
                (r#"K="Exposure" V="-0.3""#, r#"K="Exposure" V="0""#)
            } else {
                (r#"K="Exposure" V="0.4""#, r#"K="Exposure" V="0.7""#)
            },
            (r#"K="Brightness" V="0""#, r#"K="Brightness" V="-4""#),
            (r#"K="ShadowRecovery" V="15""#, r#"K="ShadowRecovery" V="20""#),
        ],
        // `.xmp`: Brightness bị khoá; White Balance cộng thẳng (5500 + 50, 0 - 2).
        C1Mode::LrToLr => vec![
            if is_a {
                (r#"crs:Exposure2012="-0.30""#, r#"crs:Exposure2012="0.00""#)
            } else {
                (r#"crs:Exposure2012="+0.40""#, r#"crs:Exposure2012="+0.70""#)
            },
            (r#"crs:Shadows2012="+10""#, r#"crs:Shadows2012="+15""#),
            (r#"crs:Temperature="5500""#, r#"crs:Temperature="5550""#),
            (r#"crs:Tint="+0""#, r#"crs:Tint="-2""#),
        ],
        C1Mode::C1ToLr => unreachable!("chế độ này không sửa tại chỗ"),
    };
    swaps.iter().fold(source_on_disk(mode, name), |text, &(from, to)| {
        assert!(text.contains(from), "{from:?} không có trong file gốc của {name}");
        text.replace(from, to)
    })
}

/// Phần đầu của câu báo "không phải XML" (phần sau là lời của bộ đọc XML).
fn xml_error_prefix() -> String {
    fill(text("msg_c1x_err_xml"), &[("e", "")])
}

/// Request `c1_to_xmp.php` duy nhất của lần chạy: trả về `batch_json` nguyên văn và dạng đã giải mã.
fn sent_batch(h: &Harness) -> (String, Value) {
    let reqs = h.server.requests_to("/c1_to_xmp.php");
    assert_eq!(reqs.len(), 1, "một request cho cả lô");
    assert_eq!(reqs[0].header("authorization"), Some("Bearer jwt.new"));
    assert!(!reqs[0].body.contains('&'), "chỉ có đúng một trường batch_json: {}", reqs[0].body);
    let raw = field(&reqs[0], "batch_json");
    let parsed = serde_json::from_str(&raw).unwrap();
    (raw, parsed)
}

fn sent_names(batch: &Value) -> Vec<&str> {
    batch["items"].as_array().unwrap().iter().map(|item| item["filename"].as_str().unwrap()).collect()
}

/// Các file `.cos` mà server phải nhận được: nội dung đã đổi xuống dòng về `\n`.
fn batch_items(names: &[&str]) -> Vec<BatchItem> {
    names
        .iter()
        .map(|name| BatchItem { filename: name.to_string(), cos_data: source_lf(C1Mode::C1ToLr, name) })
        .collect()
}

/// Thư mục sao lưu `backup_<ngày>_<giờ>` mà một lần chạy tạo trong `dir`.
fn backup_dirs(dir: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_dir() && path.file_name().unwrap().to_string_lossy().starts_with("backup_"))
        .collect();
    found.sort();
    found
}

/// Bấm BẮT ĐẦU rồi chờ hộp thoại tổng kết và log sử dụng của lần chạy.
fn run_c1x(h: &mut Harness) {
    h.app.click_c1x_start();
    assert!(h.app.tools.c1x.busy, "nút phải bị khoá ngay khi bấm");
    h.pump_until("hộp thoại tổng kết", |a| a.dialog.is_some());
    h.pump_until_requests("log_usage", |r| r.iter().any(|x| x.path == "/log_usage.php"));
}

/// Log sử dụng duy nhất của lần chạy, và kiểm tra nó được ghi SAU `before` (request trừ phí hoặc chuyển đổi).
fn only_usage_after(h: &Harness, before: &str) -> Recorded {
    let order = paths(&h.server.requests());
    let first = order.iter().position(|p| p == before).unwrap_or_else(|| panic!("không có {before}: {order:?}"));
    let usage_at = order.iter().position(|p| p == "POST /log_usage.php").unwrap();
    assert!(first < usage_at, "thứ tự request: {order:?}");
    let usage = h.server.requests_to("/log_usage.php");
    assert_eq!(usage.len(), 1, "log sử dụng đúng MỘT lần cho cả lô");
    assert_eq!(usage[0].header("authorization"), Some("Bearer jwt.new"));
    assert_eq!(field(&usage[0], "tool_name"), "C1 to XMP");
    usage[0].clone()
}

/// Request `deduct_balance.php` duy nhất của lần chạy: gửi bằng token đăng nhập và khoá giá `c1_xmp`.
fn only_deduction(h: &Harness) {
    let deducts = h.server.requests_to("/deduct_balance.php");
    assert_eq!(deducts.len(), 1, "trừ phí đúng MỘT lần cho cả lô");
    assert_eq!(deducts[0].header("authorization"), Some("Bearer jwt.new"));
    assert_eq!(field(&deducts[0], "tool_key"), "c1_xmp");
}

#[test]
fn c1x_c1_to_lr_without_white_balance_runs_on_this_machine_and_charges_through_deduct_balance() {
    let mut h = logged_in("c1x_lr_local", json!({"c1_xmp": 3}));
    let names = ["B.ARW.cos", "A_ARW.cos", "C.COS", "D.cos"];
    let b = c1x_box(&mut h, &names);
    set_offsets(&mut h);
    set_checks(&mut h, false, true);
    h.picks.lock().unwrap().folders.push_back(Some(b.out()));
    h.set_script(|s| s.deduct = ok_deduct(9, 3, 3, 0));

    run_c1x(&mut h);

    // Hộp chọn thư mục xuất mở với đúng tiêu đề; không tick White Balance thì không cần server tính gì.
    assert_eq!(h.picks.lock().unwrap().folder_calls, [(text("msg_c1x_choose_output").to_string(), String::new())]);
    assert!(h.server.requests_to("/c1_to_xmp.php").is_empty());

    // Mỗi file thành công thành một file `.xmp` đặt tên theo RAW (bỏ `_ARW`, `.ARW`, `.COS`); mọi byte của mẫu giữ nguyên
    // trừ các thuộc tính được đồng bộ. File hỏng không để lại gì, file nguồn không bị đụng tới.
    assert_eq!(fs::read_to_string(b.out().join("A.xmp")).unwrap(), on_disk(&lr_from_cos("0.00")));
    assert_eq!(fs::read_to_string(b.out().join("B.xmp")).unwrap(), on_disk(&lr_from_cos("+0.70")));
    assert_eq!(fs::read_to_string(b.out().join("C.xmp")).unwrap(), on_disk(&lr_from_cos("+1.30")));
    assert_eq!(fs::read_dir(b.out()).unwrap().count(), 3);
    for name in names {
        assert_eq!(fs::read_to_string(b.src().join(name)).unwrap(), source_on_disk(C1Mode::C1ToLr, name));
    }
    let lines = log_of(&h.app.tools.c1x.log);
    assert_eq!(lines.len(), 4);
    assert_eq!(lines[0], (LogKind::Success, "✅ A_ARW.cos  ->  A.xmp".to_string()));
    assert_eq!(lines[1], (LogKind::Success, "✅ B.ARW.cos  ->  B.xmp".to_string()));
    assert_eq!(lines[2], (LogKind::Success, "✅ C.COS  ->  C.xmp".to_string()));
    assert_eq!(lines[3].0, LogKind::Error);
    assert!(lines[3].1.starts_with(&format!("❌ D.cos: {}", xml_error_prefix())), "{}", lines[3].1);
    let summary = format!("{}: 3/4\n{}", text("msg_c1x_done"), dir_text(&b.out()));
    assert_eq!(info_dialog(&h), ("dlg_success", summary));
    assert!(!h.app.tools.c1x.busy && h.app.tools.c1x.sending.is_none());

    // Phí tính MỘT lần cho cả lô qua deduct_balance.php (khoá c1_xmp); số dư mới lấy từ phản hồi của nó.
    only_deduction(&h);
    let account = h.app.session.account();
    assert_eq!((account.gold, account.coin), (9, 3));
    let usage = only_usage_after(&h, "POST /deduct_balance.php");
    assert_eq!(field(&usage, "details"), r#"{"mode": "c1_to_lr", "file_count": 4, "success_count": 3}"#);
    assert_eq!(field(&usage, "gold_deducted"), "3");
    assert_eq!(field(&usage, "coin_deducted"), "0");
}

#[test]
fn c1x_c1_to_lr_with_white_balance_sends_one_batch_and_takes_only_temperature_and_tint_from_the_server() {
    let mut h = logged_in("c1x_lr_wb", json!({"c1_xmp": 3}));
    let names = ["A_ARW.cos", "B.ARW.cos", "C.COS", "D.cos"];
    let b = c1x_box(&mut h, &["B.ARW.cos", "A_ARW.cos", "C.COS", "D.cos"]);
    let offsets = set_offsets(&mut h);
    let checks = set_checks(&mut h, true, true);
    h.picks.lock().unwrap().folders.push_back(Some(b.out()));
    let results = json!([
        {"filename": "A_ARW.cos", "status": "success", "xmp_content": server_xmp("4321", "-9")},
        {"filename": "B.ARW.cos", "status": "success", "xmp_content": server_xmp("6000", "+7")},
        {"filename": "C.COS", "status": "error", "message": "File hỏng"},
        // Server nói ổn nhưng `.cos` ở máy không phải XML: không tạo file.
        {"filename": "D.cos", "status": "success", "xmp_content": server_xmp("5000", "+1")},
    ]);
    h.set_script(|s| s.c1x_convert = ok_batch(results, 9, 3));

    run_c1x(&mut h);

    // Hộp chọn thư mục xuất mở với đúng tiêu đề rồi mới tới server.
    assert_eq!(h.picks.lock().unwrap().folder_calls, [(text("msg_c1x_choose_output").to_string(), String::new())]);

    // Giao thức với server: một request cho cả lô, đúng các khoá của bản cũ (Rotation không bao giờ lên server), file sắp
    // theo mã ký tự, nhưng chỉ mang phần server cần để tính White Balance (xem `wbquery`): mục WhiteBalance của từng
    // `.cos`, XMP mẫu rút gọn, chỉ bật ô White Balance.
    let (raw, sent) = sent_batch(&h);
    let items = batch_items(&names);
    assert_eq!(raw, wbquery::request_json(&offsets, &items, TEMPLATE, wbquery::MAX_BODY_BYTES).unwrap());
    let mut keys: Vec<&str> = sent.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "bri_offset",
            "exp_offset",
            "items",
            "mode",
            "opt_brightness",
            "opt_exposure",
            "opt_saturation",
            "opt_shadows",
            "opt_wb",
            "sat_offset",
            "sha_offset",
            "temp_offset",
            "tint_offset",
            "xmp_template"
        ]
    );
    assert_eq!(sent_names(&sent), names);
    let wb_only = r#"<IMG><VAR><DL><E K="WhiteBalance" V="2;1;1.5"/></DL></VAR></IMG>"#;
    for index in 0..3 {
        assert_eq!(sent["items"][index]["cos_data"], wb_only, "{}", names[index]);
    }
    assert_eq!(
        sent["items"][3]["cos_data"],
        source_lf(C1Mode::C1ToLr, "D.cos"),
        "file mà máy không đọc được như XML được gửi nguyên văn để server xử lý như trước"
    );
    assert_eq!(sent["mode"], "c1_to_lr");
    let slim_template = wbquery::slim_template(TEMPLATE).unwrap();
    assert_eq!(sent["xmp_template"], slim_template);
    assert!(slim_template.contains(r#"crs:Temperature="5500""#) && !slim_template.contains("Exposure2012"));
    // Chỉ ô White Balance được bật và chỉ bù trừ Temp/Tint có nghĩa; mọi ô khác trung tính, dù người dùng đã tick/nhập.
    let flags =
        ["opt_exposure", "opt_brightness", "opt_wb", "opt_shadows", "opt_saturation"].map(|key| sent[key].clone());
    assert_eq!(flags, [false, false, true, false, false].map(Value::from));
    let numbers = ["exp_offset", "bri_offset", "temp_offset", "tint_offset", "sha_offset", "sat_offset"]
        .map(|key| sent[key].clone());
    assert_eq!(numbers, [Value::from(0.0), 0.into(), 50.into(), (-2).into(), 0.into(), 0.into()]);
    let full = convert_core::batch_json(C1Mode::C1ToLr, &checks, &offsets, &items, Some(TEMPLATE));
    assert!(raw.len() < full.len() / 2, "yêu cầu rút gọn ({}) phải nhỏ hơn hẳn bản đầy đủ ({})", raw.len(), full.len());

    // Temperature/Tint lấy của server; Exposure, Shadows và Rotation tính ở máy từ `.cos` (không lấy của server).
    assert_eq!(fs::read_to_string(b.out().join("A.xmp")).unwrap(), on_disk(&lr_with_server_wb("0.00", "4321", "-9")));
    assert_eq!(fs::read_to_string(b.out().join("B.xmp")).unwrap(), on_disk(&lr_with_server_wb("+0.70", "6000", "+7")));
    assert_eq!(fs::read_dir(b.out()).unwrap().count(), 2);
    let lines = log_of(&h.app.tools.c1x.log);
    assert_eq!(lines.len(), 4);
    assert_eq!(lines[0], (LogKind::Success, "✅ A_ARW.cos  ->  A.xmp".to_string()));
    assert_eq!(lines[1], (LogKind::Success, "✅ B.ARW.cos  ->  B.xmp".to_string()));
    assert_eq!(lines[2], (LogKind::Error, "❌ C.COS: File hỏng".to_string()));
    assert_eq!(lines[3].0, LogKind::Error);
    assert!(lines[3].1.starts_with(&format!("❌ D.cos: {}", xml_error_prefix())), "{}", lines[3].1);
    let summary = format!("{}: 2/4\n{}", text("msg_c1x_done"), dir_text(&b.out()));
    assert_eq!(info_dialog(&h), ("dlg_success", summary));
    assert!(!h.app.tools.c1x.busy && h.app.tools.c1x.sending.is_none());

    // Phí do server trừ ngay trong request chuyển đổi: không có deduct_balance.php, dù bảng giá c1_xmp = 3.
    assert!(h.server.requests_to("/deduct_balance.php").is_empty());
    let account = h.app.session.account();
    assert_eq!((account.gold, account.coin), (9, 3));

    // Log sử dụng ghi đúng MỘT lần cho cả lô, sau request chuyển đổi.
    let usage = only_usage_after(&h, "POST /c1_to_xmp.php");
    assert_eq!(field(&usage, "details"), r#"{"mode": "c1_to_lr", "file_count": 4, "success_count": 2}"#);
    assert_eq!(field(&usage, "gold_deducted"), "3");
    assert_eq!(field(&usage, "coin_deducted"), "0");
}

#[test]
fn c1x_c1_to_lr_backs_up_an_xmp_that_already_exists_before_overwriting_it() {
    let mut h = logged_in("c1x_lr_backup", json!({"c1_xmp": 2}));
    let b = c1x_box(&mut h, &["A_ARW.cos", "B_ARW.cos"]);
    set_offsets(&mut h);
    set_checks(&mut h, false, true);
    // `A.xmp` đã có sẵn trong thư mục xuất (bản người dùng đã chỉnh tay); `B.xmp` thì chưa.
    let mine = "<x:xmpmeta>bản của người dùng</x:xmpmeta>\r\n";
    fs::write(b.out().join("A.xmp"), mine).unwrap();
    h.picks.lock().unwrap().folders.push_back(Some(b.out()));

    run_c1x(&mut h);

    // Bản cũ được sao lưu nguyên byte vào thư mục con kèm thời gian rồi mới bị ghi đè; `B.xmp` mới nên không có bản sao lưu.
    let backups = backup_dirs(&b.out());
    assert_eq!(backups.len(), 1);
    assert_eq!(fs::read_to_string(backups[0].join("A.xmp")).unwrap(), mine);
    assert_eq!(fs::read_dir(&backups[0]).unwrap().count(), 1);
    assert_eq!(fs::read_to_string(b.out().join("A.xmp")).unwrap(), on_disk(&lr_from_cos("0.00")));
    assert_eq!(fs::read_to_string(b.out().join("B.xmp")).unwrap(), on_disk(&lr_from_cos("+0.70")));
    assert_eq!(
        log_of(&h.app.tools.c1x.log),
        [
            (LogKind::Success, fill(text("msg_c1x_item_converted_backup"), &[("src", "A_ARW.cos"), ("dst", "A.xmp")])),
            (LogKind::Success, "✅ B_ARW.cos  ->  B.xmp".to_string()),
        ]
    );
    let summary = format!(
        "{}: 2/2\n{}\n{}:\n{}",
        text("msg_c1x_done"),
        dir_text(&b.out()),
        text("msg_c1x_backup_note"),
        dir_text(&backups[0])
    );
    assert_eq!(info_dialog(&h), ("dlg_success", summary));
}

#[test]
fn c1x_local_run_stops_when_the_payment_is_rejected_and_touches_no_file() {
    // Không tick White Balance thì tab C1 → XMP Mix cũng chạy ở máy và trừ phí qua deduct_balance.php.
    let mut h = logged_in("c1x_rejected", json!({"c1_xmp": 2}));
    let b = c1x_box(&mut h, &["A.cos"]);
    set_offsets(&mut h);
    set_checks(&mut h, false, true);
    h.picks.lock().unwrap().folders.push_back(Some(b.out()));
    h.set_script(|s| s.deduct = json!({"status": "error", "message": "Không đủ số dư"}).to_string());

    h.app.click_c1x_start();
    h.pump_until("hộp thoại lỗi", |a| a.dialog.is_some());
    h.pump_until("nút mở lại", |a| !a.tools.c1x.busy);
    h.settle(100);

    assert_eq!(info_dialog(&h), ("title_payment_failed", "Không đủ số dư".to_string()));
    assert_eq!(fs::read_to_string(b.src().join("A.cos")).unwrap(), source_on_disk(C1Mode::C1ToLr, "A.cos"));
    assert!(
        backup_dirs(&b.src()).is_empty() && backup_dirs(&b.out()).is_empty(),
        "chưa trừ được phí thì không sao lưu"
    );
    assert_eq!(fs::read_dir(b.out()).unwrap().count(), 0, "không tạo file nào");
    assert!(h.app.tools.c1x.log.is_empty());
    assert!(h.server.requests_to("/log_usage.php").is_empty(), "thất bại thì không ghi log sử dụng");
    assert!(h.server.requests_to("/c1_to_xmp.php").is_empty());
    assert_eq!(h.app.session.account().gold, 12, "số dư giữ nguyên");
}

#[test]
fn c1x_start_validates_paths_and_files_before_anything_else() {
    let mut h = logged_in("c1x_checks", json!({"c1_xmp": 2}));
    let b = c1x_box(&mut h, &["A.cos"]);
    let warning = |key: &'static str| ("dlg_warning", text(key).to_string());

    // Thư mục nguồn không có thật, trống hay chỉ có khoảng trắng.
    for folder in [dir_text(&b.root.path().join("none")), String::new(), "   ".to_string()] {
        h.app.dialog = None;
        h.app.tools.c1x.folder = folder;
        h.app.click_c1x_start();
        assert_eq!(info_dialog(&h), warning("msg_c1x_invalid_paths"));
        assert!(!h.app.tools.c1x.busy);
    }

    // Chế độ C1 → LR cần file mẫu có thật.
    h.app.dialog = None;
    h.app.tools.c1x.folder = dir_text(&b.src());
    h.app.tools.c1x.template = dir_text(&b.root.path().join("khong_co.xmp"));
    h.app.click_c1x_start();
    assert_eq!(info_dialog(&h), warning("msg_c1x_invalid_paths"));

    // Thư mục có thật nhưng không có file nguồn nào (file khác đuôi không tính).
    h.app.dialog = None;
    let empty = b.root.path().join("empty");
    fs::create_dir_all(&empty).unwrap();
    write(&empty.join("ghi_chu.txt"), "x");
    h.app.tools.c1x.folder = dir_text(&empty);
    h.app.tools.c1x.template = dir_text(&b.template());
    h.app.click_c1x_start();
    assert_eq!(info_dialog(&h), warning("msg_c1x_no_cos"));

    // Thư mục chỉ có file Lightroom (`.xmp`, `.lrtemplate`): tab này chỉ nhận file `.cos`.
    h.app.dialog = None;
    let lr_only = b.root.path().join("lr_only");
    fs::create_dir_all(&lr_only).unwrap();
    write(&lr_only.join("A.xmp"), "x");
    write(&lr_only.join("B.lrtemplate"), "x");
    h.app.tools.c1x.folder = dir_text(&lr_only);
    h.app.click_c1x_start();
    assert_eq!(info_dialog(&h), warning("msg_c1x_no_cos"));
    assert!(!h.app.tools.c1x.busy);

    h.settle(100);
    assert!(h.picks.lock().unwrap().folder_calls.is_empty());
    assert!(h.server.requests_to("/c1_to_xmp.php").is_empty());
    assert!(h.server.requests_to("/deduct_balance.php").is_empty());
    assert!(h.server.requests_to("/log_usage.php").is_empty());
}

#[test]
fn c1x_stops_quietly_or_with_an_error_before_anything_is_charged_when_the_form_cannot_be_used() {
    let mut h = logged_in("c1x_pre", json!({"c1_xmp": 2}));
    let b = c1x_box(&mut h, &["A.cos"]);

    // Huỷ hộp chọn thư mục xuất: dừng im lặng.
    h.app.click_c1x_start();
    assert!(!h.app.tools.c1x.busy && h.app.dialog.is_none());
    assert_eq!(h.picks.lock().unwrap().folder_calls.len(), 1);

    // File mẫu không phải UTF-8: lỗi của Python, đọc sau khi đã chọn thư mục xuất.
    fs::write(b.template(), b"<x>\xff").unwrap();
    h.picks.lock().unwrap().folders.push_back(Some(b.out()));
    h.app.click_c1x_start();
    assert_eq!(
        info_dialog(&h),
        ("dlg_error", "'utf-8' codec can't decode byte 0xff in position 3: invalid start byte".to_string())
    );
    assert!(!h.app.tools.c1x.busy);
    assert_eq!(h.picks.lock().unwrap().folder_calls.len(), 2);

    // Ô bù trừ nhập sai: cảnh báo ngay, trước cả hộp chọn thư mục và không tính phí.
    h.app.dialog = None;
    fs::write(b.template(), TEMPLATE).unwrap();
    h.app.tools.c1x.offsets.exposure = "abc".into();
    h.app.click_c1x_start();
    let field_name = text("chk_c1x_exposure").trim_end_matches(':');
    let message = fill(text("msg_c1x_bad_number"), &[("field", field_name), ("text", "abc")]);
    assert_eq!(info_dialog(&h), ("dlg_warning", message));
    assert_eq!(h.picks.lock().unwrap().folder_calls.len(), 2, "không mở hộp chọn thư mục khi số nhập sai");
    assert!(!h.app.tools.c1x.busy);

    h.settle(100);
    assert!(h.server.requests_to("/c1_to_xmp.php").is_empty());
    assert!(h.server.requests_to("/deduct_balance.php").is_empty());
    assert!(h.server.requests_to("/log_usage.php").is_empty());
}

#[test]
fn c1x_server_errors_are_reported_and_leave_the_disk_and_balance_alone() {
    // Mặc định tick White Balance nên C1 → LR hỏi server.
    let mut h = logged_in("c1x_err", json!({"c1_xmp": 2}));
    let b = c1x_box(&mut h, &["A.cos"]);

    // (phản hồi của server, nội dung báo lỗi)
    let cases = [
        (json!({"status": "error", "message": "Không đủ số dư"}).to_string(), "Không đủ số dư".to_string()),
        (json!({"status": "error"}).to_string(), text("msg_server_error").to_string()),
        ("[]".to_string(), "'list' object has no attribute 'get'".to_string()),
    ];
    for (reply, shown) in cases {
        h.app.dialog = None;
        h.picks.lock().unwrap().folders.push_back(Some(b.out()));
        h.set_script(|s| s.c1x_convert = reply);
        h.app.click_c1x_start();
        h.pump_until("hộp thoại lỗi", |a| a.dialog.is_some());
        assert_eq!(info_dialog(&h), ("dlg_error", shown.clone()));
        assert_eq!(
            log_of(&h.app.tools.c1x.log),
            [(LogKind::Error, fill(text("msg_c1x_batch_error"), &[("e", &shown)]))]
        );
        assert!(!h.app.tools.c1x.busy && h.app.tools.c1x.sending.is_none());
    }

    // Phản hồi không đọc được: vẫn là lỗi gửi lô, nút mở lại.
    h.app.dialog = None;
    h.picks.lock().unwrap().folders.push_back(Some(b.out()));
    h.set_script(|s| s.c1x_convert = "<html>Bad gateway</html>".into());
    h.app.click_c1x_start();
    h.pump_until("hộp thoại lỗi", |a| a.dialog.is_some());
    assert_eq!(info_dialog(&h).0, "dlg_error");
    assert!(!h.app.tools.c1x.busy);

    h.settle(100);
    assert_eq!(fs::read_dir(b.out()).unwrap().count(), 0, "không ghi gì ra thư mục xuất");
    assert!(h.server.requests_to("/log_usage.php").is_empty(), "thất bại thì không ghi log sử dụng");
    assert!(h.server.requests_to("/deduct_balance.php").is_empty());
    assert_eq!(h.app.session.account().gold, 12, "số dư giữ nguyên");
}

#[test]
fn c1x_failures_after_the_charge_keep_the_new_balance_but_log_no_usage() {
    let mut h = logged_in("c1x_after_charge", json!({"c1_xmp": 2}));
    let b = c1x_box(&mut h, &["A.cos"]);

    // `results` sai kiểu: server đã trừ phí nên số dư mới vẫn được áp; Python báo "'str' object is not iterable".
    h.picks.lock().unwrap().folders.push_back(Some(b.out()));
    let reply = json!({"status": "success", "results": "oops", "new_gold": 11, "new_coin": 3, "gold_deducted": 1, "coin_deducted": 0});
    h.set_script(|s| s.c1x_convert = reply.to_string());
    h.app.click_c1x_start();
    h.pump_until("hộp thoại lỗi", |a| a.dialog.is_some());
    assert_eq!(info_dialog(&h), ("dlg_error", "'str' object is not iterable".to_string()));
    assert_eq!(h.app.session.account().gold, 11);

    // Không tạo được thư mục xuất (nằm dưới một file thường): cũng là lỗi của cả lô sau khi đã trừ phí.
    h.app.dialog = None;
    let blocker = b.root.path().join("la_mot_file");
    write(&blocker, "x");
    h.picks.lock().unwrap().folders.push_back(Some(blocker.join("out")));
    h.set_script(|s| s.c1x_convert = ok_batch(json!([]), 10, 1));
    h.app.click_c1x_start();
    h.pump_until("hộp thoại lỗi", |a| a.dialog.is_some());
    let (title, body) = info_dialog(&h);
    assert_eq!(title, "dlg_error");
    assert!(!body.is_empty());
    assert_eq!(log_of(&h.app.tools.c1x.log), [(LogKind::Error, fill(text("msg_c1x_batch_error"), &[("e", &body)]))]);
    assert_eq!(h.app.session.account().gold, 10);
    assert!(!h.app.tools.c1x.busy);

    // Cùng lỗi đó khi chạy ở máy (không tick White Balance): phí đã trừ qua deduct_balance.php thì vẫn là lỗi của cả lô.
    h.app.dialog = None;
    set_checks(&mut h, false, false);
    h.picks.lock().unwrap().folders.push_back(Some(blocker.join("out")));
    h.set_script(|s| s.deduct = ok_deduct(9, 3, 3, 0));
    h.app.click_c1x_start();
    h.pump_until("hộp thoại lỗi", |a| a.dialog.is_some());
    let (title, body) = info_dialog(&h);
    assert_eq!(title, "dlg_error");
    assert!(!body.is_empty());
    assert_eq!(log_of(&h.app.tools.c1x.log), [(LogKind::Error, fill(text("msg_c1x_batch_error"), &[("e", &body)]))]);
    assert_eq!(h.app.session.account().gold, 9);
    assert!(!h.app.tools.c1x.busy);

    h.settle(100);
    assert!(h.server.requests_to("/log_usage.php").is_empty());
    assert_eq!(
        h.server.requests_to("/deduct_balance.php").len(),
        1,
        "chỉ lần chạy ở máy trừ phí qua deduct_balance.php"
    );
}

#[test]
fn c1x_hostile_or_unusable_server_items_never_touch_the_disk() {
    let mut h = logged_in("c1x_hostile", json!({"c1_xmp": 2}));
    let b = c1x_box(&mut h, &["A.cos", "B.cos", "C.cos", "E.cos", "F.cos"]);
    h.picks.lock().unwrap().folders.push_back(Some(b.out()));
    let no_wb = TEMPLATE.replace("   crs:Temperature=\"5500\"\n", "");
    let results = json!([
        {"filename": "../evil.xmp", "status": "success", "xmp_content": server_xmp("4000", "+1")},
        {"filename": "sub\\x.cos", "status": "success", "xmp_content": server_xmp("4000", "+1")},
        // Tên trông bình thường nhưng không có trong lô đã gửi.
        {"filename": "Khac.cos", "status": "success", "xmp_content": server_xmp("4000", "+1")},
        {"filename": "A.cos", "status": "success", "xmp_content": ""},
        {"filename": "B.cos", "status": "error"},
        {"filename": "C.cos", "status": "success", "xmp_content": no_wb},
        {"filename": "F.cos", "status": "success", "xmp_content": "không phải XML"},
        {"filename": "E.cos", "status": "success", "xmp_content": server_xmp("4000", "+1")},
    ]);
    h.set_script(|s| s.c1x_convert = ok_batch(results, 11, 1));

    run_c1x(&mut h);

    // Chỉ `E.xmp` (kết quả dùng được duy nhất) được ghi; tên có `..` không được ghi ra ngoài thư mục xuất.
    assert_eq!(fs::read_dir(b.out()).unwrap().count(), 1);
    assert!(b.out().join("E.xmp").is_file());
    assert!(!b.root.path().join("evil.xmp").exists());
    let lines = log_of(&h.app.tools.c1x.log);
    let bad_name = text("msg_c1x_bad_name");
    assert_eq!(lines.len(), 8);
    assert_eq!(lines[0], (LogKind::Error, format!("❌ ../evil.xmp: {bad_name}")));
    assert_eq!(lines[1], (LogKind::Error, format!("❌ sub\\x.cos: {bad_name}")));
    assert_eq!(lines[2], (LogKind::Error, format!("❌ Khac.cos: {bad_name}")));
    assert_eq!(lines[3], (LogKind::Error, format!("❌ A.cos: {}", text("msg_conv_empty_result"))));
    assert_eq!(lines[4], (LogKind::Error, format!("❌ B.cos: {}", text("msg_item_unknown_error"))));
    assert_eq!(lines[5], (LogKind::Error, format!("❌ C.cos: {}", text("msg_c1x_no_server_wb"))));
    assert_eq!(lines[6].0, LogKind::Error);
    assert!(lines[6].1.starts_with(&format!("❌ F.cos: {}", xml_error_prefix())), "{}", lines[6].1);
    assert_eq!(lines[7], (LogKind::Success, "✅ E.cos  ->  E.xmp".to_string()));
    // Hộp thoại vẫn là "Hoàn tất" như Python (1/5), và server đã trừ phí nên log sử dụng vẫn được ghi.
    assert_eq!(info_dialog(&h), ("dlg_success", format!("{}: 1/5\n{}", text("msg_c1x_done"), dir_text(&b.out()))));
    let usage = only_usage_after(&h, "POST /c1_to_xmp.php");
    assert_eq!(field(&usage, "details"), r#"{"mode": "c1_to_lr", "file_count": 5, "success_count": 1}"#);
}

#[test]
fn c1x_unreadable_source_files_are_skipped_and_still_count_in_the_total() {
    // Cả hai cách chạy: ở máy (không tick White Balance) và nhờ server (tick White Balance).
    for wb in [false, true] {
        let mut h = logged_in("c1x_unreadable", json!({"c1_xmp": 2}));
        let b = c1x_box(&mut h, &["A.cos", "B.cos"]);
        // Một thư mục tên `x.cos` cũng có đuôi hợp lệ nên được liệt kê, nhưng không đọc được.
        fs::create_dir_all(b.src().join("x.cos")).unwrap();
        set_checks(&mut h, wb, false);
        h.picks.lock().unwrap().folders.push_back(Some(b.out()));
        let results = json!([
            {"filename": "A.cos", "status": "success", "xmp_content": server_xmp("4000", "+1")},
            {"filename": "B.cos", "status": "success", "xmp_content": server_xmp("4000", "+1")},
        ]);
        h.set_script(|s| s.c1x_convert = ok_batch(results, 11, 1));

        run_c1x(&mut h);

        if wb {
            let (_, sent) = sent_batch(&h);
            assert_eq!(sent_names(&sent), ["A.cos", "B.cos"], "file không đọc được không được gửi");
        }
        let lines = h.app.tools.c1x.log.lines().to_vec();
        assert_eq!(lines.len(), 3, "wb={wb}");
        assert_eq!(lines[0].kind, LogKind::Error);
        assert!(lines[0].text.starts_with("❌ x.cos: Không đọc được file - "), "dòng báo lỗi đọc: {}", lines[0].text);
        assert_eq!(lines[1].text, "✅ A.cos  ->  A.xmp");
        assert_eq!(lines[2].text, "✅ B.cos  ->  B.xmp");
        // Tổng là số file nguồn trong thư mục (3), kể cả file không đọc được; log sử dụng đếm số file đã đọc được (2).
        assert_eq!(info_dialog(&h).1, format!("{}: 2/3\n{}", text("msg_c1x_done"), dir_text(&b.out())));
        let usage = &h.server.requests_to("/log_usage.php")[0];
        assert_eq!(field(usage, "details"), r#"{"mode": "c1_to_lr", "file_count": 2, "success_count": 2}"#, "wb={wb}");
    }
}

#[test]
fn c1x_nothing_readable_means_nothing_is_sent_or_charged() {
    for wb in [false, true] {
        let mut h = logged_in("c1x_none_readable", json!({"c1_xmp": 2}));
        let b = c1x_box(&mut h, &[]);
        fs::create_dir_all(b.src().join("x.cos")).unwrap();
        set_checks(&mut h, wb, false);
        h.picks.lock().unwrap().folders.push_back(Some(b.out()));

        h.app.click_c1x_start();
        h.pump_until("hộp thoại lỗi", |a| a.dialog.is_some());
        assert_eq!(info_dialog(&h), ("dlg_error", text("msg_c1x_nothing_readable").to_string()), "wb={wb}");
        assert_eq!(h.app.tools.c1x.log.lines().len(), 1, "chỉ có dòng báo không đọc được x.cos");
        assert!(!h.app.tools.c1x.busy);
        h.settle(100);
        for path in ["/c1_to_xmp.php", "/deduct_balance.php", "/log_usage.php"] {
            assert!(h.server.requests_to(path).is_empty(), "{path} (wb={wb})");
        }
    }
}

#[test]
fn c1x_a_template_that_cannot_take_white_balance_is_refused_before_anything_is_sent_or_charged() {
    let mut h = logged_in("c1x_bad_template", json!({"c1_xmp": 2}));
    let b = c1x_box(&mut h, &["A.cos", "B.cos"]);
    // Mẫu thiếu `crs:Tint`: mọi file đều lỗi ở bước ghi, nên server không được tính phí rồi mới phát hiện ra điều đó.
    fs::write(b.template(), TEMPLATE.replace("   crs:Tint=\"+0\"\n", "")).unwrap();
    h.picks.lock().unwrap().folders.push_back(Some(b.out()));

    h.app.click_c1x_start();
    h.pump_until("hộp thoại lỗi", |a| a.dialog.is_some());
    let reason = fill(text("msg_c1x_err_attr"), &[("what", "crs:Tint")]);
    let shown = fill(text("msg_c1x_bad_template"), &[("e", &reason)]);
    assert_eq!(info_dialog(&h), ("dlg_error", shown.clone()));
    assert_eq!(log_of(&h.app.tools.c1x.log), [(LogKind::Error, format!("❌ {shown}"))]);
    assert!(!h.app.tools.c1x.busy && h.app.tools.c1x.sending.is_none(), "nút mở lại, không kẹt ở 'đang gửi'");
    h.settle(100);
    for path in ["/c1_to_xmp.php", "/deduct_balance.php", "/log_usage.php"] {
        assert!(h.server.requests_to(path).is_empty(), "{path}");
    }
    assert_eq!(fs::read_dir(b.out()).unwrap().count(), 0, "không ghi gì ra thư mục xuất");
    assert_eq!(h.app.session.account().gold, 12, "số dư giữ nguyên");

    // Không tick White Balance thì mẫu này vẫn dùng được: lô chạy ở máy và không cần Temperature/Tint.
    h.app.dialog = None;
    set_checks(&mut h, false, false);
    h.picks.lock().unwrap().folders.push_back(Some(b.out()));
    h.set_script(|s| s.deduct = ok_deduct(9, 3, 3, 0));
    run_c1x(&mut h);
    assert_eq!(info_dialog(&h), ("dlg_success", format!("{}: 2/2\n{}", text("msg_c1x_done"), dir_text(&b.out()))));
    assert!(h.server.requests_to("/c1_to_xmp.php").is_empty());
}

#[test]
fn c1x_a_batch_too_large_for_one_request_is_refused_before_anything_is_sent_or_charged() {
    let mut h = logged_in("c1x_too_large", json!({"c1_xmp": 2}));
    let b = c1x_box(&mut h, &["A.cos"]);
    // File mà máy không đọc được như XML phải gửi nguyên văn cho server, nên một file cỡ này làm request vượt giới hạn
    // (PHP bỏ cả `$_POST` khi thân request vượt `post_max_size`, chuyến gửi sẽ vô ích).
    write(&b.src().join("H.cos"), &"x".repeat(wbquery::MAX_BODY_BYTES + 1024));
    h.picks.lock().unwrap().folders.push_back(Some(b.out()));

    h.app.click_c1x_start();
    h.pump_until("hộp thoại lỗi", |a| a.dialog.is_some());
    let (title, body) = info_dialog(&h);
    assert_eq!(title, "dlg_error");
    let intro = text("msg_c1x_too_large").split('{').next().unwrap();
    assert!(body.starts_with(intro) && body.contains("tối đa 7.0 MB"), "{body}");
    assert_eq!(log_of(&h.app.tools.c1x.log), [(LogKind::Error, format!("❌ {body}"))]);
    assert!(!h.app.tools.c1x.busy && h.app.tools.c1x.sending.is_none());
    h.settle(100);
    for path in ["/c1_to_xmp.php", "/deduct_balance.php", "/log_usage.php"] {
        assert!(h.server.requests_to(path).is_empty(), "{path}");
    }
    assert_eq!(fs::read_dir(b.out()).unwrap().count(), 0);
    assert_eq!(h.app.session.account().gold, 12, "số dư giữ nguyên");
}

// ----- Preset: C1 → C1 và LR → LR (sửa tại chỗ) ---------------------------------------------------------------------

/// Chế độ xử lý lô của một chế độ sửa tại chỗ của tab Preset.
fn engine_of(mode: PresetMode) -> C1Mode {
    mode.batch_mode().expect("chế độ sửa tại chỗ")
}

/// Thư mục nguồn của một chế độ sửa tại chỗ của tab Preset: các file `names` (đuôi `.cos` hay `.xmp` tuỳ chế độ) cộng một
/// file của kiểu kia phải bị bỏ qua. Đã chọn chế độ và điền ô thư mục nguồn; giữ nguyên các ô tick/bù trừ mặc định.
fn preset_box(h: &mut Harness, mode: PresetMode, names: &[&str]) -> C1xBox {
    let b = make_box(engine_of(mode), names);
    let preset = &mut h.app.tools.preset;
    preset.select_mode(mode);
    preset.folder = dir_text(&b.src());
    b
}

/// Đặt các ô bù trừ của tab Preset về giá trị dễ nhận ra (cùng giá trị với `set_offsets` của tab C1 → XMP Mix).
fn set_preset_offsets(h: &mut Harness) -> C1Offsets {
    let (text, values) = offset_values();
    h.app.tools.preset.offsets = text;
    values
}

/// Hai chế độ ghi đè tại chỗ: tính ngay ở máy, trừ phí qua deduct_balance.php, sao lưu bản gốc rồi chỉ sửa các giá trị được
/// chọn (mọi byte khác, kể cả dấu xuống dòng, giữ nguyên). Chỉ cần thư mục nguồn: không hỏi thư mục xuất, không cần file
/// XMP mẫu và không gửi gì lên server chuyển đổi.
fn run_in_place(name: &str, mode: PresetMode) {
    let engine = engine_of(mode);
    let ext = engine.source_ext();
    let (a, b_name, d) = (format!("A{ext}"), format!("B{ext}"), format!("D{ext}"));
    let mut h = logged_in(name, json!({"c1_xmp": 2}));
    let b = preset_box(&mut h, mode, &[&a, &b_name, &d]);
    set_preset_offsets(&mut h);
    // Ô tick giữ mặc định: ô bị khoá của chế độ đã được bỏ tick từ lúc chọn chế độ, Rotation mặc định tắt.
    let checks = h.app.tools.preset.checks;
    assert_eq!(
        (checks.wb, checks.brightness, checks.rotation),
        (mode != PresetMode::C1ToC1, mode != PresetMode::LrToLr, false)
    );
    h.set_script(|s| s.deduct = ok_deduct(10, 3, 2, 0));

    run_preset(&mut h, 1);
    assert!(h.picks.lock().unwrap().folder_calls.is_empty(), "chế độ này không hỏi thư mục xuất");
    assert!(h.server.requests_to("/c1_to_xmp.php").is_empty(), "tính ngay ở máy, không gửi file lên server");
    assert!(h.server.requests_to("/lr_xmp_to_c1.php").is_empty());

    // Bản gốc được sao lưu nguyên byte (chỉ file đã được ghi đè), rồi file nguồn bị sửa đúng chỗ.
    let backups = backup_dirs(&b.src());
    assert_eq!(backups.len(), 1);
    let stamp = backups[0].file_name().unwrap().to_string_lossy().into_owned();
    let parts: Vec<&str> = stamp.strip_prefix("backup_").unwrap().split('_').collect();
    assert!(
        parts.len() == 2
            && parts[0].len() == 8
            && parts[1].len() == 6
            && parts.iter().all(|p| p.bytes().all(|c| c.is_ascii_digit())),
        "tên thư mục sao lưu: {stamp}"
    );
    for file in [&a, &b_name] {
        assert_eq!(
            fs::read_to_string(backups[0].join(file)).unwrap(),
            source_on_disk(engine, file),
            "bản sao lưu của {file}"
        );
        assert_eq!(
            fs::read_to_string(b.src().join(file)).unwrap(),
            edited_in_place(engine, file),
            "{file} sau khi sửa"
        );
    }
    assert!(!backups[0].join(&d).exists(), "file lỗi không được sao lưu");
    assert_eq!(fs::read_to_string(b.src().join(&d)).unwrap(), source_on_disk(engine, &d), "file lỗi giữ nguyên");
    let other = if engine == C1Mode::LrToLr { "Z.cos" } else { "Z.xmp" };
    assert_eq!(fs::read_to_string(b.src().join(other)).unwrap(), "bỏ qua", "file của chế độ khác không bị đụng tới");
    assert!(!backups[0].join(other).exists());

    let lines = log_of(&h.app.tools.preset.log);
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0], (LogKind::Success, fill(text("msg_c1x_item_updated"), &[("name", &a)])));
    assert_eq!(lines[1], (LogKind::Success, fill(text("msg_c1x_item_updated"), &[("name", &b_name)])));
    assert_eq!(lines[2].0, LogKind::Error);
    let reason = match engine {
        C1Mode::C1ToC1 => xml_error_prefix(),
        _ => fill(text("msg_c1x_err_attr"), &[("what", "crs:Saturation")]),
    };
    assert!(lines[2].1.starts_with(&format!("❌ {d}: {reason}")), "{}", lines[2].1);
    let summary = format!("{}: 2/3\n{}:\n{}", text("msg_c1x_done"), text("msg_c1x_backup_note"), dir_text(&backups[0]));
    assert_eq!(info_dialog(&h), ("dlg_success", summary));
    assert!(!h.app.tools.preset.busy);
    assert!(!h.app.tools.c1x.busy && h.app.tools.c1x.log.is_empty(), "tab C1 → XMP Mix không bị ảnh hưởng");

    // Phí tính MỘT lần cho cả lô qua deduct_balance.php (khoá c1_xmp), kể cả khi LR → C1 dùng khoá lr_c1.
    only_deduction(&h);
    assert_eq!(h.app.session.account().gold, 10);
    let usage = only_usage_after(&h, "POST /deduct_balance.php");
    assert_eq!(
        field(&usage, "details"),
        format!(r#"{{"mode": "{}", "file_count": 3, "success_count": 2}}"#, engine.code())
    );
    assert_eq!(field(&usage, "gold_deducted"), "2");
}

#[test]
fn preset_c1_to_c1_backs_up_the_originals_then_edits_them_in_place() {
    run_in_place("preset_c1c1", PresetMode::C1ToC1);
}

#[test]
fn preset_lr_to_lr_works_on_xmp_files_the_same_way() {
    run_in_place("preset_lrlr", PresetMode::LrToLr);
}

#[test]
fn preset_in_place_modes_leave_files_that_are_not_valid_utf8_alone() {
    let mut h = logged_in("preset_utf8", json!({"c1_xmp": 2}));
    let b = preset_box(&mut h, PresetMode::C1ToC1, &["A.cos"]);
    // Có byte 0xFF giữa file: đọc kiểu "bỏ byte lạ" rồi ghi đè sẽ làm hỏng file gốc nên file này bị bỏ qua nguyên vẹn.
    let broken = b"<IMG><VAR><DL/></VAR>\xff</IMG>".to_vec();
    fs::write(b.src().join("B.cos"), &broken).unwrap();
    set_preset_offsets(&mut h);

    run_preset(&mut h, 1);

    let lines = log_of(&h.app.tools.preset.log);
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0].0, LogKind::Error);
    assert!(lines[0].1.starts_with("❌ B.cos: Không đọc được file - "), "{}", lines[0].1);
    assert_eq!(lines[1], (LogKind::Success, fill(text("msg_c1x_item_updated"), &[("name", "A.cos")])));
    assert_eq!(fs::read(b.src().join("B.cos")).unwrap(), broken);
    let backups = backup_dirs(&b.src());
    assert_eq!(backups.len(), 1);
    assert!(!backups[0].join("B.cos").exists());
    // Tổng là số file nguồn trong thư mục (2); log sử dụng đếm số file đã đọc được (1).
    let summary = format!("{}: 1/2\n{}:\n{}", text("msg_c1x_done"), text("msg_c1x_backup_note"), dir_text(&backups[0]));
    assert_eq!(info_dialog(&h), ("dlg_success", summary));
    let usage = only_usage_after(&h, "POST /deduct_balance.php");
    assert_eq!(field(&usage, "details"), r#"{"mode": "c1_to_c1", "file_count": 1, "success_count": 1}"#);
}

#[test]
fn preset_in_place_run_is_free_when_the_price_is_zero() {
    // Giá mặc định của c1_xmp là 1 nên phải đặt về 0 trong bảng giá của server.
    let mut h = logged_in("preset_free", json!({"c1_xmp": 0}));
    let b = preset_box(&mut h, PresetMode::C1ToC1, &["A.cos"]);
    set_preset_offsets(&mut h);

    run_preset(&mut h, 1);

    assert_eq!(fs::read_to_string(b.src().join("A.cos")).unwrap(), edited_in_place(C1Mode::C1ToC1, "A.cos"));
    // Miễn phí: không gọi deduct_balance.php; log sử dụng ghi số vừa trừ bằng 0.
    assert!(h.server.requests_to("/deduct_balance.php").is_empty());
    assert!(h.server.requests_to("/c1_to_xmp.php").is_empty());
    let usage = &h.server.requests_to("/log_usage.php")[0];
    assert_eq!(field(usage, "gold_deducted"), "0");
    assert_eq!(field(usage, "coin_deducted"), "0");
    assert_eq!(h.app.session.account().gold, 12, "số dư giữ nguyên");
}

#[test]
fn preset_in_place_run_stops_when_the_payment_is_rejected_and_touches_no_file() {
    for mode in [PresetMode::C1ToC1, PresetMode::LrToLr] {
        let engine = engine_of(mode);
        let mut h = logged_in("preset_rejected", json!({"c1_xmp": 2}));
        let name = format!("A{}", engine.source_ext());
        let b = preset_box(&mut h, mode, &[&name]);
        set_preset_offsets(&mut h);
        h.set_script(|s| s.deduct = json!({"status": "error", "message": "Không đủ số dư"}).to_string());

        h.app.click_preset_start();
        h.pump_until("hộp thoại lỗi", |a| a.dialog.is_some());
        h.pump_until("nút mở lại", |a| !a.tools.preset.busy);
        h.settle(100);

        assert_eq!(info_dialog(&h), ("title_payment_failed", "Không đủ số dư".to_string()), "{mode:?}");
        assert_eq!(fs::read_to_string(b.src().join(&name)).unwrap(), source_on_disk(engine, &name), "{mode:?}");
        assert!(backup_dirs(&b.src()).is_empty(), "{mode:?}: chưa trừ được phí thì không tạo thư mục sao lưu");
        assert!(h.app.tools.preset.log.is_empty(), "{mode:?}");
        assert!(h.server.requests_to("/log_usage.php").is_empty(), "thất bại thì không ghi log sử dụng");
        assert_eq!(h.app.session.account().gold, 12, "số dư giữ nguyên");
    }
}

#[test]
fn preset_in_place_modes_reject_a_bad_number_before_anything_is_charged() {
    for mode in [PresetMode::C1ToC1, PresetMode::LrToLr] {
        let mut h = logged_in("preset_bad_number", json!({"c1_xmp": 2}));
        let name = format!("A{}", engine_of(mode).source_ext());
        let b = preset_box(&mut h, mode, &[&name]);
        h.app.tools.preset.offsets.exposure = "abc".into();

        h.app.click_preset_start();

        let field_name = text("chk_c1x_exposure").trim_end_matches(':');
        let message = fill(text("msg_c1x_bad_number"), &[("field", field_name), ("text", "abc")]);
        assert_eq!(info_dialog(&h), ("dlg_warning", message), "{mode:?}");
        assert!(!h.app.tools.preset.busy, "{mode:?}");
        h.settle(100);
        assert!(backup_dirs(&b.src()).is_empty(), "{mode:?}");
        for path in ["/deduct_balance.php", "/log_usage.php", "/c1_to_xmp.php"] {
            assert!(h.server.requests_to(path).is_empty(), "{path} ({mode:?})");
        }
    }

    // LR → C1 không có ô bù trừ nên số nhập sai ở đó không ảnh hưởng gì.
    let mut h = logged_in("preset_bad_number_lr", json!({"lr_c1": 1}));
    let dir = lr_box(&mut h, &["A.xmp"]);
    h.app.tools.preset.offsets.exposure = "abc".into();
    run_preset(&mut h, 1);
    assert!(dir.path().join("A_Converted.costyle").is_file());
}

#[test]
fn preset_modes_only_pick_up_their_own_kind_of_file() {
    let mut h = logged_in("preset_kinds", json!({"lr_c1": 0, "c1_xmp": 0}));
    let no_files = || ("dlg_warning", text("msg_c1x_no_cos").to_string());

    // Thư mục chỉ có `.cos`: LR → C1 và LR → LR không có file nào của mình, C1 → C1 thì chạy được.
    let cos_only = preset_box(&mut h, PresetMode::C1ToC1, &["A.cos"]);
    fs::remove_file(cos_only.src().join("Z.xmp")).unwrap();
    for mode in [PresetMode::LrToC1, PresetMode::LrToLr] {
        h.app.dialog = None;
        h.app.tools.preset.select_mode(mode);
        h.app.click_preset_start();
        assert_eq!(info_dialog(&h), no_files(), "{mode:?}");
        assert!(!h.app.tools.preset.busy, "{mode:?}");
    }
    h.app.dialog = None;
    h.app.tools.preset.select_mode(PresetMode::C1ToC1);
    run_preset(&mut h, 1);
    assert_eq!(info_dialog(&h).0, "dlg_success");
    assert_eq!(
        fs::read_to_string(cos_only.src().join("A.cos")).unwrap(),
        source_on_disk(C1Mode::C1ToC1, "A.cos"),
        "offset mặc định đều là 0 nên nội dung không đổi"
    );

    // Thư mục chỉ có `.xmp`/`.lrtemplate`: C1 → C1 không có file `.cos` nào.
    let lr_dir = lr_box(&mut h, &["A.xmp", "B.lrtemplate"]);
    h.app.dialog = None;
    h.app.tools.preset.select_mode(PresetMode::C1ToC1);
    h.app.tools.preset.folder = dir_text(lr_dir.path());
    h.app.click_preset_start();
    assert_eq!(info_dialog(&h), no_files());
    assert!(!h.app.tools.preset.busy);
}

#[test]
fn preset_page_shows_only_the_controls_of_the_selected_mode_and_a_busy_indicator() {
    let mut h = logged_in("preset_page", json!({}));
    h.app.page = Page::Preset;
    // (chế độ, mô tả của chế độ, nút bắt đầu, có thẻ thông số không)
    let cases = [
        (PresetMode::LrToC1, "lbl_preset_lrc1", "btn_convert_lr", false),
        (PresetMode::C1ToC1, "lbl_preset_c1c1", "btn_c1x_convert", true),
        (PresetMode::LrToLr, "lbl_preset_lrlr", "btn_c1x_convert", true),
    ];
    for (mode, hint, start, has_params) in cases {
        h.app.tools.preset.select_mode(mode);
        let shown = h.render(3);
        let what = format!("{mode:?}");
        assert_has(&shown, text("lbl_preset_folder"), &what);
        assert_has(&shown, text(hint), &what);
        assert_has(&shown, text(start), &what);
        let other_start = if start == "btn_convert_lr" { "btn_c1x_convert" } else { "btn_convert_lr" };
        assert_lacks(&shown, text(other_start), &format!("nút của chế độ khác ({what})"));
        // Cả ba chế độ chỉ cần thư mục nguồn: không bao giờ có ô file XMP mẫu hay ô Rotation.
        assert_lacks(&shown, text("lbl_c1x_template"), &what);
        assert_lacks(&shown, text("chk_c1x_rotation"), &what);
        // Thẻ thông số chỉ có ở hai chế độ sửa tại chỗ.
        for key in ["lbl_c1x_params", "chk_c1x_exposure", "chk_c1x_shadows", "lbl_c1x_tint"] {
            if has_params {
                assert_has(&shown, text(key), &format!("{key} ({what})"));
            } else {
                assert_lacks(&shown, text(key), &format!("{key} ({what})"));
            }
        }

        // Đang chạy: chữ "Đang xử lý..." ở cả ba chế độ.
        assert_lacks(&shown, text("lbl_working"), &format!("chữ đang xử lý khi rảnh ({what})"));
        h.app.tools.preset.busy = true;
        let busy = h.render(2);
        assert_has(&busy, text("lbl_working"), &format!("chữ đang xử lý ({what})"));
        h.app.tools.preset.busy = false;
    }
}

#[test]
fn preset_page_price_follows_the_selected_mode() {
    // LR → C1 tính theo `lr_c1` (server trừ từng file); hai chế độ sửa tại chỗ theo `c1_xmp` (trừ một lần cho cả lô).
    let mut h = logged_in("preset_price", json!({"lr_c1": 2, "c1_xmp": 5}));
    let lr = format!("⚡ {}", cost_label(Lang::Vi, 2.0, "mixed"));
    let local = format!("⚡ {}", cost_label(Lang::Vi, 5.0, "mixed"));
    h.app.page = Page::Preset;
    for (mode, shown, hidden) in
        [(PresetMode::LrToC1, &lr, &local), (PresetMode::C1ToC1, &local, &lr), (PresetMode::LrToLr, &local, &lr)]
    {
        h.app.tools.preset.select_mode(mode);
        let page = h.render(3);
        assert_has(&page, shown, &format!("giá của {mode:?}"));
        assert_lacks(&page, hidden, &format!("giá của chế độ kia ({mode:?})"));
    }
    // Tab C1 → XMP Mix luôn tính theo `c1_xmp`.
    h.app.page = Page::C1Xmp;
    let page = h.render(3);
    assert_has(&page, &local, "giá của tab C1 → XMP Mix");
    assert_lacks(&page, &lr, "giá của LR → C1 trên tab C1 → XMP Mix");
}

// ----- NLE Convert -----------------------------------------------------------------------------------------------

/// File sidecar kiểu Sony cạnh `C0001.MP4`: timecode bắt đầu 00:01:00:00 ở 25 fps.
const SIDECAR: &str = r#"<?xml version="1.0"?><NonRealTimeMeta xmlns="urn:schemas-professionalDisc:nonRealTimeMeta:ver.2.00">
  <LtcChangeTable tcFps="25"><LtcChange frameCount="0" value="00000100" status="increment"/></LtcChangeTable>
  <VideoFormat><VideoFrame formatFps="25p"/></VideoFormat></NonRealTimeMeta>"#;

/// Tài liệu `NonRealTimeMeta` nằm ngay cuối một file MP4 không có sidecar: timecode bắt đầu 12:25:30:12 ở 24 fps trong
/// bảng LTC (và `formatFps` 23.98p: bảng LTC được ưu tiên, như bản web).
const EMBEDDED: &str = r#"<NonRealTimeMeta xmlns="urn:schemas-professionalDisc:nonRealTimeMeta:ver.2.00">
  <LtcChangeTable tcFps="24"><LtcChange frameCount="0" value="12302512" status="increment"/></LtcChangeTable>
  <VideoFormat><VideoFrame formatFps="23.98p"/></VideoFormat></NonRealTimeMeta>"#;

/// File XML FCP7 mà server giả trả về cho chiều CapCut → FCP7: nhiều dòng, có tiếng Việt.
const FCP7_RESULT: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<xmeml version=\"4\">\n  <sequence><name>Đầu</name></sequence>\n</xmeml>\n";

/// File XML nguồn của chiều FCP7 → CapCut; tên timeline có ký tự bị lọc khi đặt tên thư mục ("Reel 3 Final").
const FCP7_SOURCE: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<xmeml version=\"4\">\n  \
                           <sequence><name>Reel 3: Final!</name></sequence>\n</xmeml>\n";

/// Hai file project CapCut mà server giả trả về cho chiều FCP7 → CapCut, và nội dung chúng khi ghi ra đĩa
/// (`json.dump(..., ensure_ascii=False, indent=2)`: thụt hai dấu cách, giữ tiếng Việt, không xuống dòng cuối file).
fn capcut_result() -> String {
    json!({
        "draft_content": {"tên": "Đầu", "ds": [1, 2], "rỗng": {}},
        "draft_meta_info": {"draft_name": "Reel"},
    })
    .to_string()
}

const CAPCUT_CONTENT_FILE: &str = "{\n  \"tên\": \"Đầu\",\n  \"ds\": [\n    1,\n    2\n  ],\n  \"rỗng\": {}\n}";
const CAPCUT_META_FILE: &str = "{\n  \"draft_name\": \"Reel\"\n}";

/// Một project CapCut mẫu trong thư mục tạm: `Project/{draft_meta_info,draft_content}.json` và thư mục `Media` bên cạnh
/// (`C0001.MP4` có sidecar, `C0002.MP4` không).
struct CapCutBox {
    root: tempfile::TempDir,
}

impl CapCutBox {
    fn project(&self) -> PathBuf {
        self.root.path().join("Project")
    }

    fn media(&self, name: &str) -> PathBuf {
        self.root.path().join("Media").join(name)
    }
}

/// Ghi lại danh sách vật liệu video của project.
fn set_videos(b: &CapCutBox, videos: Value) {
    let content = json!({"fps": 25, "materials": {"videos": videos}});
    write(&b.project().join("draft_content.json"), &content.to_string());
}

/// Dựng project mẫu và điền thư mục `Project` vào ô đường dẫn của tab NLE (chiều CapCut → FCP7 mặc định). `videos`
/// nhận đường dẫn thật của `C0001.MP4` để dựng danh sách vật liệu. Tên project có ký tự Windows cấm: `Phim Đầu`.
fn capcut_box(h: &mut Harness, videos: impl FnOnce(&str) -> Value) -> CapCutBox {
    let root = tempfile::tempdir().unwrap();
    let media = root.path().join("Media");
    fs::create_dir(&media).unwrap();
    write(&media.join("C0001.MP4"), "x");
    write(&media.join("C0001M01.XML"), SIDECAR);
    write(&media.join("C0002.MP4"), "y");
    fs::create_dir(root.path().join("Project")).unwrap();
    let b = CapCutBox { root };
    write(&b.project().join("draft_meta_info.json"), &json!({"draft_name": "Phim: \"Đầu\""}).to_string());
    set_videos(&b, videos(&dir_text(&b.media("C0001.MP4"))));
    h.app.tools.nle.path = dir_text(&b.project());
    b
}

/// `dir/Edit.xml` (xuống dòng CRLF như file Premiere xuất trên Windows) đã điền vào ô đường dẫn; tab đặt ở chiều
/// FCP7 → CapCut.
fn fcp7_box(h: &mut Harness) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("Edit.xml");
    fs::write(&file, FCP7_SOURCE.replace('\n', "\r\n")).unwrap();
    let nle = &mut h.app.tools.nle;
    nle.set_source(NleApp::Fcp7);
    nle.set_dest(NleApp::CapCut);
    nle.path = dir_text(&file);
    (dir, file)
}

/// Chờ chuyển đổi xong: hộp thoại kết quả hiện ra và đã có `usages` log sử dụng tới server.
fn finish_nle(h: &mut Harness, usages: usize) {
    h.pump_until("hộp thoại kết quả", |a| a.dialog.is_some());
    h.pump_until_requests("log_usage", |r| r.iter().filter(|x| x.path == "/log_usage.php").count() >= usages);
}

/// Các dòng log do một thông báo nhiều dòng sinh ra (mỗi dòng một mục cùng kiểu).
fn lines_of(kind: LogKind, message: &str) -> Vec<(LogKind, String)> {
    message.split('\n').map(|part| (kind, part.to_string())).collect()
}

/// Log của một project có đúng một clip, `C0001.MP4` đọc từ sidecar (project do `capcut_box` dựng với một vật liệu).
fn sidecar_clip_log() -> Vec<(LogKind, String)> {
    vec![
        (LogKind::Header, "Timecode và fps của 1 clip video:".to_string()),
        (
            LogKind::Plain,
            "C0001.MP4 → 00:01:00:00 · 25 fps   [timecode: file sidecar XML · fps: file sidecar XML]".to_string(),
        ),
    ]
}

fn queue_save(h: &Harness, path: PathBuf) {
    h.picks.lock().unwrap().saves.push_back(Some(path));
}

/// Bảng `timecode_map` trong `file_data` của một request `capcut_to_fcp7.php`.
fn timecode_map(req: &Recorded) -> Value {
    let payload: Value = serde_json::from_str(&field(req, "file_data")).unwrap();
    payload["timecode_map"].clone()
}

#[test]
fn nle_capcut_to_fcp7_reads_the_metadata_inside_clips_without_a_sidecar() {
    let mut h = logged_in("nle_cc_meta", json!({"nle": 5}));
    let b = capcut_box(&mut h, |_| json!([]));
    // `C0003.MP4`: dữ liệu video rồi tài liệu `NonRealTimeMeta` nhúng ở cuối, không có sidecar.
    let embedded = b.media("C0003.MP4");
    fs::write(&embedded, [vec![0xA7; 3000], EMBEDDED.as_bytes().to_vec()].concat()).unwrap();
    let (sidecar_clip, plain_clip) = (b.media("C0001.MP4"), b.media("C0002.MP4"));
    set_videos(
        &b,
        json!([
            {"id": "v1", "path": dir_text(&sidecar_clip)},
            {"id": "v2", "path": dir_text(&plain_clip)},
            {"id": "v3", "path": dir_text(&embedded)},
        ]),
    );
    h.set_script(|s| s.capcut_to_fcp7 = ok_nle(FCP7_RESULT, 7, 5));
    let st = &mut h.app.tools.nle;
    (st.fps, st.df_ndf, st.relink) = ("24".to_string(), nle_core::NDF, false);
    queue_save(&h, b.root.path().join("Out"));

    h.app.click_nle_convert();
    finish_nle(&mut h, 1);

    let sent = h.server.requests_to("/capcut_to_fcp7.php");
    assert_eq!(sent.len(), 1);
    let map = timecode_map(&sent[0]);
    // Sidecar vẫn là nguồn ưu tiên.
    let first = json!({"tc": "00:01:00:00", "fps": "25", "resolved_path": dir_text(&sidecar_clip),
                       "src_tc": "sidecar", "src_fps": "sidecar"});
    assert_eq!(map["v1"], first);
    // Không sidecar, không metadata của Sony: timecode mặc định, fps không biết (không còn `ffprobe` để hỏi).
    let second = json!({"tc": "01:00:00:00", "fps": "0", "resolved_path": dir_text(&plain_clip),
                        "src_tc": "default", "src_fps": "unknown"});
    assert_eq!(map["v2"], second);
    // Metadata nhúng trong file video, kèm nhãn nguồn của bản web.
    let third = json!({"tc": "12:25:30:12", "fps": "24", "resolved_path": dir_text(&embedded),
                       "src_tc": "sony_metadata_extractor", "src_fps": "sony_metadata_extractor"});
    assert_eq!(map["v3"], third);
}

#[test]
fn nle_capcut_to_fcp7_logs_where_each_clip_timecode_came_from() {
    let mut h = logged_in("nle_cc_log", json!({"nle": 5}));
    let b = capcut_box(&mut h, |_| json!([]));
    let embedded = b.media("C0003.MP4");
    fs::write(&embedded, [vec![0xA7; 3000], EMBEDDED.as_bytes().to_vec()].concat()).unwrap();
    let audio = b.media("voice.wav");
    write(&audio, "x");
    set_videos(
        &b,
        json!([
            {"id": "v1", "path": dir_text(&b.media("C0001.MP4"))},
            {"id": "v2", "path": dir_text(&b.media("C0002.MP4"))},
            {"id": "v3", "path": dir_text(&embedded)},
            // Cùng file với v1 (như phần âm thanh tách ra từ clip) và file không phải video: không lên log.
            {"id": "v4", "path": dir_text(&b.media("C0001.MP4"))},
            {"id": "v5", "path": dir_text(&audio)},
        ]),
    );
    h.set_script(|s| s.capcut_to_fcp7 = ok_nle(FCP7_RESULT, 7, 5));
    let st = &mut h.app.tools.nle;
    (st.fps, st.df_ndf, st.relink) = ("24".to_string(), nle_core::NDF, false);
    queue_save(&h, b.root.path().join("Out"));

    h.app.click_nle_convert();
    finish_nle(&mut h, 1);

    let mut expected = vec![
        (LogKind::Header, "Timecode và fps của 3 clip video:".to_string()),
        (
            LogKind::Plain,
            "C0001.MP4 → 00:01:00:00 · 25 fps   [timecode: file sidecar XML · fps: file sidecar XML]".to_string(),
        ),
        (
            LogKind::Warning,
            "⚠ C0002.MP4 → 01:00:00:00 (mặc định) · ? fps   [file không có metadata Sony NonRealTimeMeta \
             (không phải clip Sony, hoặc đã bị xuất lại)]"
                .to_string(),
        ),
        (
            LogKind::Plain,
            "C0003.MP4 → 12:25:30:12 · 24 fps   [timecode: metadata trong file video · fps: metadata trong file video]"
                .to_string(),
        ),
    ];
    let saved = b.root.path().join("Out.xml");
    expected.extend(lines_of(LogKind::Success, &format!("{}\n{}", text("msg_nle_suc_xml"), dir_text(&saved))));
    assert_eq!(log_of(&h.app.tools.nle.log), expected);
    // Log chỉ để người dùng xem: server vẫn nhận đủ năm vật liệu.
    let sent = h.server.requests_to("/capcut_to_fcp7.php");
    assert_eq!(timecode_map(&sent[0]).as_object().unwrap().len(), 5);
}

/// Đoạn clip thật của Sony ILCE-7C (C6410.MP4: timecode đầu 04:37:55:10 ở 25 fps, cắt bớt dữ liệu video) và file sidecar
/// `C6410M01.XML` của nó, do chủ dự án gửi để đối chiếu.
const REAL_CLIP: &[u8] = include_bytes!("../../../../peamark-core/tests/data/ilce7c_trimmed.mp4");
const REAL_SIDECAR: &[u8] = include_bytes!("../../../../peamark-core/tests/data/C6410M01.XML");

#[test]
fn nle_capcut_to_fcp7_gives_a_real_sony_clip_the_same_timecode_with_and_without_its_sidecar() {
    let mut h = logged_in("nle_cc_real", json!({"nle": 5}));
    let b = capcut_box(&mut h, |_| json!([]));
    let (with, alone) = (b.root.path().join("with"), b.root.path().join("alone"));
    fs::create_dir(&with).unwrap();
    fs::create_dir(&alone).unwrap();
    fs::write(with.join("C6410.MP4"), REAL_CLIP).unwrap();
    fs::write(with.join("C6410M01.XML"), REAL_SIDECAR).unwrap();
    fs::write(alone.join("C6410.MP4"), REAL_CLIP).unwrap();
    let (with, alone) = (dir_text(&with.join("C6410.MP4")), dir_text(&alone.join("C6410.MP4")));
    set_videos(&b, json!([{"id": "with", "path": with}, {"id": "alone", "path": alone}]));
    h.set_script(|s| s.capcut_to_fcp7 = ok_nle(FCP7_RESULT, 7, 5));
    let st = &mut h.app.tools.nle;
    (st.fps, st.df_ndf, st.relink) = ("25".to_string(), nle_core::NDF, false);
    queue_save(&h, b.root.path().join("Out"));

    h.app.click_nle_convert();
    finish_nle(&mut h, 1);

    // Server nhận cùng timecode và fps cho hai bản; chỉ nhãn nguồn khác nhau.
    let map = timecode_map(&h.server.requests_to("/capcut_to_fcp7.php")[0]);
    assert_eq!(
        map["with"],
        json!({"tc": "04:37:55:10", "fps": "25", "resolved_path": with, "src_tc": "sidecar", "src_fps": "sidecar"})
    );
    assert_eq!(
        map["alone"],
        json!({"tc": "04:37:55:10", "fps": "25", "resolved_path": alone,
               "src_tc": "sony_metadata_extractor", "src_fps": "sony_metadata_extractor"})
    );
    // Và log cho thấy đúng như vậy: hai dòng thường, không có cảnh báo nào.
    let lines = log_of(&h.app.tools.nle.log);
    assert_eq!(lines[0], (LogKind::Header, "Timecode và fps của 2 clip video:".to_string()));
    assert_eq!(
        lines[1],
        (
            LogKind::Plain,
            "C6410.MP4 → 04:37:55:10 · 25 fps   [timecode: file sidecar XML · fps: file sidecar XML]".to_string()
        )
    );
    assert_eq!(
        lines[2],
        (
            LogKind::Plain,
            "C6410.MP4 → 04:37:55:10 · 25 fps   [timecode: metadata trong file video · fps: metadata trong file video]"
                .to_string()
        )
    );
    assert!(lines.iter().all(|(kind, _)| *kind != LogKind::Warning && *kind != LogKind::Error), "{lines:?}");
}

#[test]
fn nle_capcut_to_fcp7_sends_the_scanned_project_saves_the_xml_and_logs_usage() {
    let mut h = logged_in("nle_cc", json!({"nle": 5}));
    let b = capcut_box(&mut h, |media| json!([{"id": "v1", "path": media}, {"id": "v2", "path": "C:/Gone/C0009.MP4"}]));
    h.set_script(|s| s.capcut_to_fcp7 = ok_nle(FCP7_RESULT, 7, 5));
    let st = &mut h.app.tools.nle;
    (st.fps, st.df_ndf, st.relink) = ("25".to_string(), nle_core::DF, false);
    assert!(st.can_convert());
    // Người dùng gõ tên không có đuôi: thêm `.xml`.
    queue_save(&h, b.root.path().join("Phim Đầu"));

    h.app.click_nle_convert();
    assert!(h.app.tools.nle.busy, "nút phải bị khoá ngay khi bấm");
    h.app.click_nle_convert();
    finish_nle(&mut h, 1);

    // Server nhận project kèm bảng timecode và hai cài đặt, đúng thứ tự khoá của Python.
    let sent = h.server.requests_to("/capcut_to_fcp7.php");
    assert_eq!(sent.len(), 1, "bấm khi đang chạy thì không gửi lần nữa");
    assert_eq!(sent[0].header("authorization"), Some("Bearer jwt.new"));
    assert_eq!(field(&sent[0], "mode"), "capcut_to_fcp7");
    let payload: Value = serde_json::from_str(&field(&sent[0], "file_data")).unwrap();
    let keys: Vec<&str> = payload.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(keys, ["meta", "content", "timecode_map", "settings"]);
    assert_eq!(payload["settings"], json!({"fps": "25", "df_ndf": "DF"}));
    assert_eq!(payload["meta"], json!({"draft_name": "Phim: \"Đầu\""}));
    let media = dir_text(&b.media("C0001.MP4"));
    let scanned =
        json!({"tc": "00:01:00:00", "fps": "25", "resolved_path": media, "src_tc": "sidecar", "src_fps": "sidecar"});
    assert_eq!(payload["timecode_map"]["v1"], scanned);
    // Tắt relink: file mất không bị hỏi, đường dẫn gốc được gửi đi.
    assert_eq!(payload["timecode_map"]["v2"]["resolved_path"], "C:/Gone/C0009.MP4");
    assert!(h.picks.lock().unwrap().file_calls.is_empty());

    // Hộp "Lưu" mở ngay cạnh thư mục project, gợi ý `<tên project đã lọc>.xml`; file ghi ra có đuôi `.xml`.
    let guessed = types(&[("Final Cut Pro XML", &["xml"])]);
    assert_eq!(h.picks.lock().unwrap().save_calls, [("Phim Đầu.xml".to_string(), guessed)]);
    assert_eq!(h.picks.lock().unwrap().save_dirs, [dir_text(b.root.path())]);
    let saved = b.root.path().join("Phim Đầu.xml");
    assert_eq!(fs::read_to_string(&saved).unwrap(), on_disk(FCP7_RESULT));
    let done = text("msg_nle_suc_xml");
    assert_eq!(info_dialog(&h), ("dlg_success", done.to_string()));
    // Log: timecode và fps của từng clip video (clip có sidecar; clip mất file bị cảnh báo), rồi dòng báo lưu xong.
    let mut expected = vec![
        (LogKind::Header, "Timecode và fps của 2 clip video:".to_string()),
        (
            LogKind::Plain,
            "C0001.MP4 → 00:01:00:00 · 25 fps   [timecode: file sidecar XML · fps: file sidecar XML]".to_string(),
        ),
        (
            LogKind::Warning,
            "⚠ C0009.MP4 → 01:00:00:00 (mặc định) · ? fps   [không thấy file trên máy này: C:/Gone/C0009.MP4]"
                .to_string(),
        ),
    ];
    expected.extend(lines_of(LogKind::Success, &format!("{done}\n{}", dir_text(&saved))));
    assert_eq!(log_of(&h.app.tools.nle.log), expected);
    assert!(h.app.tools.nle.unsaved.is_none() && !h.app.tools.nle.busy);

    // Phí do server trừ ngay trong request chuyển đổi: không có deduct_balance.php, số dư lấy từ phản hồi.
    assert!(h.server.requests_to("/deduct_balance.php").is_empty());
    let account = h.app.session.account();
    assert_eq!((account.gold, account.coin), (7, 3));

    // Log sử dụng đi sau request chuyển đổi, kèm đúng chiều và số vừa trừ.
    let order = paths(&h.server.requests());
    let convert_at = order.iter().position(|p| p == "POST /capcut_to_fcp7.php").unwrap();
    let usage_at = order.iter().position(|p| p == "POST /log_usage.php").unwrap();
    assert!(convert_at < usage_at, "thứ tự request: {order:?}");
    let usage = &h.server.requests_to("/log_usage.php")[0];
    assert_eq!(usage.header("authorization"), Some("Bearer jwt.new"));
    assert_eq!(field(usage, "tool_name"), "NLE Convert");
    assert_eq!(field(usage, "details"), r#"{"mode": "capcut_to_fcp7"}"#);
    assert_eq!(field(usage, "gold_deducted"), "5");
    assert_eq!(field(usage, "coin_deducted"), "0");

    // Lần sau: tên đã có thì gợi ý `_v2`, và log của lần trước bị xoá.
    h.app.dialog = None;
    queue_save(&h, b.root.path().join("Second.xml"));
    h.app.click_nle_convert();
    finish_nle(&mut h, 2);
    assert_eq!(h.picks.lock().unwrap().save_calls[1].0, "Phim Đầu_v2.xml");
    let log = h.app.tools.nle.log.text();
    assert_has(&log, "Second.xml", "dòng lưu của lần sau");
    assert_lacks(&log, "Phim Đầu.xml", "dòng của lần trước (log bị xoá khi bấm lại)");
    assert_eq!(log.matches("Timecode và fps của").count(), 1, "log clip của lần trước cũng bị xoá");
}

#[test]
fn nle_fcp7_to_capcut_sends_the_xml_and_writes_a_new_project_folder_each_time() {
    let mut h = logged_in("nle_fcp7", json!({"nle": 5}));
    let (dir, _file) = fcp7_box(&mut h);
    h.set_script(|s| s.fcp7_to_capcut = ok_nle(&capcut_result(), 9, 3));
    let out = dir.path().join("Out");
    fs::create_dir(&out).unwrap();
    h.picks.lock().unwrap().folders.push_back(Some(out.clone()));
    assert!(h.app.tools.nle.can_convert());

    h.app.click_nle_convert();
    finish_nle(&mut h, 1);

    // File XML gửi nguyên văn: CRLF trên đĩa thành `\n` (như `open(..., "r")`).
    let sent = h.server.requests_to("/fcp7_to_capcut.php");
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].header("authorization"), Some("Bearer jwt.new"));
    assert_eq!(field(&sent[0], "mode"), "fcp7_to_capcut");
    assert_eq!(field(&sent[0], "file_data"), FCP7_SOURCE);

    // Hộp chọn thư mục xuất, rồi hai file của project mới trong thư mục đặt theo tên timeline đã lọc.
    assert_eq!(h.picks.lock().unwrap().folder_calls, [(text("title_nle_output_dir").to_string(), String::new())]);
    let project = out.join("Reel 3 Final");
    assert_eq!(fs::read_to_string(project.join("draft_content.json")).unwrap(), on_disk(CAPCUT_CONTENT_FILE));
    assert_eq!(fs::read_to_string(project.join("draft_meta_info.json")).unwrap(), on_disk(CAPCUT_META_FILE));
    let message = format!("{}{}", text("msg_nle_suc_cc"), dir_text(&project));
    assert_eq!(info_dialog(&h), ("dlg_success", message.clone()));
    assert_eq!(log_of(&h.app.tools.nle.log), lines_of(LogKind::Success, &message));
    assert!(h.app.tools.nle.unsaved.is_none() && !h.app.tools.nle.busy);

    let account = h.app.session.account();
    assert_eq!((account.gold, account.coin), (9, 3));
    assert!(h.server.requests_to("/deduct_balance.php").is_empty());
    let usage = &h.server.requests_to("/log_usage.php")[0];
    assert_eq!(field(usage, "tool_name"), "NLE Convert");
    assert_eq!(field(usage, "details"), r#"{"mode": "fcp7_to_capcut"}"#);
    assert_eq!((field(usage, "gold_deducted").as_str(), field(usage, "coin_deducted").as_str()), ("3", "0"));

    // Lần sau: thư mục đã có thì tạo `_v2`, thư mục cũ không bị ghi đè.
    h.app.dialog = None;
    h.picks.lock().unwrap().folders.push_back(Some(out.clone()));
    h.app.click_nle_convert();
    finish_nle(&mut h, 2);
    assert!(out.join("Reel 3 Final_v2").join("draft_content.json").is_file());
    assert!(out.join("Reel 3 Final_v2").join("draft_meta_info.json").is_file());
    assert_eq!(fs::read_to_string(project.join("draft_meta_info.json")).unwrap(), on_disk(CAPCUT_META_FILE));
}

#[test]
fn nle_server_errors_show_the_reason_and_leave_balance_disk_and_usage_alone() {
    let mut h = logged_in("nle_error", json!({"nle": 5}));
    let _b = capcut_box(&mut h, |media| json!([{"id": "v1", "path": media}]));
    h.app.tools.nle.relink = false;

    // (phản hồi của server, tiêu đề và nội dung hộp thoại lỗi)
    let server_error = |message: &str| ("msg_server_error", message.to_string());
    let cases = [
        (json!({"status": "error", "message": "Không đủ số dư"}).to_string(), server_error("Không đủ số dư")),
        // Không kèm lý do: "Lỗi Server".
        (json!({"status": "error"}).to_string(), server_error(text("msg_server_error"))),
        // Khác LR → C1: thiếu `status` hay `status` lạ cũng là lỗi, vì chỉ "success" mới là thành công.
        (json!({"message": "Thiếu status"}).to_string(), server_error("Thiếu status")),
        (json!({"status": "pending", "message": "Chờ"}).to_string(), server_error("Chờ")),
        // Phản hồi không phải đối tượng JSON: thông báo giống lỗi của Python, tiêu đề "Lỗi".
        ("[1, 2]".to_string(), ("dlg_error", "'list' object has no attribute 'get'".to_string())),
    ];
    for (reply, (title, shown)) in cases {
        h.app.dialog = None;
        h.set_script(|s| s.capcut_to_fcp7 = reply);
        h.app.click_nle_convert();
        h.pump_until("hộp thoại lỗi", |a| a.dialog.is_some());
        assert_eq!(info_dialog(&h), (title, shown.clone()));
        // Clip đã được quét trước khi gửi nên log có dòng của nó, rồi mới đến lỗi.
        let mut expected = sidecar_clip_log();
        expected.push((LogKind::Error, format!("❌ {shown}")));
        assert_eq!(log_of(&h.app.tools.nle.log), expected);
        assert!(!h.app.tools.nle.busy && h.app.tools.nle.unsaved.is_none());
    }

    // Phản hồi không đọc được (không phải JSON): vẫn là hộp thoại lỗi, không treo.
    h.app.dialog = None;
    h.set_script(|s| s.capcut_to_fcp7 = "<html>Bad gateway</html>".into());
    h.app.click_nle_convert();
    h.pump_until("hộp thoại lỗi", |a| a.dialog.is_some());
    let (title, body) = info_dialog(&h);
    assert_eq!(title, "dlg_error");
    assert!(!body.is_empty() && !h.app.tools.nle.busy);

    // Chiều FCP7 → CapCut theo cùng quy tắc.
    let (_dir, _file) = fcp7_box(&mut h);
    h.app.dialog = None;
    h.set_script(|s| s.fcp7_to_capcut = json!({"status": "error", "message": "Lỗi chuyển đổi"}).to_string());
    h.app.click_nle_convert();
    h.pump_until("hộp thoại lỗi", |a| a.dialog.is_some());
    assert_eq!(info_dialog(&h), ("msg_server_error", "Lỗi chuyển đổi".to_string()));

    h.settle(100);
    {
        let picks = h.picks.lock().unwrap();
        assert!(picks.save_calls.is_empty() && picks.folder_calls.is_empty(), "không có kết quả thì không hỏi nơi lưu");
    }
    assert!(h.server.requests_to("/log_usage.php").is_empty(), "thất bại thì không ghi log sử dụng");
    assert!(h.server.requests_to("/deduct_balance.php").is_empty());
    assert_eq!(h.app.session.account().gold, 12, "số dư giữ nguyên");
}

#[test]
fn nle_empty_or_unreadable_results_are_errors_but_the_server_charge_is_still_recorded() {
    let mut h = logged_in("nle_empty", json!({"nle": 5}));
    let _b = capcut_box(&mut h, |media| json!([{"id": "v1", "path": media}]));
    h.app.tools.nle.relink = false;
    let no_file = json!({"status": "success", "new_gold": 7, "new_coin": 3, "gold_deducted": 5, "coin_deducted": 0});
    for reply in [ok_nle("", 7, 5), no_file.to_string()] {
        h.app.dialog = None;
        h.set_script(|s| s.capcut_to_fcp7 = reply);
        h.app.click_nle_convert();
        h.pump_until("hộp thoại lỗi", |a| a.dialog.is_some());
        assert_eq!(info_dialog(&h), ("dlg_error", text("msg_conv_empty_result").to_string()));
        assert!(!h.app.tools.nle.busy && h.app.tools.nle.unsaved.is_none());
    }
    // Python ghi ra file rỗng; bản này báo lỗi và không hỏi nơi lưu. Phí thì server đã trừ nên số dư và log vẫn ghi.
    h.pump_until_requests("log_usage", |r| r.iter().filter(|x| x.path == "/log_usage.php").count() == 2);
    assert!(h.picks.lock().unwrap().save_calls.is_empty());
    assert_eq!(h.app.session.account().gold, 7);
    assert_eq!(field(&h.server.requests_to("/log_usage.php")[1], "gold_deducted"), "5");

    // Chiều FCP7 → CapCut: kết quả không phải JSON thì không dựng được project ("Lỗi file"), cũng chưa hỏi thư mục.
    let (_dir, _file) = fcp7_box(&mut h);
    h.app.dialog = None;
    h.set_script(|s| s.fcp7_to_capcut = ok_nle("đây không phải JSON", 7, 5));
    h.app.click_nle_convert();
    h.pump_until("hộp thoại lỗi", |a| a.dialog.is_some());
    let (title, body) = info_dialog(&h);
    assert_eq!(title, "dlg_file_error");
    assert!(body.starts_with(&fill(text("msg_nle_save_error"), &[("e", "")])), "{body}");
    h.pump_until_requests("log_usage", |r| r.iter().filter(|x| x.path == "/log_usage.php").count() == 3);
    assert!(h.picks.lock().unwrap().folder_calls.is_empty());
    assert!(h.app.tools.nle.unsaved.is_none() && !h.app.tools.nle.busy);
}

#[test]
fn nle_cancelling_the_save_dialog_keeps_the_paid_xml_so_it_can_be_saved_again() {
    let mut h = logged_in("nle_cancel", json!({"nle": 5}));
    let b = capcut_box(&mut h, |media| json!([{"id": "v1", "path": media}]));
    h.set_script(|s| s.capcut_to_fcp7 = ok_nle(FCP7_RESULT, 7, 5));
    h.app.tools.nle.relink = false;

    // Kịch bản trống: người dùng bấm Huỷ ở hộp "Lưu".
    h.app.click_nle_convert();
    h.pump_until("kết quả chờ lưu", |a| a.tools.nle.unsaved.is_some() && !a.tools.nle.busy);
    h.pump_until_requests("log_usage", |r| r.iter().any(|x| x.path == "/log_usage.php"));
    assert_eq!(h.app.dialog, None, "huỷ hộp Lưu thì không có hộp thoại nào");
    let kept = NleUnsaved::Xml {
        parent_dir: dir_text(b.root.path()),
        name: "Phim Đầu".to_string(),
        text: FCP7_RESULT.to_string(),
    };
    assert_eq!(h.app.tools.nle.unsaved, Some(kept));
    assert_eq!(h.app.session.account().gold, 7, "phí đã bị trừ");

    // Trang báo kết quả chưa được lưu và có nút lưu lại.
    h.app.page = Page::Nle;
    let shown = h.render(3);
    assert_has(&shown, text("msg_lr_unsaved"), "thông báo chưa lưu");
    assert_has(&shown, text("btn_lr_save_again"), "nút lưu lại");

    // "LƯU LẠI KẾT QUẢ": hỏi lại nơi lưu và ghi file mà không gọi server lần nào nữa.
    let target = b.root.path().join("Again.xml");
    queue_save(&h, target.clone());
    h.app.save_nle_result();
    assert_eq!(fs::read_to_string(&target).unwrap(), on_disk(FCP7_RESULT));
    assert!(h.app.tools.nle.unsaved.is_none() && !h.app.tools.nle.busy);
    assert_eq!(info_dialog(&h).0, "dlg_success");
    assert_eq!(h.picks.lock().unwrap().save_calls[1].0, "Phim Đầu.xml", "lần huỷ trước chưa ghi gì nên tên không đổi");
    let shown = h.render(3);
    assert_lacks(&shown, text("msg_lr_unsaved"), "thông báo chưa lưu sau khi đã lưu");
    h.settle(100);
    assert_eq!(h.server.requests_to("/capcut_to_fcp7.php").len(), 1);
    assert_eq!(h.server.requests_to("/log_usage.php").len(), 1);

    // Không còn gì để lưu: nút lưu lại không làm gì.
    h.app.dialog = None;
    h.app.save_nle_result();
    assert_eq!(h.picks.lock().unwrap().save_calls.len(), 2);
    assert_eq!(h.app.dialog, None);
}

#[test]
fn nle_cancelling_the_folder_dialog_keeps_the_paid_capcut_project_so_it_can_be_saved_again() {
    let mut h = logged_in("nle_cancel_cc", json!({"nle": 5}));
    let (dir, _file) = fcp7_box(&mut h);
    h.set_script(|s| s.fcp7_to_capcut = ok_nle(&capcut_result(), 9, 3));

    h.app.click_nle_convert();
    h.pump_until("kết quả chờ lưu", |a| a.tools.nle.unsaved.is_some() && !a.tools.nle.busy);
    h.pump_until_requests("log_usage", |r| r.iter().any(|x| x.path == "/log_usage.php"));
    assert_eq!(h.app.dialog, None);
    match &h.app.tools.nle.unsaved {
        Some(NleUnsaved::CapCut { timeline, .. }) => assert_eq!(timeline, "Reel 3 Final"),
        other => panic!("cần kết quả CapCut chờ lưu, thấy {other:?}"),
    }
    assert_eq!(h.app.session.account().gold, 9, "phí đã bị trừ");

    h.app.page = Page::Nle;
    let shown = h.render(3);
    assert_has(&shown, text("btn_lr_save_again"), "nút lưu lại");

    // Chọn thư mục xuất lần nữa (thư mục chưa có thì được tạo): ghi project mà không gọi server.
    let out = dir.path().join("Chua").join("Co");
    h.picks.lock().unwrap().folders.push_back(Some(out.clone()));
    h.app.save_nle_result();
    assert!(out.join("Reel 3 Final").join("draft_content.json").is_file());
    assert!(h.app.tools.nle.unsaved.is_none() && !h.app.tools.nle.busy);
    assert_eq!(info_dialog(&h).0, "dlg_success");
    assert_eq!(h.picks.lock().unwrap().folder_calls.len(), 2);
    h.settle(100);
    assert_eq!(h.server.requests_to("/fcp7_to_capcut.php").len(), 1);
    assert_eq!(h.server.requests_to("/log_usage.php").len(), 1);
}

#[test]
fn nle_save_failures_are_reported_and_the_result_is_kept() {
    let mut h = logged_in("nle_save_fail", json!({"nle": 5}));
    let b = capcut_box(&mut h, |media| json!([{"id": "v1", "path": media}]));
    h.set_script(|s| s.capcut_to_fcp7 = ok_nle(FCP7_RESULT, 7, 5));
    h.app.tools.nle.relink = false;

    // XML: thư mục đích không tồn tại nên không ghi được.
    queue_save(&h, b.root.path().join("khong_co").join("Phim.xml"));
    h.app.click_nle_convert();
    finish_nle(&mut h, 1);
    let (title, body) = info_dialog(&h);
    assert_eq!(title, "dlg_error");
    assert!(body.starts_with("[Errno 2] No such file or directory: '"), "{body}");
    let mut expected = sidecar_clip_log();
    expected.push((LogKind::Error, format!("❌ {body}")));
    assert_eq!(log_of(&h.app.tools.nle.log), expected);
    assert!(h.app.tools.nle.unsaved.is_some(), "kết quả đã trả phí phải được giữ lại");
    assert!(!h.app.tools.nle.busy);

    h.app.dialog = None;
    let good = b.root.path().join("Good.xml");
    queue_save(&h, good.clone());
    h.app.save_nle_result();
    assert_eq!(fs::read_to_string(&good).unwrap(), on_disk(FCP7_RESULT));
    assert!(h.app.tools.nle.unsaved.is_none());
    assert_eq!(h.server.requests_to("/capcut_to_fcp7.php").len(), 1);

    // FCP7 → CapCut: thư mục xuất thật ra là một file nên không tạo được project ("Lỗi file").
    let (dir, _file) = fcp7_box(&mut h);
    h.set_script(|s| s.fcp7_to_capcut = ok_nle(&capcut_result(), 9, 3));
    let not_a_folder = dir.path().join("la_file");
    write(&not_a_folder, "x");
    h.picks.lock().unwrap().folders.push_back(Some(not_a_folder));
    h.app.dialog = None;
    h.app.click_nle_convert();
    finish_nle(&mut h, 2);
    let (title, body) = info_dialog(&h);
    assert_eq!(title, "dlg_file_error");
    assert!(body.starts_with(&fill(text("msg_nle_save_error"), &[("e", "")])), "{body}");
    assert!(matches!(h.app.tools.nle.unsaved, Some(NleUnsaved::CapCut { .. })));
    assert!(!h.app.tools.nle.busy);
}

#[test]
fn nle_start_validates_the_form_in_the_order_python_does_before_anything_is_sent() {
    let mut h = logged_in("nle_input", json!({"nle": 5}));
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("Edit.xml");
    write(&file, "<xmeml/>");
    let missing = dir_text(&dir.path().join("khong_co"));

    // (nguồn, đích, ô đường dẫn, thông báo lỗi mong đợi)
    let cases = [
        (NleApp::CapCut, NleApp::Fcp7, String::new(), "msg_nle_err_path"),
        (NleApp::CapCut, NleApp::Fcp7, "   ".to_string(), "msg_nle_err_path"),
        (NleApp::CapCut, NleApp::Fcp7, missing.clone(), "msg_nle_err_cc"),
        (NleApp::CapCut, NleApp::Fcp7, dir_text(&file), "msg_nle_err_cc"),
        (NleApp::Fcp7, NleApp::CapCut, String::new(), "msg_nle_err_path"),
        (NleApp::Fcp7, NleApp::CapCut, missing, "msg_nle_err_xml"),
        (NleApp::Fcp7, NleApp::CapCut, dir_text(dir.path()), "msg_nle_err_xml"),
    ];
    for (source, dest, path, key) in cases {
        h.app.dialog = None;
        let nle = &mut h.app.tools.nle;
        nle.set_source(source);
        nle.set_dest(dest);
        nle.path = path;
        h.app.click_nle_convert();
        assert_eq!(info_dialog(&h), ("dlg_error", text(key).to_string()), "{key}");
        assert!(!h.app.tools.nle.busy);
    }

    // Chiều chưa hỗ trợ: thông báo nêu mã chiều, sau khi đã kiểm tra ô đường dẫn không trống.
    h.app.dialog = None;
    let nle = &mut h.app.tools.nle;
    nle.set_source(NleApp::Resolve);
    nle.set_dest(NleApp::CapCut);
    nle.path = String::new();
    h.app.click_nle_convert();
    assert_eq!(info_dialog(&h), ("dlg_error", text("msg_nle_err_path").to_string()));
    h.app.dialog = None;
    h.app.tools.nle.path = dir_text(&file);
    h.app.click_nle_convert();
    let mode = nle_core::mode_code(NleApp::Resolve, NleApp::CapCut);
    assert_eq!(info_dialog(&h), ("dlg_error", fill(text("msg_nle_unsupported"), &[("mode", &mode)])));

    // Cùng một phần mềm ở hai bên: im lặng như Python.
    h.app.dialog = None;
    let nle = &mut h.app.tools.nle;
    nle.set_source(NleApp::CapCut);
    nle.set_dest(NleApp::CapCut);
    nle.path = dir_text(dir.path());
    h.app.click_nle_convert();
    assert!(h.app.dialog.is_none() && !h.app.tools.nle.busy);

    // Lỗi đọc đầu vào ở việc nền: hộp thoại lỗi, không gửi gì lên server.
    let cc = |h: &mut Harness| {
        let nle = &mut h.app.tools.nle;
        nle.set_source(NleApp::CapCut);
        nle.set_dest(NleApp::Fcp7);
        nle.path = dir_text(dir.path());
        nle.relink = false;
    };
    cc(&mut h);
    h.app.dialog = None;
    h.app.click_nle_convert();
    h.pump_until("hộp thoại lỗi", |a| a.dialog.is_some());
    let (title, body) = info_dialog(&h);
    assert_eq!(title, "dlg_error");
    assert!(
        body.starts_with("[Errno 2] No such file or directory: ") && body.contains("draft_meta_info.json"),
        "{body}"
    );

    write(&dir.path().join("draft_meta_info.json"), "{}");
    write(&dir.path().join("draft_content.json"), "[]");
    h.app.dialog = None;
    h.app.click_nle_convert();
    h.pump_until("hộp thoại lỗi", |a| a.dialog.is_some());
    assert_eq!(info_dialog(&h), ("dlg_error", "'list' object has no attribute 'get'".to_string()));
    assert!(!h.app.tools.nle.busy);

    // File XML không phải UTF-8.
    fs::write(&file, b"ab\xff\xfe").unwrap();
    let nle = &mut h.app.tools.nle;
    nle.set_source(NleApp::Fcp7);
    nle.set_dest(NleApp::CapCut);
    nle.path = dir_text(&file);
    h.app.dialog = None;
    h.app.click_nle_convert();
    h.pump_until("hộp thoại lỗi", |a| a.dialog.is_some());
    assert_eq!(
        info_dialog(&h),
        ("dlg_error", "'utf-8' codec can't decode byte 0xff in position 2: invalid start byte".to_string())
    );

    h.settle(100);
    assert!(h.server.requests_to("/capcut_to_fcp7.php").is_empty());
    assert!(h.server.requests_to("/fcp7_to_capcut.php").is_empty());
    assert!(h.server.requests_to("/log_usage.php").is_empty());
    assert_eq!(h.app.session.account().gold, 12);
}

#[test]
fn nle_relink_asks_once_remembers_the_folder_and_carries_on_when_cancelled() {
    let mut h = logged_in("nle_relink", json!({"nle": 5}));
    let b = capcut_box(&mut h, |_| {
        json!([
            {"id": "v1", "path": "C:/Gone/C0001.MP4"},
            {"id": "v2", "path": "C:/Gone/C0001.MP4"},
            {"id": "v3", "path": "C:/Gone/C0002.MP4"},
        ])
    });
    assert!(h.app.tools.nle.relink, "relink bật sẵn như Python");
    let found = b.media("C0001.MP4");

    // Lần 1: C0001.MP4 mất; người dùng chỉ file thật. Cả ba vật liệu cùng thư mục gốc nên chỉ hỏi một lần.
    h.picks.lock().unwrap().files.push_back(Some(found.clone()));
    queue_save(&h, b.root.path().join("One.xml"));
    h.app.click_nle_convert();
    finish_nle(&mut h, 1);
    let title = format!("{}C0001.MP4{}C:/Gone/C0001.MP4", text("msg_nle_not_found"), text("msg_nle_orig_path"));
    let ask = FileCall { title: Some(title.replace('\n', " ")), file_name: Some("C0001.MP4".into()), types: vec![] };
    assert_eq!(h.picks.lock().unwrap().file_calls, [ask]);
    let first = timecode_map(&h.server.requests_to("/capcut_to_fcp7.php")[0]);
    let (v1, v2, v3) = (&first["v1"], &first["v2"], &first["v3"]);
    assert_eq!(v1["resolved_path"], json!(dir_text(&found)));
    assert_eq!((v1["tc"].as_str(), v1["src_tc"].as_str()), (Some("00:01:00:00"), Some("sidecar")));
    assert_eq!(v2, v1);
    // Thư mục `C:/Gone` đã được gắn với thư mục chứa file vừa chỉ: `C0002.MP4` tìm thấy ở đó mà không cần hỏi.
    assert_eq!(v3["resolved_path"], json!(dir_text(&b.media("C0002.MP4"))));
    assert_eq!(info_dialog(&h).0, "dlg_success");

    // Lần 2: bộ nhớ relink sống qua các lần chuyển đổi nên không hỏi lại, kết quả quét giống hệt.
    h.app.dialog = None;
    queue_save(&h, b.root.path().join("Two.xml"));
    h.app.click_nle_convert();
    finish_nle(&mut h, 2);
    assert_eq!(h.picks.lock().unwrap().file_calls.len(), 1);
    assert_eq!(timecode_map(&h.server.requests_to("/capcut_to_fcp7.php")[1]), first);

    // Lần 3: file khác ở nơi khác và người dùng huỷ hộp chọn: vẫn chuyển đổi, gửi đường dẫn gốc.
    set_videos(&b, json!([{"id": "v9", "path": "D:/Other/clip.mov"}]));
    h.app.dialog = None;
    queue_save(&h, b.root.path().join("Three.xml"));
    h.app.click_nle_convert();
    finish_nle(&mut h, 3);
    let calls = h.picks.lock().unwrap().file_calls.clone();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[1].file_name.as_deref(), Some("clip.mov"));
    assert_eq!(
        timecode_map(&h.server.requests_to("/capcut_to_fcp7.php")[2])["v9"]["resolved_path"],
        "D:/Other/clip.mov"
    );
    assert_eq!(info_dialog(&h).0, "dlg_success");

    // Lần 4: tắt relink thì không hỏi gì dù file mất.
    set_videos(&b, json!([{"id": "v8", "path": "E:/Else/where.mov"}]));
    h.app.tools.nle.relink = false;
    h.app.dialog = None;
    queue_save(&h, b.root.path().join("Four.xml"));
    h.app.click_nle_convert();
    finish_nle(&mut h, 4);
    assert_eq!(h.picks.lock().unwrap().file_calls.len(), 2);
    assert_eq!(
        timecode_map(&h.server.requests_to("/capcut_to_fcp7.php")[3])["v8"]["resolved_path"],
        "E:/Else/where.mov"
    );
}

#[test]
fn nle_browse_picks_a_folder_or_a_file_by_source_and_autofills_the_capcut_settings() {
    let mut h = logged_in("nle_browse", json!({}));
    let b = capcut_box(&mut h, |_| json!([]));
    let content = json!({"fps": 29.97, "is_drop_frame_timecode": true, "materials": {}});
    write(&b.project().join("draft_content.json"), &content.to_string());
    h.app.tools.nle.path = "cũ".into();
    let settings = |h: &Harness| (h.app.tools.nle.fps.clone(), h.app.tools.nle.df_ndf);

    // Huỷ hộp chọn: ô và hai cài đặt giữ nguyên.
    h.app.browse_nle();
    assert_eq!(h.app.tools.nle.path, "cũ");
    assert_eq!(settings(&h), ("30".to_string(), nle_core::NDF));

    // Chọn thư mục project (đường dẫn lộn xộn được chuẩn hoá): FPS và DF/NDF điền theo file của project.
    let messy = b.root.path().join("Media").join("..").join("Project");
    h.picks.lock().unwrap().folders.push_back(Some(messy));
    h.app.browse_nle();
    assert_eq!(h.app.tools.nle.path, dir_text(&b.project()));
    assert_eq!(settings(&h), ("29.97".to_string(), nle_core::DF));
    // Cả lần huỷ lẫn lần chọn đều mở hộp chọn thư mục với cùng tiêu đề, không chỉ định thư mục mở sẵn.
    let asked = (text("title_pick_capcut").to_string(), String::new());
    assert_eq!(h.picks.lock().unwrap().folder_calls, [asked.clone(), asked]);

    // Thư mục không phải project CapCut: ô đường dẫn đổi nhưng hai cài đặt giữ nguyên (Python bỏ qua lỗi im lặng).
    let empty = tempfile::tempdir().unwrap();
    h.picks.lock().unwrap().folders.push_back(Some(empty.path().to_path_buf()));
    h.app.browse_nle();
    assert_eq!(h.app.tools.nle.path, dir_text(empty.path()));
    assert_eq!(settings(&h), ("29.97".to_string(), nle_core::DF));

    // Nguồn FCP7: hộp chọn file có bộ lọc XML trước "tất cả file".
    let nle = &mut h.app.tools.nle;
    nle.set_source(NleApp::Fcp7);
    nle.set_dest(NleApp::CapCut);
    let messy = b.root.path().join("Project").join("..").join("Edit.xml");
    h.picks.lock().unwrap().files.push_back(Some(messy));
    h.app.browse_nle();
    assert_eq!(h.app.tools.nle.path, dir_text(&b.root.path().join("Edit.xml")));
    let everything = (text("lbl_all_files"), &["*"][..]);
    let xml = types(&[(text("lbl_xml_files"), &["xml"]), everything]);
    assert_eq!(h.picks.lock().unwrap().file_calls, [FileCall { title: None, file_name: None, types: xml }]);

    // Phần mềm nguồn khác: chỉ có "tất cả file".
    h.app.tools.nle.set_source(NleApp::Resolve);
    h.picks.lock().unwrap().files.push_back(Some(b.root.path().join("any.drp")));
    h.app.browse_nle();
    assert_eq!(h.app.tools.nle.path, dir_text(&b.root.path().join("any.drp")));
    assert_eq!(h.picks.lock().unwrap().file_calls[1].types, types(&[everything]));
    // Chọn phần mềm khác thì ô đường dẫn bị xoá.
    h.app.tools.nle.set_source(NleApp::Fcp7);
    assert!(h.app.tools.nle.path.is_empty());
}

#[test]
fn nle_page_shows_the_controls_of_the_chosen_direction_and_the_state_of_the_run() {
    let mut h = logged_in("nle_page", json!({"nle": 5}));
    h.app.page = Page::Nle;

    // CapCut → FCP7 (mặc định): giải thích chiều này, FPS, DF/NDF, relink và nút chạy.
    let shown = h.render(3);
    for key in ["lbl_nle_hint_capcut", "lbl_nle_fps", "lbl_nle_tc", "chk_nle_relink", "btn_nle_run"] {
        assert_has(&shown, text(key), key);
    }
    for app in ["CapCut", "FCP7/Premiere (XML)"] {
        assert_has(&shown, app, "hộp chọn phần mềm");
    }
    assert_lacks(&shown, text("lbl_nle_hint"), "lời giải thích của chiều FCP7 → CapCut");
    assert_lacks(&shown, text("lbl_working"), "chữ đang xử lý khi rảnh");

    // Đang chạy: "Đang xử lý...".
    h.app.tools.nle.busy = true;
    assert_has(&h.render(2), text("lbl_working"), "chữ đang xử lý");
    h.app.tools.nle.busy = false;

    // FCP7 → CapCut: không có thông số FPS, DF/NDF, relink.
    let nle = &mut h.app.tools.nle;
    nle.set_source(NleApp::Fcp7);
    nle.set_dest(NleApp::CapCut);
    let shown = h.render(3);
    assert_has(&shown, text("lbl_nle_hint"), "lời giải thích của chiều FCP7 → CapCut");
    assert_has(&shown, text("btn_nle_run"), "nút chạy");
    for key in ["lbl_nle_hint_capcut", "lbl_nle_fps", "lbl_nle_tc", "chk_nle_relink"] {
        assert_lacks(&shown, text(key), key);
    }

    // Chiều chưa hỗ trợ (và cùng một phần mềm hai bên): chỉ có lời "sắp hỗ trợ" nêu hai phần mềm, không có nút chạy.
    for (source, dest, pair) in [
        (NleApp::Resolve, NleApp::CapCut, "DaVinci Resolve ➔ CapCut"),
        (NleApp::CapCut, NleApp::CapCut, "CapCut ➔ CapCut"),
    ] {
        let nle = &mut h.app.tools.nle;
        nle.set_source(source);
        nle.set_dest(dest);
        let shown = h.render(3);
        assert_has(&shown, text("lbl_nle_coming_soon").trim(), "lời sắp hỗ trợ");
        assert_has(&shown, pair, "tên hai phần mềm");
        assert_lacks(&shown, text("btn_nle_run"), "nút chạy ở chiều chưa hỗ trợ");
    }
}

#[test]
fn nle_does_nothing_for_guests_and_while_an_update_is_required() {
    // Khách: chỉ có thông báo nhanh "cần đăng nhập".
    let mut h = Harness::new("nle_guest", Setup::default(), Script::default());
    h.pump_sync_done();
    let _b = capcut_box(&mut h, |_| json!([]));
    h.app.click_nle_convert();
    assert!(!h.app.tools.nle.busy);
    assert_eq!(h.app.toast.as_ref().map(|t| t.text.as_str()), Some(text("msg_login_req")));
    assert!(h.app.dialog.is_none());
    h.settle(100);
    assert!(h.server.requests_to("/capcut_to_fcp7.php").is_empty());

    // Bị khoá cập nhật: mở hộp thoại cập nhật.
    let script = Script {
        config: json!({"latest_version": "9.9", "update_url": "https://example.com/dl", "notifications": []})
            .to_string(),
        ..Script::default()
    };
    let mut h = Harness::new("nle_lock", saved_setup(), script);
    h.pump_until("khoá cập nhật", |a| a.session.must_update() && !a.sync_busy);
    let _b = capcut_box(&mut h, |_| json!([]));
    h.app.click_nle_convert();
    assert_eq!(h.app.dialog, Some(Dialog::UpdateAvailable));
    assert!(!h.app.tools.nle.busy);
    h.settle(100);
    assert!(h.server.requests_to("/capcut_to_fcp7.php").is_empty());
}

// ----- Dùng chung cho các công cụ chuyển đổi -------------------------------------------------------------------------

/// Một thư mục nguồn dùng được cho `mode` của tab Preset (đã chọn chế độ và điền ô thư mục nguồn). Giữ giá trị trả về
/// còn sống trong lúc test thì thư mục còn tồn tại.
fn any_preset_box(h: &mut Harness, mode: PresetMode) -> tempfile::TempDir {
    match mode.batch_mode() {
        None => lr_box(h, &["A.xmp"]),
        Some(engine) => preset_box(h, mode, &[&format!("A{}", engine.source_ext())]).root,
    }
}

#[test]
fn convert_tools_do_nothing_for_guests_and_while_an_update_is_required() {
    // Khách: chỉ có thông báo nhanh "cần đăng nhập".
    let mut h = Harness::new("conv_guest", Setup::default(), Script::default());
    h.pump_sync_done();
    for mode in PresetMode::ALL {
        let _dir = any_preset_box(&mut h, mode);
        h.app.toast = None;
        h.app.click_preset_start();
        assert!(!h.app.tools.preset.busy, "{mode:?}");
        assert_eq!(h.app.toast.as_ref().map(|t| t.text.as_str()), Some(text("msg_login_req")), "{mode:?}");
        assert!(h.app.dialog.is_none(), "{mode:?}");
    }
    let b = c1x_box(&mut h, &["A.cos"]);
    h.picks.lock().unwrap().folders.push_back(Some(b.out()));
    h.app.toast = None;
    h.app.click_c1x_start();
    assert!(!h.app.tools.c1x.busy);
    assert_eq!(h.app.toast.as_ref().map(|t| t.text.as_str()), Some(text("msg_login_req")));
    assert!(h.app.dialog.is_none());
    assert!(h.picks.lock().unwrap().folder_calls.is_empty(), "chưa đăng nhập thì không hỏi thư mục xuất");
    h.settle(100);
    for path in ["/lr_xmp_to_c1.php", "/c1_to_xmp.php", "/deduct_balance.php", "/log_usage.php"] {
        assert!(h.server.requests_to(path).is_empty(), "{path}");
    }

    // Bị khoá cập nhật: mở hộp thoại cập nhật.
    let script = Script {
        config: json!({"latest_version": "9.9", "update_url": "https://example.com/dl", "notifications": []})
            .to_string(),
        ..Script::default()
    };
    let mut h = Harness::new("conv_lock", saved_setup(), script);
    h.pump_until("khoá cập nhật", |a| a.session.must_update() && !a.sync_busy);
    for mode in PresetMode::ALL {
        let _dir = any_preset_box(&mut h, mode);
        h.app.dialog = None;
        h.app.click_preset_start();
        assert_eq!(h.app.dialog, Some(Dialog::UpdateAvailable), "{mode:?}");
    }
    let b = c1x_box(&mut h, &["A.cos"]);
    h.picks.lock().unwrap().folders.push_back(Some(b.out()));
    h.app.dialog = None;
    h.app.click_c1x_start();
    assert_eq!(h.app.dialog, Some(Dialog::UpdateAvailable));
    assert!(!h.app.tools.preset.busy && !h.app.tools.c1x.busy);
    assert!(h.picks.lock().unwrap().folder_calls.is_empty());
    h.settle(100);
    for path in ["/lr_xmp_to_c1.php", "/c1_to_xmp.php", "/deduct_balance.php", "/log_usage.php"] {
        assert!(h.server.requests_to(path).is_empty(), "{path}");
    }
}

#[test]
fn browse_buttons_use_the_python_filters_and_normalise_the_chosen_path() {
    let mut h = logged_in("browse_file", json!({}));
    let dir = tempfile::tempdir().unwrap();

    // Huỷ hộp chọn: ô giữ nguyên.
    h.app.tools.c1x.template = "cũ".into();
    h.app.browse_file(BrowseTarget::C1xTemplate);
    assert_eq!(h.app.tools.c1x.template, "cũ");

    // Chọn file: ô nhận đường dẫn đã chuẩn hoá. Chỉ còn một ô file (XMP mẫu của tab C1 → XMP Mix) với bộ lọc .xmp.
    let messy = dir.path().join("a").join("..").join("mau.xmp");
    h.picks.lock().unwrap().files.push_back(Some(messy));
    h.app.browse_file(BrowseTarget::C1xTemplate);
    assert_eq!(h.app.tools.c1x.template, dir_text(&dir.path().join("mau.xmp")));

    let everything = (text("lbl_all_files"), &["*"][..]);
    let xmp = types(&[(text("lbl_xmp_files"), &["xmp"]), everything]);
    assert_eq!(
        h.picks.lock().unwrap().file_calls,
        [
            FileCall { title: None, file_name: None, types: xmp.clone() },
            FileCall { title: None, file_name: None, types: xmp },
        ]
    );

    // Thư mục nguồn của hai tab dùng hộp chọn thư mục như các tab khác, cũng được chuẩn hoá; huỷ thì giữ nguyên.
    let messy_dir = dir.path().join("a").join("..");
    for target in [BrowseTarget::C1xFolder, BrowseTarget::PresetFolder] {
        h.picks.lock().unwrap().folders.push_back(Some(messy_dir.clone()));
        h.app.browse_dir(target);
    }
    assert_eq!(h.app.tools.c1x.folder, dir_text(dir.path()));
    assert_eq!(h.app.tools.preset.folder, dir_text(dir.path()));
    h.app.browse_dir(BrowseTarget::PresetFolder);
    assert_eq!(h.app.tools.preset.folder, dir_text(dir.path()));
    // Ô file mẫu không có hộp chọn thư mục.
    h.app.browse_dir(BrowseTarget::C1xTemplate);
    assert_eq!(h.app.tools.c1x.template, dir_text(&dir.path().join("mau.xmp")));
}

#[test]
fn c1x_mix_page_has_a_single_flow_and_shows_progress_while_busy() {
    let mut h = logged_in("conv_pages", json!({}));

    h.app.page = Page::C1Xmp;
    let idle = h.render(3);
    // Một luồng duy nhất: mô tả luồng, thư mục nguồn, file XMP mẫu, thông số và nút bắt đầu; không có thanh chọn chế độ.
    for key in
        ["lbl_c1x_flow", "lbl_c1x_folder", "lbl_c1x_template", "lbl_c1x_params", "chk_c1x_rotation", "btn_c1x_convert"]
    {
        assert_has(&idle, text(key), key);
    }
    for key in ["lbl_c1x_mode", "mode_preset_lrc1", "mode_preset_c1c1", "mode_preset_lrlr", "lbl_preset_folder"] {
        assert_lacks(&idle, text(key), key);
    }
    assert_lacks(&idle, text("btn_convert_lr"), "nút của tab Preset");
    assert_lacks(&idle, text("lbl_working"), "chữ đang xử lý khi rảnh");

    // Đang đọc file: "Đang xử lý..."; đọc xong và đang gửi: nêu số file.
    h.app.tools.c1x.busy = true;
    let shown = h.render(2);
    assert_has(&shown, text("lbl_working"), "chữ đang xử lý");
    h.app.tools.c1x.sending = Some(3);
    let shown = h.render(2);
    assert_has(&shown, &fill(text("msg_c1x_sending"), &[("n", "3")]), "chữ đang gửi n file");
    h.app.tools.c1x.busy = false;
    h.app.tools.c1x.sending = None;

    // Tab Preset đang chạy không làm tab Mix hiện chữ đang xử lý (hai tab có trạng thái riêng).
    h.app.tools.preset.busy = true;
    let shown = h.render(2);
    assert_lacks(&shown, text("lbl_working"), "chữ đang xử lý của tab Preset trên tab Mix");
}

// ----- Cài đặt ---------------------------------------------------------------------------------------------------

/// Các khối màu `fill` bo góc `radius` ở vùng nội dung (bên phải thanh bên), từ trên xuống.
fn content_blocks(out: &egui::FullOutput, fill: egui::Color32, radius: u8) -> Vec<Rect> {
    fn walk(shape: &egui::epaint::Shape, fill: egui::Color32, radius: u8, acc: &mut Vec<Rect>) {
        match shape {
            egui::epaint::Shape::Vec(list) => list.iter().for_each(|s| walk(s, fill, radius, acc)),
            egui::epaint::Shape::Rect(r) if r.fill == fill && r.corner_radius == egui::CornerRadius::same(radius) => {
                acc.push(r.rect);
            }
            _ => {}
        }
    }
    let mut blocks = Vec::new();
    for clipped in &out.shapes {
        walk(&clipped.shape, fill, radius, &mut blocks);
    }
    blocks.retain(|rect| rect.min.x > SIDEBAR_WIDTH);
    blocks.sort_by(|a, b| a.min.y.total_cmp(&b.min.y));
    blocks
}

/// Như `find_text` nhưng chỉ xét vùng nội dung: email, Gold và Xu cũng hiện ở thanh bên.
fn find_content_text(out: &egui::FullOutput, label: &str) -> (egui::Pos2, Option<Rect>) {
    fn collect(shape: &egui::epaint::Shape, label: &str, acc: &mut Vec<(egui::Pos2, Option<Rect>)>) {
        match shape {
            egui::epaint::Shape::Vec(list) => list.iter().for_each(|s| collect(s, label, acc)),
            egui::epaint::Shape::Text(t) if t.galley.text() == label => {
                acc.push((t.pos, Some(shape.visual_bounding_rect()).filter(|rect| rect.is_finite())));
            }
            _ => {}
        }
    }
    let mut found = Vec::new();
    for clipped in &out.shapes {
        collect(&clipped.shape, label, &mut found);
    }
    found
        .into_iter()
        .find(|(pos, _)| pos.x > SIDEBAR_WIDTH)
        .unwrap_or_else(|| panic!("không thấy chữ {label:?} ở vùng nội dung"))
}

/// Tâm dọc của một dòng chữ; chữ Hán không có nét vẽ trong bộ font của test (xem `find_text`) nên lấy gần đúng từ gốc chữ.
fn center_y((pos, rect): (egui::Pos2, Option<Rect>)) -> f32 {
    rect.map_or(pos.y + 8.0, |rect| rect.center().y)
}

/// Trang Cài đặt gom thành một cột gọn ở mọi ngôn ngữ và cỡ cửa sổ, cả khi chưa đăng nhập: đúng hai thẻ chồng lên nhau, cùng
/// mép trái và mép phải, không rộng hơn cột tối đa, và mọi chữ nằm trong thẻ. Khi đã đăng nhập: cột nhãn thẳng hàng giữa hai
/// thẻ (Email, Gold, Xu, hạn của Xu, Ngôn ngữ, Giao diện, Hệ thống), giá trị và điều khiển thẳng một mép, hai thanh chọn cùng
/// bề rộng, mỗi nhãn cùng hàng với điều khiển của nó, hai ô tick của "Hệ thống" xếp dưới một nhãn, dòng phiên bản nằm cuối thẻ
/// tuỳ chọn, và cả trang vừa khung cửa sổ nhỏ nhất (900x620) mà không phải cuộn.
#[test]
fn the_settings_page_is_one_tidy_column_in_every_language_and_window() {
    for lang in Lang::ALL {
        for guest in [false, true] {
            let state = if guest { "khách" } else { "đã đăng nhập" };
            let name = format!("settings_column_{}_{guest}", lang.code());
            let setup = Setup { lang, ..Setup::default() };
            let mut h = if guest {
                Harness::new(&name, setup, Script::default())
            } else {
                logged_in_with(&name, setup, "me@example.com", 12, 3)
            };
            h.app.page = Page::Settings;
            let pal = h.app.pal;
            for (width, height) in [(1120.0, 740.0), (900.0, 620.0)] {
                let what = format!("{}/{state}/{width}x{height}", lang.code());
                let out = render_at_size(&mut h, width, height);

                // Một cột, hai thẻ.
                let cards = content_blocks(&out, pal.surface, 14);
                assert_eq!(cards.len(), 2, "{what}: trang có đúng hai thẻ: {cards:?}");
                let (top, bottom) = (cards[0], cards[1]);
                assert!(
                    (top.min.x - bottom.min.x).abs() < 0.5 && (top.max.x - bottom.max.x).abs() < 0.5,
                    "{what}: hai thẻ phải cùng mép trái và mép phải: {top:?} / {bottom:?}"
                );
                assert!(bottom.min.y > top.max.y, "{what}: thẻ tuỳ chọn nằm dưới thẻ đầu: {top:?} / {bottom:?}");
                let cap = if guest { SETTINGS_GUEST_COLUMN_WIDTH } else { SETTINGS_COLUMN_WIDTH };
                assert!(top.width() <= cap + 0.5, "{what}: thẻ không được rộng hơn cột tối đa {cap}: {top:?}");
                if width > 1000.0 {
                    assert!(
                        (top.width() - cap).abs() < 0.5,
                        "{what}: cửa sổ rộng thì thẻ đúng bằng cột {cap}: {top:?}"
                    );
                }
                for (text, rect) in page_texts(&out) {
                    if rect.min.y < top.min.y {
                        continue; // tiêu đề và dòng mô tả của trang, nằm trên các thẻ
                    }
                    assert!(
                        rect.min.x >= top.min.x - 0.5 && rect.max.x <= top.max.x + 0.5,
                        "{what}: chữ {text:?} tràn ra ngoài thẻ: {rect:?} / {top:?}"
                    );
                }
                if guest {
                    out.drop_without_applying_deltas();
                    continue;
                }

                // Đã đăng nhập: vừa khung, không phải cuộn.
                assert!(bottom.max.y <= height - 4.0, "{what}: trang phải vừa khung, thẻ cuối: {bottom:?}");

                // Cột nhãn thẳng hàng giữa hai thẻ.
                let at = |label: &str| find_content_text(&out, label);
                let theme_label =
                    tr(lang, "lbl_theme").trim_start_matches("🎨").trim().trim_end_matches([':', '：']).trim();
                let expire_label = tr(lang, "lbl_expire").trim().trim_end_matches([':', '：']).trim();
                let labels = [
                    "Email",
                    "Gold",
                    tr(lang, "lbl_coin_unit"),
                    expire_label,
                    tr(lang, "lbl_language"),
                    theme_label,
                    tr(lang, "lbl_system"),
                ];
                let label_x = at(labels[0]).0.x;
                for label in labels {
                    assert!((at(label).0.x - label_x).abs() < 0.6, "{what}: nhãn {label:?} lệch cột nhãn {label_x}");
                }
                // Giá trị của thẻ Tài khoản và hai thanh chọn của thẻ tuỳ chọn thẳng một mép.
                let value_x = at("me@example.com").0.x;
                assert!(value_x > label_x + 60.0, "{what}: cột giá trị nằm bên phải cột nhãn: {value_x} / {label_x}");
                for value in ["12", "2099-12-01 00:00:00"] {
                    assert!((at(value).0.x - value_x).abs() < 0.6, "{what}: giá trị {value:?} lệch cột giá trị");
                }
                let bars: Vec<Rect> = content_blocks(&out, pal.input_bg, 10)
                    .into_iter()
                    .filter(|bar| (bar.height() - 34.0).abs() < 0.5)
                    .collect();
                assert_eq!(bars.len(), 2, "{what}: hai thanh chọn Ngôn ngữ và Giao diện: {bars:?}");
                for bar in &bars {
                    assert!(
                        (bar.min.x - value_x).abs() < 1.5,
                        "{what}: thanh chọn lệch cột giá trị: {bar:?} / {value_x}"
                    );
                }
                assert!(
                    (bars[0].width() - bars[1].width()).abs() < 0.5 && (bars[0].max.x - bars[1].max.x).abs() < 0.5,
                    "{what}: hai thanh chọn cùng bề rộng: {bars:?}"
                );
                // Mỗi nhãn cùng hàng với điều khiển của nó.
                for (label, bar) in [(tr(lang, "lbl_language"), bars[0]), (theme_label, bars[1])] {
                    let gap = (center_y(at(label)) - bar.center().y).abs();
                    assert!(gap < 4.0, "{what}: nhãn {label:?} phải cùng hàng với thanh chọn (lệch {gap}): {bar:?}");
                }

                // "Hệ thống": hai ô tick xếp dưới một nhãn, nhãn cùng hàng với ô đầu.
                let (system, autostart, tray) =
                    (at(tr(lang, "lbl_system")), at(tr(lang, "chk_autostart")), at(tr(lang, "chk_tray")));
                assert!(
                    (center_y(system) - center_y(autostart)).abs() < 4.0,
                    "{what}: nhãn Hệ thống cùng hàng với ô tick đầu: {system:?} / {autostart:?}"
                );
                assert!(
                    tray.0.y > autostart.0.y + 14.0 && (tray.0.x - autostart.0.x).abs() < 0.6,
                    "{what}: ô tick thứ hai nằm ngay dưới ô thứ nhất, cùng cột: {autostart:?} / {tray:?}"
                );
                assert!(autostart.0.x > value_x, "{what}: ô tick nằm ở cột giá trị: {autostart:?} / {value_x}");

                // Dòng phiên bản nằm cuối chính thẻ tuỳ chọn, thẳng cột nhãn.
                let version = at(&format!("{} {}", tr(lang, "lbl_version"), peamark_core::consts::APP_VERSION));
                assert!(
                    version.0.y > tray.0.y + 14.0,
                    "{what}: dòng phiên bản nằm dưới ô tick cuối: {version:?} / {tray:?}"
                );
                assert!(
                    version.0.y > bottom.min.y && center_y(version) < bottom.max.y,
                    "{what}: dòng phiên bản nằm trong thẻ tuỳ chọn: {version:?} / {bottom:?}"
                );
                assert!((version.0.x - label_x).abs() < 0.6, "{what}: dòng phiên bản thẳng cột nhãn: {version:?}");
                out.drop_without_applying_deltas();
            }
        }
    }
}

/// Email rất dài bị cắt ở mép thẻ Tài khoản (rê chuột để xem đủ), vẫn trên một dòng: không tràn ra ngoài thẻ hay cửa sổ và
/// không bị gãy xuống dòng làm thẻ cao thêm (trang đã đăng nhập phải còn vừa khung 900x620).
#[test]
fn a_very_long_email_is_cut_at_the_card_edge_instead_of_overflowing() {
    let email = "mot.dia.chi.email.rat.dai.de.thu.cat.bot.o.mep.the@ten-mien-phu.example-company.com";
    for lang in Lang::ALL {
        let name = format!("settings_long_email_{}", lang.code());
        let mut h = logged_in_with(&name, Setup { lang, ..Setup::default() }, email, 12345, 3);
        h.app.page = Page::Settings;
        let surface = h.app.pal.surface;
        let out = render_at_size(&mut h, 900.0, 620.0);
        let cards = content_blocks(&out, surface, 14);
        assert_eq!(cards.len(), 2, "{}: đúng hai thẻ", lang.code());
        let (pos, rect) = find_content_text(&out, email);
        let rect = rect.expect("email phải được vẽ ra");
        let card = cards[0];
        // Thẻ không được nở ra theo email (nếu không cắt thì thẻ rộng bằng cả dòng email và tràn ra ngoài cửa sổ).
        assert!(
            card.max.x <= 900.0 && card.width() <= SETTINGS_COLUMN_WIDTH + 0.5,
            "{}: thẻ Tài khoản không được nở ra theo email: {card:?}",
            lang.code()
        );
        // Email nằm trong ruột thẻ (cách mép thẻ ít nhất phần đệm 20 điểm).
        assert!(
            pos.x > card.min.x && rect.max.x <= card.max.x - 19.0,
            "{}: email phải nằm trong ruột thẻ Tài khoản: {rect:?} / {card:?}",
            lang.code()
        );
        assert!(rect.height() < 24.0, "{}: email phải nằm trên một dòng, không gãy dòng: {rect:?}", lang.code());
        assert!(cards[1].max.y <= 620.0 - 4.0, "{}: trang vẫn vừa khung: {:?}", lang.code(), cards[1]);
        out.drop_without_applying_deltas();
    }
}
