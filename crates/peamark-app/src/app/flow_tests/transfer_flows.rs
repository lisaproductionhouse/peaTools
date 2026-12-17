//! Luồng của tab Lọc file (Lọc & Sao chép): bấm BẮT ĐẦU -> kiểm tra đầu vào -> hộp chọn thư mục lưu -> việc nền -> log và
//! thanh tiến trình. Hộp chọn thư mục/file là bản giả của `Harness` (xếp hàng câu trả lời, ghi lại các lần gọi);
//! thư mục nguồn, thư mục lưu và file danh sách là thư mục thật trong thư mục tạm.

use std::{
    fs,
    path::{Path, PathBuf},
};

use peamark_core::tools::transfer::{Action, ExtFilter, MatchMode, OnConflict, QUICK_EXTS};

use super::{
    tool_flows::{dir_text, logged_in, text, write},
    *,
};
use crate::tools::{LogKind, fill, filter::ExtPick};

// ----- Công cụ phụ -----------------------------------------------------------------------------------------------

/// Thẻ nhớ giả: thư mục nguồn `src` có file của sáu đuôi RAW (`.arw .cr3 .dng .nef` có ô tick, `.cr2 .raf` phải gõ vào ô "Đuôi
/// khác"), một file `.RW2` (chỉ quét được khi gõ `rw2` vào ô đó), `notes.txt` và thư mục con `sub` (một RAW và một `.JPG`).
/// Thư mục lưu `out` chưa tồn tại.
struct Card {
    root: tempfile::TempDir,
}

impl Card {
    fn new() -> Card {
        let card = Card { root: tempfile::tempdir().unwrap() };
        for (name, body) in [
            ("DSC0001.ARW", "arw1"),
            ("DSC0002.ARW", "arw2"),
            ("DSC0003.CR3", "cr3-3"),
            ("IMG_0100.CR2", "cr2-100"),
            ("DSC0004.NEF", "nef4"),
            ("DSC0005.RAF", "raf5"),
            ("DSC0006.RW2", "rw26"),
            ("DSC0007.DNG", "dng7"),
            ("notes.txt", "ghi chu"),
            ("sub/DSC0008.ARW", "arw8"),
            ("sub/DSC0001.JPG", "jpg1"),
        ] {
            let path = card.src().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            write(&path, body);
        }
        card
    }

    fn src(&self) -> PathBuf {
        self.root.path().join("src")
    }

    fn out(&self) -> PathBuf {
        self.root.path().join("out")
    }

    /// File danh sách `name` (ghi `body`) nằm ngoài thư mục nguồn.
    fn list(&self, name: &str, body: &str) -> PathBuf {
        let path = self.root.path().join(name);
        write(&path, body);
        path
    }
}

/// Tên các file nằm thẳng trong `dir` (không đi vào thư mục con), theo thứ tự chữ.
fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap())
        .filter(|entry| entry.path().is_file())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// App đã đăng nhập, mở sẵn tab Lọc file, ô nguồn trỏ vào thẻ nhớ. Bảng giá `tools` là 3 để kiểm chứng tab vẫn miễn phí.
///
/// Các test luồng không dựa vào lựa chọn đuôi khởi đầu của tab (đã có test riêng): chúng bắt đầu từ [`six_raw`], tức sáu đuôi
/// RAW của thẻ nhớ giả.
fn ready(name: &str) -> (Harness, Card) {
    let mut h = logged_in(name, json!({"tools": 3}));
    let card = Card::new();
    h.app.page = Page::Filter;
    h.app.tools.filter.transfer.source = dir_text(&card.src());
    six_raw(&mut h);
    (h, card)
}

/// Bấm BẮT ĐẦU với hộp chọn thư mục lưu trả về `dest`, chờ việc nền xong.
fn start(h: &mut Harness, dest: &Path) {
    h.picks.lock().unwrap().folders.push_back(Some(dest.to_path_buf()));
    h.app.click_transfer_start();
    h.pump_until("Lọc & Sao chép xong", |a| !a.tools.filter.busy);
}

/// Chọn đúng các đuôi `ticked` (đuôi của `QUICK_EXTS`, viết thường kèm dấu chấm) và đuôi nhập tay `custom`; không bật "Tất cả".
fn pick_exts(h: &mut Harness, ticked: &[&str], custom: &str) {
    assert!(ticked.iter().all(|ext| QUICK_EXTS.contains(ext)), "{ticked:?} có đuôi không có ô tick");
    let pick = &mut h.app.tools.filter.transfer.exts;
    pick.all = false;
    pick.ticks = QUICK_EXTS.map(|ext| ticked.contains(&ext));
    pick.custom = custom.into();
}

/// Bốn đuôi RAW có ô tick (Sony, Canon, Adobe, Nikon), cũng là lựa chọn khởi đầu của tab.
const RAW4: [&str; 4] = [".arw", ".cr3", ".dng", ".nef"];

/// Sáu đuôi RAW của `Card::new`: bốn ô tick [`RAW4`] cộng `.cr2` và `.raf` gõ vào ô "Đuôi khác".
fn six_raw(h: &mut Harness) {
    pick_exts(h, &RAW4, "cr2, raf");
}

/// Bộ đuôi `Only` gồm đúng các đuôi này (viết hoa kèm dấu chấm, như `exts()` trả về).
fn only(exts: &[&str]) -> ExtFilter {
    ExtFilter::Only(exts.iter().map(|e| e.to_string()).collect())
}

fn log(h: &Harness) -> String {
    h.app.tools.filter.log.text()
}

fn folder_calls(h: &Harness) -> Vec<(String, String)> {
    h.picks.lock().unwrap().folder_calls.clone()
}

/// Dòng kết quả đầu tiên của một lần chạy thành công.
fn head(key: &'static str, done: usize, total: usize, dest: &Path) -> String {
    fill(text(key), &[("done", &done.to_string()), ("total", &total.to_string()), ("dest", &dir_text(dest))])
}

/// Mọi file của `Card::new` mà sáu đuôi RAW của [`six_raw`] quét tới (kể cả `sub/DSC0008.ARW` và `DSC0007.DNG`), không có `.RW2`,
/// `.JPG`, `.txt`.
const SIX_RAW_FILES: [&str; 8] = [
    "DSC0001.ARW",
    "DSC0002.ARW",
    "DSC0003.CR3",
    "DSC0004.NEF",
    "DSC0005.RAF",
    "DSC0007.DNG",
    "DSC0008.ARW",
    "IMG_0100.CR2",
];

/// Mọi file thật của `Card::new` (kể cả hai file trong `sub`): những gì "Tất cả" quét tới, theo thứ tự chữ.
const EVERY_CARD_FILE: [&str; 11] = [
    "DSC0001.ARW",
    "DSC0001.JPG",
    "DSC0002.ARW",
    "DSC0003.CR3",
    "DSC0004.NEF",
    "DSC0005.RAF",
    "DSC0006.RW2",
    "DSC0007.DNG",
    "DSC0008.ARW",
    "IMG_0100.CR2",
    "notes.txt",
];

/// Thêm vào thẻ nhớ các file rác của hệ điều hành (AppleDouble của macOS, `.DS_Store`, `Thumbs.db`, `desktop.ini`) và một
/// file tạm `.peatmp` bị bỏ lại: "Tất cả" không được quét tới chúng.
fn add_junk(card: &Card) {
    for name in ["._DSC0001.ARW", ".DS_Store", "Thumbs.db", "desktop.ini", "DSC0009.ARW.peatmp", "sub/._DSC0008.ARW"] {
        write(&card.src().join(name), "rac");
    }
}

fn no_charges(h: &mut Harness) {
    h.settle(100);
    assert!(h.server.requests_to("/deduct_balance.php").is_empty(), "tab Lọc file miễn phí: không trừ phí");
    assert!(h.server.requests_to("/log_usage.php").is_empty(), "tab Lọc file miễn phí: không ghi log sử dụng");
    assert_eq!(h.app.session.account().gold, 12);
}

// ----- Trạng thái ban đầu và giao diện ---------------------------------------------------------------------------

/// Trạng thái ban đầu của tab Lọc file: các lựa chọn an toàn, không có ô thư mục lưu, và hàng đuôi file đúng như yêu cầu
/// ("Tất cả" rồi `.arw .cr3 .dng .jpeg .mp4 .nef .png` rồi ô "Đuôi khác"; khởi đầu tick bốn đuôi RAW).
#[test]
fn transfer_has_safe_defaults_and_no_destination_field() {
    let mut h = logged_in("tr_defaults", json!({"tools": 3}));
    let st = &h.app.tools.filter.transfer;
    assert!(st.source.is_empty() && st.list.is_empty() && st.exts.custom.is_empty());
    assert_eq!(st.match_mode, MatchMode::Exact, "mặc định khớp 100% cả tên lẫn đuôi");
    assert_eq!((st.action, st.on_conflict), (Action::Copy, OnConflict::Skip), "mặc định an toàn: chép, bỏ qua");
    assert!(!st.exts.all, "mặc định chưa bật \"Tất cả\": chỉ quét bốn đuôi RAW");
    // Thứ tự ô: .arw .cr3 .dng .jpeg .mp4 .nef .png.
    assert_eq!(st.exts.ticks, [true, true, true, false, false, true, false]);
    assert!(st.recursive);
    assert_eq!(st.exts.filter(), only(&[".ARW", ".CR3", ".DNG", ".NEF"]));

    h.app.page = Page::Filter;
    let shown = h.render(3);
    // Không có ô thư mục lưu: chỉ hai nút 📁 (thư mục nguồn và thư mục làm danh sách lọc), nơi lưu chỉ được hỏi khi bấm
    // BẮT ĐẦU nên trang cũng không mở hộp chọn nào.
    let out = h.frame();
    let folder_buttons = painted_text(&out).lines().filter(|line| *line == "📁").count();
    out.drop_without_applying_deltas();
    assert_eq!(folder_buttons, 2, "chỉ ô nguồn và ô danh sách có nút chọn thư mục:\n{shown}");
    assert_has(&shown, text("lbl_tr_dest_note"), "ghi chú nơi lưu");
    assert!(h.picks.lock().unwrap().folder_calls.is_empty() && h.picks.lock().unwrap().file_calls.is_empty());
    // Hàng đuôi file: ô "Tất cả", bảy đuôi viết thường (không kèm tên hãng; không có `.cr2`, `.raf`, `.jpg`, `.rw2`: muốn quét
    // thì gõ vào ô "Đuôi khác"), và chữ gợi ý của ô nhập tay.
    assert_has(&shown, text("chk_all_exts"), "ô Tất cả");
    for ext in [".arw", ".cr3", ".dng", ".jpeg", ".mp4", ".nef", ".png"] {
        assert_has(&shown, ext, "đuôi file");
    }
    for gone in [".cr2", ".raf", ".jpg", ".rw2", "Sony", "Canon", "Fujifilm", "Nikon", "Panasonic"] {
        assert_lacks(&shown, gone, "đuôi/tên hãng đã bỏ khỏi hàng đuôi file");
    }
    assert_has(&shown, text("lbl_custom_exts"), "nhãn ô nhập đuôi khác");
    assert_has(&shown, text("ph_custom_exts"), "gợi ý của ô nhập đuôi khác");
    // Ô danh sách lọc để trống thì kiểu khớp mờ đi nhưng vẫn hiện.
    assert_has(&shown, text("opt_tr_match_exact"), "kiểu khớp 100%");
    assert_has(&shown, text("opt_tr_match_name"), "kiểu khớp chỉ tên");
}

/// Trang Lọc file chỉ còn một luồng: không còn thanh chọn chế độ và ba nút của chế độ Lọc RAW → Selects cũ, ở mọi ngôn ngữ.
#[test]
fn filter_page_has_a_single_flow_without_the_old_selects_mode() {
    for lang in Lang::ALL {
        let mut h = Harness::new(
            &format!("tr_one_flow_{}", lang.code()),
            Setup { lang, ..Setup::default() },
            Script::default(),
        );
        h.enter(Scenario::LoggedIn);
        h.app.page = Page::Filter;
        let shown = h.render(3);
        for gone in [
            "Selects",
            "THEO THƯ MỤC",
            "TỰ ĐỘNG QUÉT",
            "THEO TXT",
            "BY FOLDER",
            "AUTO SCAN",
            "BY TXT",
            "按文件夹",
            "按图像",
            "按 TXT",
            "Chế độ:",
            "Mode:",
            "模式:",
        ] {
            assert_lacks(&shown, gone, &format!("phần của chế độ cũ ({})", lang.code()));
        }
        assert_has(&shown, tr(lang, "btn_tr_start"), "nút BẮT ĐẦU");
    }
}

#[test]
fn transfer_start_button_and_browse_buttons_work_from_the_page() {
    let (mut h, card) = ready("tr_buttons");
    pick_exts(&mut h, &[], "raf"); // chỉ .raf (gõ ở ô "Đuôi khác")

    // Nút 📁 đầu tiên là của ô thư mục nguồn: hộp chọn mở sẵn ở ô nguồn hiện có, kết quả điền vào ô nguồn.
    let other = tempfile::tempdir().unwrap();
    h.render(3);
    h.picks.lock().unwrap().folders.push_back(Some(other.path().to_path_buf()));
    h.click_label("📁");
    assert_eq!(h.app.tools.filter.transfer.source, dir_text(other.path()));
    assert_eq!(folder_calls(&h), [(text("title_pick_dir").to_string(), dir_text(&card.src()))]);
    h.app.tools.filter.transfer.source = dir_text(&card.src());

    // Nút 📄 chọn file .txt làm danh sách (hộp mở file có bộ lọc .txt), nút × bỏ danh sách.
    let list = card.list("khach.txt", "DSC0005.RAF\n");
    h.picks.lock().unwrap().files.push_back(Some(list.clone()));
    h.click_label("📄");
    assert_eq!(h.app.tools.filter.transfer.list, dir_text(&list));
    {
        let picks = h.picks.lock().unwrap();
        assert_eq!(picks.file_calls.len(), 1);
        assert_eq!(picks.file_calls[0].title.as_deref(), Some(text("title_pick_txt")));
        assert_eq!(picks.file_calls[0].types[0], (text("lbl_text_files").to_string(), vec!["txt".to_string()]));
    }
    h.render(3);
    h.click_label("×");
    assert!(h.app.tools.filter.transfer.list.is_empty());

    // Danh sách là thư mục: hộp chọn có tiêu đề riêng và mở sẵn ở thư mục nguồn khi danh sách chưa phải thư mục.
    h.app.browse_dir(BrowseTarget::TransferListDir);
    assert_eq!(folder_calls(&h).last().unwrap(), &(text("title_tr_pick_list_dir").to_string(), dir_text(&card.src())));
    assert!(h.app.tools.filter.transfer.list.is_empty(), "huỷ hộp chọn thì giữ nguyên");

    // Nút BẮT ĐẦU: hỏi nơi lưu rồi chạy.
    h.render(3);
    h.picks.lock().unwrap().folders.push_back(Some(card.out()));
    h.click_label(text("btn_tr_start"));
    assert_eq!(folder_calls(&h).last().unwrap().0, text("title_tr_pick_dest"));
    h.pump_until("Lọc & Sao chép xong", |a| !a.tools.filter.busy);
    assert_eq!(names(&card.out()), ["DSC0005.RAF"]);
    assert_eq!(log(&h).lines().next(), Some(head("msg_tr_done_copy", 1, 1, &card.out()).as_str()));
}

// ----- Kiểm tra đầu vào và hộp chọn thư mục lưu ------------------------------------------------------------------

#[test]
fn transfer_start_validates_inputs_before_asking_where_to_save() {
    let (mut h, card) = ready("tr_validate");
    let missing = dir_text(&card.root.path().join("khong_co"));

    // Thư mục nguồn trống, không có thật, hoặc là một file.
    let a_file = dir_text(&card.src().join("notes.txt"));
    for source in ["", "   ", missing.as_str(), a_file.as_str()] {
        h.app.tools.filter.transfer.source = source.into();
        h.app.click_transfer_start();
        assert_eq!(log(&h), text("msg_invalid_dir"), "nguồn {source:?}");
        assert_eq!(h.app.tools.filter.log.lines()[0].kind, LogKind::Error);
        assert!(!h.app.tools.filter.busy);
    }
    h.app.tools.filter.transfer.source = format!("\"{}\"", dir_text(&card.src())); // dán từ "Copy as path": có dấu nháy
    h.app.tools.filter.transfer.exts = ExtPick::default();

    // Không đuôi nào được chọn (không tick, không nhập tay).
    h.app.tools.filter.log.clear();
    h.app.click_transfer_start();
    assert_eq!(log(&h), text("msg_no_ext"));
    h.app.tools.filter.transfer.exts.custom = " , ; ".into();
    h.app.click_transfer_start();
    assert_eq!(log(&h), text("msg_no_ext"), "chỉ có dấu phân cách thì vẫn là không có đuôi");
    h.app.tools.filter.transfer.exts.ticks = [true; QUICK_EXTS.len()];

    // Danh sách lọc không có thật.
    let missing_list = dir_text(&card.root.path().join("khong_co.txt"));
    h.app.tools.filter.transfer.list = missing_list.clone();
    h.app.click_transfer_start();
    assert_eq!(log(&h), fill(text("msg_tr_list_missing"), &[("path", &missing_list)]));
    assert_eq!(h.app.tools.filter.log.lines()[0].kind, LogKind::Error);

    // Lỗi nào cũng dừng trước khi hỏi nơi lưu và trước khi khoá nút.
    assert!(folder_calls(&h).is_empty(), "chưa đủ điều kiện thì chưa hỏi nơi lưu");
    assert!(!h.app.tools.filter.busy && h.app.tools.filter.progress.is_none());
    assert!(!card.out().exists());
    no_charges(&mut h);
}

#[test]
fn transfer_unreadable_list_files_are_reported_before_the_save_dialog() {
    let (mut h, card) = ready("tr_bad_list_file");
    let empty = card.list("rong.txt", "  \n\n\t\n");
    let binary = card.root.path().join("anh.bin");
    fs::write(&binary, b"\xff\xd8\xff\xe0\x00\x10JFIF\x00\x01\x01").unwrap();

    // File .txt không có tên nào: báo lỗi, không bao giờ hiểu là "không lọc" (sẽ chép cả thẻ nhớ).
    h.app.tools.filter.transfer.list = dir_text(&empty);
    h.app.click_transfer_start();
    assert_eq!(log(&h), text("msg_tr_list_empty"));
    assert_eq!(h.app.tools.filter.log.lines()[0].kind, LogKind::Error);

    // File nhị phân (không phải văn bản).
    h.app.tools.filter.transfer.list = dir_text(&binary);
    h.app.click_transfer_start();
    assert_eq!(log(&h), text("msg_tr_list_not_text"));

    assert!(folder_calls(&h).is_empty(), "lỗi file danh sách phải báo trước khi hỏi nơi lưu");
    assert!(!h.app.tools.filter.busy && !card.out().exists());
}

#[test]
fn transfer_asks_for_the_destination_only_on_start_and_cancel_stops_silently() {
    let (mut h, card) = ready("tr_dest_dialog");

    // Vẽ trang rồi gõ vào ô: chưa hề hỏi nơi lưu.
    h.render(3);
    assert!(folder_calls(&h).is_empty());

    // Huỷ hộp chọn thư mục lưu: dừng im lặng, không khoá nút, không log, không tạo gì.
    h.app.click_transfer_start();
    assert_eq!(
        folder_calls(&h),
        [(text("title_tr_pick_dest").to_string(), dir_text(card.root.path()))],
        "hộp mở sẵn ở thư mục chứa thư mục nguồn khi chưa có nơi lưu lần trước"
    );
    assert!(!h.app.tools.filter.busy && h.app.tools.filter.log.is_empty() && h.app.tools.filter.progress.is_none());
    assert!(h.app.tools.filter.transfer.last_dest.is_empty());
    assert!(!card.out().exists());

    // Chọn nơi lưu: chạy, và lần sau hộp chọn mở sẵn ở nơi vừa lưu.
    start(&mut h, &card.out());
    assert_eq!(names(&card.out()), SIX_RAW_FILES);
    assert_eq!(h.app.tools.filter.transfer.last_dest, dir_text(&card.out()));
    h.app.click_transfer_start(); // hộp chọn bị huỷ lần nữa
    assert_eq!(folder_calls(&h)[2], (text("title_tr_pick_dest").to_string(), dir_text(&card.out())));
    no_charges(&mut h);
}

#[test]
fn transfer_stale_validation_errors_are_cleared_once_the_inputs_are_valid() {
    let (mut h, card) = ready("tr_stale_error");
    pick_exts(&mut h, &[], "");
    h.app.click_transfer_start();
    assert_eq!(log(&h), text("msg_no_ext"));

    // Đã sửa đầu vào: lần bấm tiếp theo gỡ lỗi cũ khỏi màn hình dù hộp chọn thư mục lưu bị huỷ.
    six_raw(&mut h);
    h.app.click_transfer_start();
    assert!(h.app.tools.filter.log.is_empty(), "lỗi cũ không còn đúng thì không để lại: {}", log(&h));
    assert_eq!(folder_calls(&h).len(), 1);

    // Kết quả của một lần chạy trước thì giữ nguyên khi huỷ hộp chọn ở lần bấm sau.
    start(&mut h, &card.out());
    let before = log(&h);
    assert!(!before.is_empty());
    h.app.click_transfer_start();
    assert_eq!(log(&h), before);
}

#[test]
fn transfer_refuses_the_source_folder_as_the_destination() {
    let (mut h, card) = ready("tr_same_dir");
    for picked in [card.src(), PathBuf::from(format!("{}{}", dir_text(&card.src()), std::path::MAIN_SEPARATOR))] {
        h.app.tools.filter.log.clear();
        start(&mut h, &picked);
        assert_eq!(log(&h), text("msg_tr_same_dir"));
        assert_eq!(h.app.tools.filter.log.lines()[0].kind, LogKind::Error);
        assert!(!h.app.tools.filter.busy && h.app.tools.filter.progress.is_none());
    }
    assert_eq!(names(&card.src()).len(), 9, "không file nào bị đụng tới (9 file ở thư mục gốc của thẻ)");
    assert!(h.app.tools.filter.transfer.last_dest.is_empty(), "nơi lưu bị từ chối không được nhớ");
}

#[test]
fn transfer_guests_are_asked_to_log_in_first() {
    let mut h = Harness::new("tr_guest", Setup::default(), Script::default());
    let card = Card::new();
    h.app.page = Page::Filter;
    h.app.tools.filter.transfer.source = dir_text(&card.src());
    h.picks.lock().unwrap().folders.push_back(Some(card.out()));

    h.app.click_transfer_start();
    assert_eq!(h.app.toast.as_ref().map(|t| t.text.clone()), Some(text("msg_login_req").to_string()));
    assert!(folder_calls(&h).is_empty() && !h.app.tools.filter.busy && !card.out().exists());
}

// ----- Lọc theo danh sách ----------------------------------------------------------------------------------------

#[test]
fn transfer_copies_by_whole_name_with_a_txt_list_and_reports_missing_entries_for_free() {
    let (mut h, card) = ready("tr_txt_exact");
    // Danh sách khách gửi: ngăn cách bằng nhiều kiểu, có dấu nháy, có tên không có file, có tên khác chữ hoa/thường.
    let list = card.list("khach.txt", "\"DSC0001.ARW\", dsc0003.cr3\nIMG_0100.CR2; nope.ARW\nDSC0004\n");
    h.app.tools.filter.transfer.list = dir_text(&list);

    h.app.click_transfer_start(); // hộp chọn bị huỷ: chưa làm gì
    assert!(!h.app.tools.filter.busy);
    h.picks.lock().unwrap().folders.push_back(Some(card.out()));
    h.app.click_transfer_start();
    assert!(h.app.tools.filter.busy, "nút phải khoá ngay khi bắt đầu");
    assert!(h.app.tools.filter.progress.is_some());
    h.pump_until("Lọc & Sao chép xong", |a| !a.tools.filter.busy);

    // Khớp đủ tên lẫn đuôi (không phân biệt hoa/thường): DSC0004 không có đuôi nên không khớp gì ở chế độ này.
    assert_eq!(names(&card.out()), ["DSC0001.ARW", "DSC0003.CR3", "IMG_0100.CR2"]);
    assert_eq!(fs::read_to_string(card.out().join("DSC0001.ARW")).unwrap(), "arw1");
    assert_eq!(names(&card.src()).len(), 9, "sao chép thì thư mục nguồn nguyên vẹn");

    let lines: Vec<String> = h.app.tools.filter.log.lines().iter().map(|l| l.text.clone()).collect();
    assert_eq!(
        lines,
        [
            head("msg_tr_done_copy", 3, 3, &card.out()),
            fill(text("msg_tr_missing"), &[("n", "2")]),
            "   • nope.ARW".to_string(),
            "   • DSC0004".to_string(),
            text("msg_tr_hint_name_only").to_string(),
        ]
    );
    let kinds: Vec<LogKind> = h.app.tools.filter.log.lines().iter().map(|l| l.kind).collect();
    assert_eq!(kinds, [LogKind::Total, LogKind::Warning, LogKind::Plain, LogKind::Plain, LogKind::Hint]);

    // Thanh tiến trình ở lại chút rồi tự ẩn; miễn phí và không ghi log sử dụng dù bảng giá "tools" là 3.
    h.pump_until("ẩn tiến trình", |a| a.tools.filter.progress.is_none());
    no_charges(&mut h);
}

#[test]
fn transfer_name_only_ignores_the_extension_and_the_case() {
    let (mut h, card) = ready("tr_txt_name");
    let list = card.list("khach.txt", "dsc0001\nDSC0003\nIMG_0100.JPG\nbong.cr2\n");
    h.app.tools.filter.transfer.list = dir_text(&list);

    // Khớp 100%: không mục nào khớp (tên không đuôi, đuôi .JPG) -> cảnh báo, không tạo thư mục lưu, có gợi ý đổi kiểu khớp.
    start(&mut h, &card.out());
    let lines: Vec<String> = h.app.tools.filter.log.lines().iter().map(|l| l.text.clone()).collect();
    assert_eq!(lines[0], fill(text("msg_tr_none_matched"), &[("n", "8")]));
    assert_eq!(h.app.tools.filter.log.lines()[0].kind, LogKind::Warning);
    assert_eq!(lines.last().unwrap(), text("msg_tr_hint_name_only"));
    assert!(!card.out().exists(), "không có file nào để chép thì không tạo thư mục lưu");

    // Chỉ trùng tên: bỏ qua đuôi, cả của danh sách lẫn của file; `bong.cr2` không có file nên vào báo cáo.
    h.app.tools.filter.transfer.match_mode = MatchMode::NameOnly;
    start(&mut h, &card.out());
    assert_eq!(names(&card.out()), ["DSC0001.ARW", "DSC0003.CR3", "IMG_0100.CR2"]);
    let lines: Vec<String> = h.app.tools.filter.log.lines().iter().map(|l| l.text.clone()).collect();
    assert_eq!(
        lines,
        [
            head("msg_tr_done_copy", 3, 3, &card.out()),
            fill(text("msg_tr_missing"), &[("n", "1")]),
            "   • bong.cr2".to_string(),
        ],
        "chế độ chỉ trùng tên không hiện gợi ý đổi kiểu khớp"
    );
}

#[test]
fn transfer_accepts_a_folder_as_the_filter_list() {
    let (mut h, card) = ready("tr_dir_list");
    // Thư mục ảnh khách đã chọn (JPG), có cả thư mục con: tên file của chúng là danh sách lọc.
    let picked = card.root.path().join("khach_chon");
    for name in ["DSC0002.JPG", "DSC0004.JPG", "more/DSC0006.JPG", "more/ghi_chu.txt"] {
        let path = picked.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        write(&path, "jpg");
    }
    h.app.tools.filter.transfer.list = dir_text(&picked);
    pick_exts(&mut h, &RAW4, "cr2, raf, rw2"); // sáu đuôi RAW + .RW2 gõ tay: quét 9 file

    // Khớp 100% thì .JPG không khớp .ARW/.NEF/.RW2.
    start(&mut h, &card.out());
    assert_eq!(h.app.tools.filter.log.lines()[0].text, fill(text("msg_tr_none_matched"), &[("n", "9")]));
    assert!(!card.out().exists());

    // Chỉ trùng tên: lấy đúng RAW của các ảnh khách chọn.
    h.app.tools.filter.transfer.match_mode = MatchMode::NameOnly;
    start(&mut h, &card.out());
    assert_eq!(names(&card.out()), ["DSC0002.ARW", "DSC0004.NEF", "DSC0006.RW2"]);
    // Mọi file trong thư mục danh sách đều là một mục, kể cả `ghi_chu.txt` không có RAW nào: nó vào báo cáo "không tìm
    // thấy" chứ không làm hỏng lần chạy.
    let lines: Vec<String> = h.app.tools.filter.log.lines().iter().map(|l| l.text.clone()).collect();
    assert_eq!(
        lines,
        [
            head("msg_tr_done_copy", 3, 3, &card.out()),
            fill(text("msg_tr_missing"), &[("n", "1")]),
            "   • ghi_chu.txt".to_string(),
        ]
    );

    // Thư mục không có file nào làm danh sách: lỗi (sau hộp chọn nơi lưu), không chép gì.
    let nothing = card.root.path().join("trong");
    fs::create_dir_all(&nothing).unwrap();
    h.app.tools.filter.transfer.list = dir_text(&nothing);
    let out2 = card.root.path().join("out2");
    start(&mut h, &out2);
    assert_eq!(log(&h), text("msg_tr_list_empty"));
    assert_eq!(h.app.tools.filter.log.lines()[0].kind, LogKind::Error);
    assert!(!out2.exists());
}

// ----- Không có danh sách: lấy theo đuôi file --------------------------------------------------------------------

#[test]
fn transfer_without_a_list_takes_every_ticked_and_custom_extension_and_flattens_subfolders() {
    let (mut h, card) = ready("tr_no_list");

    // Sáu đuôi RAW (bốn ô tick và `cr2, raf` gõ tay): mọi RAW, kể cả trong thư mục con, đều vào thẳng thư mục lưu (không giữ
    // cấu trúc thư mục). `.RW2` không nằm trong sáu đuôi nên `DSC0006.RW2` ở lại.
    start(&mut h, &card.out());
    assert_eq!(names(&card.out()), SIX_RAW_FILES);
    assert_eq!(h.app.tools.filter.log.lines()[0].text, head("msg_tr_done_copy", 8, 8, &card.out()));
    assert_eq!(h.app.tools.filter.log.lines()[0].kind, LogKind::Total);
    assert_eq!(h.app.tools.filter.log.lines().len(), 1);

    // Chỉ ARW + đuôi nhập tay (có chấm hoặc không, hoa hay thường, cách nhau bởi dấu phẩy/chấm phẩy), bỏ thư mục con.
    let out2 = card.root.path().join("out2");
    pick_exts(&mut h, &[".arw"], "dng, .Jpg;  ");
    h.app.tools.filter.transfer.recursive = false;
    start(&mut h, &out2);
    assert_eq!(
        names(&out2),
        ["DSC0001.ARW", "DSC0002.ARW", "DSC0007.DNG"],
        "không vào thư mục con nên không có .JPG và DSC0008"
    );

    // Bật lại quét thư mục con: thêm DSC0008.ARW và DSC0001.JPG của thư mục `sub`.
    let out3 = card.root.path().join("out3");
    h.app.tools.filter.transfer.recursive = true;
    start(&mut h, &out3);
    assert_eq!(names(&out3), ["DSC0001.ARW", "DSC0001.JPG", "DSC0002.ARW", "DSC0007.DNG", "DSC0008.ARW"]);

    // Đuôi hãng khác (Panasonic) gõ vào ô "Đuôi khác": không tick ô nào, chỉ `rw2`.
    let out4 = card.root.path().join("out4");
    pick_exts(&mut h, &[], "rw2");
    start(&mut h, &out4);
    assert_eq!(names(&out4), ["DSC0006.RW2"]);
    no_charges(&mut h);
}

#[test]
fn transfer_nothing_found_warns_and_creates_nothing() {
    let (mut h, card) = ready("tr_none_found");
    pick_exts(&mut h, &[], "orf");
    start(&mut h, &card.out());
    assert_eq!(log(&h), text("msg_tr_none_scanned"));
    assert_eq!(h.app.tools.filter.log.lines()[0].kind, LogKind::Warning);
    assert!(!card.out().exists());
    assert!(h.app.tools.filter.progress.is_none(), "không có việc thì không để lại thanh tiến trình");
    assert!(!h.app.tools.filter.busy);
}

// ----- Sao chép / di chuyển và trùng tên -------------------------------------------------------------------------

#[test]
fn transfer_move_relocates_the_originals() {
    let (mut h, card) = ready("tr_move");
    pick_exts(&mut h, &[".nef"], "raf"); // NEF + RAF
    h.app.tools.filter.transfer.action = Action::Move;

    start(&mut h, &card.out());
    assert_eq!(names(&card.out()), ["DSC0004.NEF", "DSC0005.RAF"]);
    assert_eq!(fs::read_to_string(card.out().join("DSC0005.RAF")).unwrap(), "raf5");
    assert!(!card.src().join("DSC0004.NEF").exists() && !card.src().join("DSC0005.RAF").exists());
    assert!(card.src().join("DSC0001.ARW").exists(), "file không được chọn ở nguyên chỗ");
    assert_eq!(h.app.tools.filter.log.lines()[0].text, head("msg_tr_done_move", 2, 2, &card.out()));
    assert_eq!(h.app.tools.filter.log.lines().len(), 1);
}

/// Hai file `DSC0001.ARW` (đã có `OLD` ở đích) và `DSC0002.ARW` (chưa có).
fn conflict_case(name: &str, action: Action, on_conflict: OnConflict) -> (Harness, Card) {
    let (mut h, card) = ready(name);
    pick_exts(&mut h, &[".arw"], "");
    h.app.tools.filter.transfer.recursive = false;
    h.app.tools.filter.transfer.action = action;
    h.app.tools.filter.transfer.on_conflict = on_conflict;
    fs::create_dir_all(card.out()).unwrap();
    write(&card.out().join("DSC0001.ARW"), "OLD");
    start(&mut h, &card.out());
    (h, card)
}

#[test]
fn transfer_conflict_skip_keeps_the_existing_file_and_the_original() {
    let (h, card) = conflict_case("tr_skip", Action::Copy, OnConflict::Skip);
    assert_eq!(fs::read_to_string(card.out().join("DSC0001.ARW")).unwrap(), "OLD");
    assert_eq!(fs::read_to_string(card.out().join("DSC0002.ARW")).unwrap(), "arw2");
    assert_eq!(names(&card.out()), ["DSC0001.ARW", "DSC0002.ARW"]);
    let lines: Vec<String> = h.app.tools.filter.log.lines().iter().map(|l| l.text.clone()).collect();
    assert_eq!(
        lines,
        [
            head("msg_tr_done_copy", 1, 2, &card.out()),
            fill(text("lbl_tr_cnt_skipped"), &[("n", "1")]),
            fill(text("msg_tr_item_skipped"), &[("name", "DSC0001.ARW")]),
        ]
    );
}

#[test]
fn transfer_conflict_overwrite_replaces_the_existing_file() {
    let (h, card) = conflict_case("tr_overwrite", Action::Copy, OnConflict::Overwrite);
    assert_eq!(fs::read_to_string(card.out().join("DSC0001.ARW")).unwrap(), "arw1");
    assert_eq!(names(&card.out()), ["DSC0001.ARW", "DSC0002.ARW"], "không để lại file tạm");
    let lines = h.app.tools.filter.log.lines();
    assert_eq!(lines[0].text, head("msg_tr_done_copy", 2, 2, &card.out()));
    assert_eq!(lines[1].text, fill(text("lbl_tr_cnt_overwritten"), &[("n", "1")]));
    assert_eq!(lines[2].text, fill(text("msg_tr_item_overwritten"), &[("name", "DSC0001.ARW")]));
    assert_eq!(lines[2].kind, LogKind::Warning, "ghi đè làm mất file cũ nên tô màu cảnh báo");
    assert_eq!(lines.len(), 3);
}

#[test]
fn transfer_conflict_keep_both_saves_under_a_numbered_name() {
    let (h, card) = conflict_case("tr_keep_both", Action::Copy, OnConflict::KeepBoth);
    assert_eq!(fs::read_to_string(card.out().join("DSC0001.ARW")).unwrap(), "OLD");
    assert_eq!(fs::read_to_string(card.out().join("DSC0001_1.ARW")).unwrap(), "arw1");
    assert_eq!(names(&card.out()), ["DSC0001.ARW", "DSC0001_1.ARW", "DSC0002.ARW"]);
    let lines: Vec<String> = h.app.tools.filter.log.lines().iter().map(|l| l.text.clone()).collect();
    assert_eq!(
        lines,
        [
            head("msg_tr_done_copy", 2, 2, &card.out()),
            fill(text("lbl_tr_cnt_renamed"), &[("n", "1")]),
            fill(text("msg_tr_item_renamed"), &[("name", "DSC0001.ARW"), ("new", "DSC0001_1.ARW")]),
        ]
    );
}

#[test]
fn transfer_move_with_skip_leaves_the_skipped_originals_in_place() {
    let (h, card) = conflict_case("tr_move_skip", Action::Move, OnConflict::Skip);
    assert!(card.src().join("DSC0001.ARW").exists(), "file bị bỏ qua không được xoá khỏi nguồn");
    assert!(!card.src().join("DSC0002.ARW").exists());
    assert_eq!(fs::read_to_string(card.out().join("DSC0001.ARW")).unwrap(), "OLD");
    assert_eq!(h.app.tools.filter.log.lines()[0].text, head("msg_tr_done_move", 1, 2, &card.out()));
}

#[test]
fn transfer_a_file_that_cannot_be_written_is_reported_and_the_rest_continue() {
    let (mut h, card) = ready("tr_failure");
    pick_exts(&mut h, &[".arw"], "");
    h.app.tools.filter.transfer.recursive = false;
    h.app.tools.filter.transfer.on_conflict = OnConflict::Overwrite;
    // Ở đích, tên `DSC0001.ARW` đang bị một THƯ MỤC chiếm: không ghi đè được.
    fs::create_dir_all(card.out().join("DSC0001.ARW")).unwrap();

    start(&mut h, &card.out());
    assert_eq!(fs::read_to_string(card.out().join("DSC0002.ARW")).unwrap(), "arw2", "file sau vẫn được chép");
    assert!(card.out().join("DSC0001.ARW").is_dir());
    assert!(card.src().join("DSC0001.ARW").exists());
    let lines = h.app.tools.filter.log.lines();
    assert_eq!(lines[0].text, head("msg_tr_done_copy", 1, 2, &card.out()));
    assert_eq!(lines[0].kind, LogKind::Warning, "có file lỗi thì dòng kết quả là cảnh báo");
    assert_eq!(lines[1].text, fill(text("lbl_tr_cnt_failed"), &[("n", "1")]));
    assert!(lines[2].text.starts_with("❌ DSC0001.ARW: "), "dòng lỗi nêu tên file: {}", lines[2].text);
    assert_eq!(lines[2].kind, LogKind::Error);
    assert!(!names(&card.out()).iter().any(|n| n.ends_with(".peatmp")), "không để lại file tạm");
}

#[test]
fn transfer_destination_inside_the_source_is_not_scanned_again() {
    let (mut h, card) = ready("tr_dest_inside");
    let inside = card.src().join("out");
    start(&mut h, &inside);
    assert_eq!(names(&inside), SIX_RAW_FILES);

    // Chạy lần hai vào cùng thư mục (mặc định bỏ qua nếu trùng): chỉ quét lại file nguồn, không quét chính thư mục lưu.
    start(&mut h, &inside);
    let lines: Vec<String> = h.app.tools.filter.log.lines().iter().map(|l| l.text.clone()).collect();
    assert_eq!(lines[0], head("msg_tr_done_copy", 0, 8, &inside));
    assert_eq!(lines[1], fill(text("lbl_tr_cnt_skipped"), &[("n", "8")]));
    assert_eq!(names(&inside), SIX_RAW_FILES);
}

// ----- Tiến trình ------------------------------------------------------------------------------------------------

#[test]
fn transfer_shows_progress_then_hides_it_and_ignores_a_second_start() {
    let (mut h, card) = ready("tr_progress");
    h.picks.lock().unwrap().folders.push_back(Some(card.out()));
    h.picks.lock().unwrap().folders.push_back(Some(card.root.path().join("out2")));

    h.app.click_transfer_start();
    assert!(h.app.tools.filter.busy);
    let progress = h.app.tools.filter.progress.as_ref().expect("thanh tiến trình hiện ngay khi bắt đầu");
    assert_eq!(progress.text, text("msg_tr_scanning"));
    assert!(progress.hide_at.is_none());

    // Bấm lần nữa khi đang chạy: bỏ qua, không hỏi nơi lưu lần hai.
    h.app.click_transfer_start();
    assert_eq!(folder_calls(&h).len(), 1);

    h.pump_until("Lọc & Sao chép xong", |a| !a.tools.filter.busy);
    if let Some(p) = h.app.tools.filter.progress.as_ref() {
        // Còn lại chút ít sau khi xong: đã đầy và có giờ tự ẩn.
        assert_eq!(p.done, p.total);
        assert!(p.hide_at.is_some());
        assert_eq!(p.text, text("msg_done_short"));
    }
    h.pump_until("ẩn tiến trình", |a| a.tools.filter.progress.is_none());
    assert!(!card.root.path().join("out2").exists(), "lần bấm thứ hai không chạy");
    assert_eq!(names(&card.out()), SIX_RAW_FILES);
}

// ----- Kéo-thả ---------------------------------------------------------------------------------------------------

/// Tệp kéo-thả giả: chỉ có đường dẫn, như egui-winit trên máy tính.
#[derive(Debug)]
struct FakeDrop(PathBuf);

impl egui::DroppedFile for FakeDrop {
    fn path(&self) -> &Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        fs::read(&self.0).map_err(|e| e.to_string())
    }
}

fn drop_input(paths: &[&Path]) -> egui::RawInput {
    let mut input = raw();
    input.dropped_files =
        paths.iter().map(|p| Arc::new(FakeDrop(p.to_path_buf())) as egui::DroppedFileHandle).collect();
    input
}

fn hover_input() -> egui::RawInput {
    let mut input = raw();
    input.hovered_files = vec![egui::HoveredFile { path: None, mime: String::new() }];
    input
}

fn drop_files(h: &mut Harness, paths: &[&Path]) {
    h.frame_with(drop_input(paths)).drop_without_applying_deltas();
}

#[test]
fn transfer_dropped_folders_and_txt_files_fill_the_right_boxes() {
    let mut h = logged_in("tr_drop", json!({}));
    let card = Card::new();
    let list = card.list("khach.txt", "DSC0001.ARW\n");
    let other = card.root.path().join("khach_chon");
    fs::create_dir_all(&other).unwrap();
    h.app.page = Page::Filter;

    // Thư mục đầu tiên -> ô nguồn, và có thông báo cho biết nó đã vào đâu.
    let src = card.src();
    drop_files(&mut h, &[&src]);
    assert_eq!(h.app.tools.filter.transfer.source, dir_text(&src));
    assert!(h.app.tools.filter.transfer.list.is_empty());
    let toast = h.app.toast.clone().expect("thông báo sau khi thả");
    assert_eq!(toast.text, fill(text("msg_tr_dropped_source"), &[("path", &dir_text(&src))]));
    assert!(matches!(toast.kind, ToastKind::Info));

    // File .txt -> ô danh sách.
    drop_files(&mut h, &[&list]);
    assert_eq!(h.app.tools.filter.transfer.list, dir_text(&list));
    assert_eq!(h.app.toast.as_ref().unwrap().text, fill(text("msg_tr_dropped_list"), &[("path", &dir_text(&list))]));

    // Đã có nguồn mà thả thêm một thư mục khác: thành danh sách lọc nếu danh sách đang trống.
    h.app.tools.filter.transfer.list.clear();
    drop_files(&mut h, &[&other]);
    assert_eq!(h.app.tools.filter.transfer.list, dir_text(&other));
    assert_eq!(h.app.tools.filter.transfer.source, dir_text(&src));

    // Thả cả thư mục lẫn .txt cùng lúc vào ô trống: nguồn và danh sách.
    h.app.tools.filter.transfer.source.clear();
    h.app.tools.filter.transfer.list.clear();
    drop_files(&mut h, &[&src, &list]);
    assert_eq!(h.app.tools.filter.transfer.source, dir_text(&src));
    assert_eq!(h.app.tools.filter.transfer.list, dir_text(&list));

    // Chỉ nhận thư mục và .txt: file khác bị bỏ qua và có cảnh báo, ô giữ nguyên.
    let jpg = card.src().join("sub").join("DSC0001.JPG");
    drop_files(&mut h, &[&jpg]);
    assert_eq!(h.app.tools.filter.transfer.source, dir_text(&src));
    assert_eq!(h.app.tools.filter.transfer.list, dir_text(&list));
    let toast = h.app.toast.clone().unwrap();
    assert_eq!(toast.text, fill(text("msg_tr_dropped_ignored"), &[("n", "1")]));
    assert!(matches!(toast.kind, ToastKind::Warning));
}

#[test]
fn transfer_drop_is_ignored_outside_the_filter_page_and_while_busy_or_logged_out() {
    let mut h = logged_in("tr_drop_ignored", json!({}));
    let card = Card::new();
    let src = card.src();

    // Trang khác, kể cả trang Tạo list của cùng nhóm file.
    for page in [Page::Space, Page::BuildList] {
        h.app.page = page;
        drop_files(&mut h, &[&src]);
    }
    h.app.page = Page::Filter;
    assert!(h.app.tools.filter.transfer.source.is_empty() && h.app.toast.is_none());

    // Đang chạy việc, hoặc đang có hộp thoại.
    h.app.tools.filter.busy = true;
    drop_files(&mut h, &[&src]);
    h.app.tools.filter.busy = false;
    h.app.dialog = Some(Dialog::Info { title_key: "dlg_warning", text: "x".into() });
    drop_files(&mut h, &[&src]);
    h.app.dialog = None;
    assert!(h.app.tools.filter.transfer.source.is_empty() && h.app.toast.is_none());

    // Khách chưa đăng nhập.
    let mut guest = Harness::new("tr_drop_guest", Setup::default(), Script::default());
    guest.app.page = Page::Filter;
    drop_files(&mut guest, &[&src]);
    assert!(guest.app.tools.filter.transfer.source.is_empty());

    // Cuối cùng, đúng chỗ thì nhận.
    drop_files(&mut h, &[&src]);
    assert_eq!(h.app.tools.filter.transfer.source, dir_text(&src));
}

#[test]
fn transfer_drop_overlay_shows_only_while_hovering_over_an_active_page() {
    let mut h = logged_in("tr_overlay", json!({}));
    h.app.page = Page::Filter;
    let overlay = text("lbl_tr_drop_overlay");
    let shown_with_hover = |h: &mut Harness| {
        let out = h.frame_with(hover_input());
        let shown = painted_text(&out);
        out.drop_without_applying_deltas();
        shown.contains(overlay)
    };

    // Không có file đang kéo qua cửa sổ: không có lớp phủ.
    assert_lacks(&h.render(3), overlay, "lớp phủ khi không kéo gì");
    assert!(shown_with_hover(&mut h), "kéo file qua cửa sổ thì hiện lớp phủ");

    // Chỗ không nhận kéo-thả thì không hiện: trang khác (kể cả Tạo list), đang chạy.
    for page in [Page::Clean, Page::BuildList] {
        h.app.page = page;
        assert!(!shown_with_hover(&mut h), "{page:?}");
    }
    h.app.page = Page::Filter;
    h.app.tools.filter.busy = true;
    assert!(!shown_with_hover(&mut h));
    h.app.tools.filter.busy = false;
    assert!(shown_with_hover(&mut h));
}

// ----- Ngôn ngữ ----------------------------------------------------------------------------------------------------

#[test]
fn transfer_log_follows_the_ui_language() {
    let mut h = Harness::new("tr_lang", Setup { lang: Lang::En, ..Setup::default() }, Script::default());
    h.enter(Scenario::LoggedIn);
    let card = Card::new();
    h.app.page = Page::Filter;

    h.app.click_transfer_start(); // chưa chọn thư mục nguồn
    assert_eq!(log(&h), tr(Lang::En, "msg_invalid_dir"));

    h.app.tools.filter.transfer.source = dir_text(&card.src());
    six_raw(&mut h);
    h.picks.lock().unwrap().folders.push_back(Some(card.out()));
    h.app.click_transfer_start();
    h.pump_until("Lọc & Sao chép xong", |a| !a.tools.filter.busy);
    assert_eq!(folder_calls(&h)[0].0, tr(Lang::En, "title_tr_pick_dest"));
    assert_eq!(
        h.app.tools.filter.log.lines()[0].text,
        fill(tr(Lang::En, "msg_tr_done_copy"), &[("done", "8"), ("total", "8"), ("dest", &dir_text(&card.out()))])
    );
}

// ----- Dòng trạng thái ----------------------------------------------------------------------------------------------

/// Chữ nhìn thấy được của trang ở cửa sổ mặc định, theo thứ tự từ trên xuống: (chữ, khung).
fn visible_texts(h: &mut Harness) -> Vec<(String, Rect)> {
    let out = render_at_size(h, 1120.0, 740.0);
    let mut texts = page_texts(&out);
    out.drop_without_applying_deltas();
    texts.sort_by(|a, b| a.1.min.y.total_cmp(&b.1.min.y));
    texts
}

/// Ngay dưới nút BẮT ĐẦU có một dòng trạng thái: nhắc rằng nơi lưu được hỏi sau; rồi là dòng đầu của log (kết quả hay
/// lỗi) để không phải cuộn xuống log mới biết kết quả.
#[test]
fn transfer_status_line_under_the_button_shows_the_first_log_line() {
    let (mut h, card) = ready("tr_status");
    let y_of = |texts: &[(String, Rect)], what: &str| -> Vec<f32> {
        texts.iter().filter(|(t, _)| t == what).map(|(_, r)| r.min.y).collect()
    };
    let start_y = |texts: &[(String, Rect)]| y_of(texts, text("btn_tr_start"))[0];

    // Chưa chạy: lời nhắc nơi lưu, ngay dưới các lựa chọn và nút.
    let texts = visible_texts(&mut h);
    let note = y_of(&texts, text("lbl_tr_dest_note"));
    assert_eq!(note.len(), 1);
    assert!(note[0] > start_y(&texts), "lời nhắc nằm dưới nút BẮT ĐẦU");

    // Lỗi kiểm tra đầu vào hiện ngay dưới nút (và vẫn có trong log bên dưới).
    pick_exts(&mut h, &[], "");
    h.app.click_transfer_start();
    let texts = visible_texts(&mut h);
    assert!(y_of(&texts, text("lbl_tr_dest_note")).is_empty(), "có kết quả thì không còn lời nhắc");
    let error = y_of(&texts, text("msg_no_ext"));
    assert!(!error.is_empty() && error[0] > start_y(&texts), "lỗi nằm dưới nút BẮT ĐẦU: {texts:?}");
    assert!(error[0] < 700.0, "dòng lỗi phải nhìn thấy mà không cần cuộn");

    // Kết quả của lần chạy xong: dòng đầu của log (có chữ "đã chép") nằm dưới nút, trước log.
    six_raw(&mut h);
    start(&mut h, &card.out());
    h.pump_until("ẩn tiến trình", |a| a.tools.filter.progress.is_none());
    let done = head("msg_tr_done_copy", 8, 8, &card.out());
    let texts = visible_texts(&mut h);
    let found = y_of(&texts, &done);
    assert!(!found.is_empty() && found[0] > start_y(&texts), "kết quả nằm dưới nút BẮT ĐẦU: {texts:?}");
    assert!(found[0] < 700.0, "kết quả phải nhìn thấy mà không cần cuộn");

    // Log trống trở lại: dòng trạng thái lại là lời nhắc.
    h.app.tools.filter.log.clear();
    assert_eq!(y_of(&visible_texts(&mut h), text("lbl_tr_dest_note")).len(), 1);
}

// ----- Bố cục -------------------------------------------------------------------------------------------------------

/// Vẽ vài khung hình ở cửa sổ `width` x `height`, trả về khung cuối.
pub(super) fn render_at_size(h: &mut Harness, width: f32, height: f32) -> egui::FullOutput {
    let mut last = None;
    for _ in 0..3 {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(width, height))),
            ..Default::default()
        };
        if let Some(previous) = last.replace(h.frame_with(input)) {
            previous.drop_without_applying_deltas();
        }
    }
    last.unwrap()
}

/// Các chữ nhìn thấy được trong vùng nội dung (bên phải thanh bên) cùng khung của chúng. Khung đã cắt theo vùng hiển thị
/// của lớp vẽ: ô nhập có đường dẫn dài vẽ cả dòng chữ nhưng chỉ phần trong ô là thấy.
pub(super) fn page_texts(out: &egui::FullOutput) -> Vec<(String, Rect)> {
    fn walk(shape: &egui::epaint::Shape, clip: Rect, acc: &mut Vec<(String, Rect)>) {
        match shape {
            egui::epaint::Shape::Vec(list) => list.iter().for_each(|s| walk(s, clip, acc)),
            egui::epaint::Shape::Text(t) if !t.galley.text().trim().is_empty() => {
                acc.push((t.galley.text().to_string(), shape.visual_bounding_rect().intersect(clip)));
            }
            _ => {}
        }
    }
    let mut acc = Vec::new();
    for clipped in &out.shapes {
        walk(&clipped.shape, clipped.clip_rect, &mut acc);
    }
    acc.into_iter()
        .filter(|(_, rect)| rect.width() > 0.0 && rect.height() > 0.0 && rect.min.x > SIDEBAR_WIDTH)
        .collect()
}

/// Nút BẮT ĐẦU nằm trong cửa sổ mặc định (1120x740) và lớn hơn ở mọi ngôn ngữ, cả khi hàng đuôi file đang ở "Tất cả"; ở mọi
/// cỡ cửa sổ (kể cả nhỏ nhất, 900x620) không có hai chữ nào đè lên nhau hay tràn ra ngoài mép phải.
#[test]
fn filter_page_fits_the_default_window_and_never_overlaps_or_overflows() {
    for lang in Lang::ALL {
        let mut h =
            Harness::new(&format!("tr_layout_{}", lang.code()), Setup { lang, ..Setup::default() }, Script::default());
        h.enter(Scenario::LoggedIn);
        h.app.page = Page::Filter;
        h.app.tools.filter.transfer.source = "D:/Khach/Dam_cuoi_Lan_va_Nam/RAW/Day_1".into();
        h.app.tools.filter.transfer.list = "D:/Khach/Dam_cuoi_Lan_va_Nam/Selects/danh_sach_khach_chon.txt".into();

        // Hai trạng thái của hàng đuôi file: bảy đuôi + ô nhập trống (chữ gợi ý), và "Tất cả" (các ô còn lại mờ đi nhưng vẫn
        // hiện) cùng một chuỗi đuôi nhập tay dài.
        for (all, custom) in [(false, ""), (true, "jpg, png, mp4, xmp, cos, dng, nef, cr3, arw")] {
            h.app.tools.filter.transfer.exts.all = all;
            h.app.tools.filter.transfer.exts.custom = custom.into();
            for (width, height) in [(1120.0, 740.0), (900.0, 620.0), (1500.0, 900.0)] {
                let out = render_at_size(&mut h, width, height);
                let texts = page_texts(&out);
                let what = format!("{}/all={all}/{width}x{height}", lang.code());
                // Cửa sổ mặc định và lớn hơn: nút chính phải hiện ngay, không cần cuộn. Cửa sổ nhỏ nhất thì trang cuộn như
                // các tab khác nên nút có thể nằm dưới mép dưới.
                if width >= 1120.0 {
                    let label = tr(lang, "btn_tr_start");
                    let button = texts
                        .iter()
                        .find(|(t, _)| t.trim_matches('"') == label)
                        .unwrap_or_else(|| panic!("{what}: không thấy nút {label}"));
                    assert!(button.1.max.y < height - 20.0, "{what}: nút {label} phải hiện ngay: {:?}", button.1);
                }
                for (i, (a, ra)) in texts.iter().enumerate() {
                    assert!(ra.max.x <= width + 0.5, "{what}: {a} tràn ra mép phải: {ra:?}");
                    for (b, rb) in &texts[i + 1..] {
                        let overlap = ra.intersect(*rb);
                        assert!(
                            overlap.width() < 1.5 || overlap.height() < 1.5,
                            "{what}: {a} {ra:?} đè lên {b} {rb:?}"
                        );
                    }
                }
                out.drop_without_applying_deltas();
            }
        }
    }
}

/// Dòng chữ `label` (đúng nội dung, dòng đầu tiên tìm thấy) trong khung hình `out`: gốc của chữ và khung nét vẽ. Khung nét vẽ là
/// `None` khi chữ không vẽ ra gì: bộ font của app không có chữ Hán nên nhãn toàn chữ Hán ở bản Trung không có nét vẽ nào.
pub(super) fn find_text(out: &egui::FullOutput, label: &str) -> (egui::Pos2, Option<Rect>) {
    fn find(shape: &egui::epaint::Shape, label: &str) -> Option<(egui::Pos2, Option<Rect>)> {
        match shape {
            egui::epaint::Shape::Text(t) if t.galley.text() == label => {
                Some((t.pos, Some(shape.visual_bounding_rect()).filter(|rect| rect.is_finite())))
            }
            egui::epaint::Shape::Vec(list) => list.iter().find_map(|s| find(s, label)),
            _ => None,
        }
    }
    out.shapes
        .iter()
        .find_map(|clipped| find(&clipped.shape, label))
        .unwrap_or_else(|| panic!("không thấy chữ {label:?}"))
}

/// Bố cục theo yêu cầu: hàng "Đuôi file cần quét" là ô "Tất cả" đứng ngay trước `.arw`, rồi `.arw .cr3 .dng .jpeg .mp4 .nef
/// .png`, rồi nhãn và ô nhập "Đuôi khác" (gợi ý `cr2, mov, .txt`), tất cả trên một dòng ở cửa sổ mặc định và lớn hơn, ở mọi ngôn ngữ;
/// ô "Gồm cả thư mục con" nằm dưới ô thư mục nguồn (cột trái), không nằm trong hàng đuôi file.
#[test]
fn transfer_page_puts_all_first_in_the_extension_row_and_recursive_under_the_source() {
    for lang in Lang::ALL {
        let mut h =
            Harness::new(&format!("tr_ext_row_{}", lang.code()), Setup { lang, ..Setup::default() }, Script::default());
        h.enter(Scenario::LoggedIn);
        h.app.page = Page::Filter;
        for (width, height) in [(1120.0, 740.0), (1500.0, 900.0)] {
            let out = render_at_size(&mut h, width, height);
            let what = format!("{}/{width}x{height}", lang.code());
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
            // Chỉ xét các nhãn có nét vẽ (xem `find_text`); ở tiếng Việt và tiếng Anh là cả mười.
            let drawn: Vec<(&str, Rect)> =
                row.iter().filter_map(|label| find_text(&out, label).1.map(|rect| (*label, rect))).collect();
            if lang == Lang::Cn {
                assert!(drawn.len() >= 8, "{what}: ít nhất bảy đuôi và chữ gợi ý phải vẽ ra: {drawn:?}");
            } else {
                assert_eq!(drawn.len(), row.len(), "{what}: {drawn:?}");
            }
            for pair in drawn.windows(2) {
                let ((before, a), (after, b)) = (pair[0], pair[1]);
                assert!(a.max.x <= b.min.x + 0.5, "{what}: {before:?} phải đứng trước {after:?}: {a:?} / {b:?}");
                assert!(
                    (a.center().y - b.center().y).abs() < 6.0,
                    "{what}: {before:?} và {after:?} phải cùng một hàng: {a:?} / {b:?}"
                );
            }

            // Nhãn "Đuôi file cần quét" nằm trên hàng đuôi file.
            let caption = find_text(&out, tr(lang, "lbl_tr_exts")).0;
            let first_ext = find_text(&out, ".arw").0;
            assert!(caption.y < first_ext.y, "{what}: nhãn phải nằm trên hàng đuôi: {caption:?} / {first_ext:?}");

            // "Gồm cả thư mục con": cột trái, dưới nút chọn thư mục nguồn (nút 📁 đầu tiên), trên phần đuôi file.
            let source_button = find_text(&out, "📁").0;
            let list_caption = find_text(&out, tr(lang, "lbl_tr_list")).0;
            let recursive = find_text(&out, tr(lang, "chk_tr_recursive")).0;
            assert!(recursive.y > source_button.y + 10.0, "{what}: dưới ô nguồn: {recursive:?} / {source_button:?}");
            assert!(recursive.x < list_caption.x, "{what}: cột trái, không sang cột danh sách: {recursive:?}");
            assert!(recursive.y < caption.y, "{what}: nằm trên phần đuôi file: {recursive:?} / {caption:?}");
            out.drop_without_applying_deltas();
        }
    }
}

// ----- "Tất cả": không phân biệt đuôi file ---------------------------------------------------------------------------

/// Ô "Tất cả" bật thì các ô đuôi còn lại và ô nhập tay không nhận bấm (lựa chọn của chúng vẫn được giữ), tắt thì dùng lại.
#[test]
fn transfer_all_checkbox_turns_the_other_extension_boxes_off_and_keeps_their_choices() {
    let (mut h, _card) = ready("tr_all_checkbox");
    let ticks = |h: &Harness| h.app.tools.filter.transfer.exts.ticks;
    h.render(3);

    // Chưa bật "Tất cả": ô đuôi nhận bấm. Khởi đầu tick .arw .cr3 .dng .nef (ô thứ 1, 2, 3 và 6).
    assert_eq!(ticks(&h), [true, true, true, false, false, true, false]);
    h.click_label(".arw");
    assert_eq!(ticks(&h), [false, true, true, false, false, true, false]);

    // Bật "Tất cả": các ô đuôi không nhận bấm nữa.
    h.click_label(text("chk_all_exts"));
    assert!(h.app.tools.filter.transfer.exts.all);
    h.render(3);
    h.click_label(".cr3");
    h.click_label(".jpeg");
    assert_eq!(ticks(&h), [false, true, true, false, false, true, false], "lúc chọn Tất cả, các ô đuôi không đổi");

    // Tắt lại: lựa chọn cũ còn nguyên và các ô dùng được trở lại.
    h.click_label(text("chk_all_exts"));
    assert!(!h.app.tools.filter.transfer.exts.all);
    h.render(3);
    assert_eq!(ticks(&h), [false, true, true, false, false, true, false]);
    h.click_label(".cr3");
    assert_eq!(ticks(&h), [false, false, true, false, false, true, false]);
    h.click_label(".jpeg");
    assert_eq!(ticks(&h), [false, false, true, true, false, true, false], "ô .jpeg tick được như mọi ô khác");
}

/// Ô `.jpeg` chỉ khớp đúng đuôi `.jpeg` (không gộp `.jpg`), như ở tab Tạo list: `.jpg` gõ ở ô "Đuôi khác"; `.png` và `.mp4` có ô tick riêng.
#[test]
fn transfer_jpeg_box_matches_only_jpeg_and_jpg_goes_in_the_other_extensions_box() {
    let (mut h, card) = ready("tr_jpeg_vs_jpg");
    let pics = card.root.path().join("pics");
    fs::create_dir_all(&pics).unwrap();
    for name in ["a.jpeg", "B.JPEG", "c.jpg", "D.JPG", "e.png", "f.mp4"] {
        write(&pics.join(name), name);
    }
    h.app.tools.filter.transfer.source = dir_text(&pics);

    let cases: [(&[&str], &str, &[&str]); 4] = [
        (&[".jpeg"], "", &["B.JPEG", "a.jpeg"]),
        (&[".jpeg"], "jpg", &["B.JPEG", "D.JPG", "a.jpeg", "c.jpg"]),
        (&[], "jpg", &["D.JPG", "c.jpg"]),
        (&[".png", ".mp4"], "", &["e.png", "f.mp4"]),
    ];
    for (i, (ticked, custom, expected)) in cases.into_iter().enumerate() {
        pick_exts(&mut h, ticked, custom);
        let dest = card.root.path().join(format!("luu_{i}"));
        start(&mut h, &dest);
        assert_eq!(names(&dest), expected, "ticks {ticked:?} + ô nhập {custom:?}");
    }
}

/// "Tất cả" không cần chọn đuôi nào khác: không tick, không nhập tay vẫn hợp lệ (bình thường thì báo thiếu đuôi), và hỏi nơi
/// lưu như mọi lần.
#[test]
fn transfer_all_needs_no_other_extension_choice() {
    let (mut h, card) = ready("tr_all_no_choice");
    pick_exts(&mut h, &[], "");
    h.app.click_transfer_start();
    assert_eq!(log(&h), text("msg_no_ext"));
    assert!(folder_calls(&h).is_empty());

    h.app.tools.filter.transfer.exts.all = true;
    h.app.click_transfer_start(); // hộp chọn nơi lưu bị huỷ
    assert!(h.app.tools.filter.log.is_empty(), "lỗi thiếu đuôi không còn: {}", log(&h));
    assert_eq!(folder_calls(&h).len(), 1, "đã hỏi nơi lưu");
    assert!(!h.app.tools.filter.busy && !card.out().exists());
}

/// "Tất cả" mà không có danh sách: lấy mọi file thật của thư mục nguồn (kể cả `.JPG`, `.txt`, `.RW2`, file trong thư mục
/// con), bỏ qua các ô tick và ô nhập tay, nhưng không lấy file rác của hệ điều hành.
#[test]
fn transfer_all_without_a_list_takes_every_file_except_system_junk() {
    let (mut h, card) = ready("tr_all_no_list");
    add_junk(&card);
    h.app.tools.filter.transfer.exts.all = true;

    start(&mut h, &card.out());
    assert_eq!(names(&card.out()), EVERY_CARD_FILE);
    assert_eq!(h.app.tools.filter.log.lines()[0].text, head("msg_tr_done_copy", 11, 11, &card.out()));
    assert_eq!(h.app.tools.filter.log.lines().len(), 1);
    assert!(
        card.src().join("Thumbs.db").exists() && card.src().join("._DSC0001.ARW").exists(),
        "file rác không bị đụng"
    );

    // Các ô đuôi bị bỏ qua: bỏ hết tick và gõ một đuôi không có file nào vẫn ra đúng bộ file đó.
    let out2 = card.root.path().join("out2");
    pick_exts(&mut h, &[], "xyz");
    h.app.tools.filter.transfer.exts.all = true;
    start(&mut h, &out2);
    assert_eq!(names(&out2), EVERY_CARD_FILE);

    // Không quét thư mục con: chỉ 9 file ở thư mục gốc của thẻ.
    let out3 = card.root.path().join("out3");
    h.app.tools.filter.transfer.recursive = false;
    start(&mut h, &out3);
    assert_eq!(
        names(&out3),
        [
            "DSC0001.ARW",
            "DSC0002.ARW",
            "DSC0003.CR3",
            "DSC0004.NEF",
            "DSC0005.RAF",
            "DSC0006.RW2",
            "DSC0007.DNG",
            "IMG_0100.CR2",
            "notes.txt"
        ]
    );
    no_charges(&mut h);
}

/// "Tất cả" vẫn tuân theo danh sách lọc: chỉ danh sách quyết định file nào được lấy, đuôi nào cũng được xét.
#[test]
fn transfer_all_still_obeys_the_filter_list() {
    let (mut h, card) = ready("tr_all_list");
    add_junk(&card);
    h.app.tools.filter.transfer.exts.all = true;

    // Chỉ trùng tên: mọi file mang tên đó, bất kể đuôi (kể cả `.JPG` trong thư mục con và `notes.txt`).
    let list = card.list("khach.txt", "dsc0001\nnotes\nkhong_co\n");
    h.app.tools.filter.transfer.list = dir_text(&list);
    h.app.tools.filter.transfer.match_mode = MatchMode::NameOnly;
    start(&mut h, &card.out());
    assert_eq!(names(&card.out()), ["DSC0001.ARW", "DSC0001.JPG", "notes.txt"]);
    let lines: Vec<String> = h.app.tools.filter.log.lines().iter().map(|l| l.text.clone()).collect();
    assert_eq!(
        lines,
        [
            head("msg_tr_done_copy", 3, 3, &card.out()),
            fill(text("msg_tr_missing"), &[("n", "1")]),
            "   • khong_co".to_string(),
        ]
    );

    // Khớp 100% cả tên lẫn đuôi: `DSC0001.JPG` và `notes.txt` khớp dù không phải đuôi RAW; `DSC0002.CR3` không có file.
    let out2 = card.root.path().join("out2");
    let list2 = card.list("khach2.txt", "DSC0001.JPG\nnotes.txt\nDSC0002.CR3\n");
    h.app.tools.filter.transfer.list = dir_text(&list2);
    h.app.tools.filter.transfer.match_mode = MatchMode::Exact;
    start(&mut h, &out2);
    assert_eq!(names(&out2), ["DSC0001.JPG", "notes.txt"]);
    let lines: Vec<String> = h.app.tools.filter.log.lines().iter().map(|l| l.text.clone()).collect();
    assert_eq!(
        lines,
        [
            head("msg_tr_done_copy", 2, 2, &out2),
            fill(text("msg_tr_missing"), &[("n", "1")]),
            "   • DSC0002.CR3".to_string(),
        ]
    );

    // Danh sách là thư mục ảnh khách chọn: mọi file cùng tên, kể cả RW2 mà sáu đuôi RAW của `six_raw` không quét tới.
    let picked = card.root.path().join("khach_chon");
    fs::create_dir_all(&picked).unwrap();
    write(&picked.join("DSC0006.JPG"), "jpg");
    let out3 = card.root.path().join("out3");
    h.app.tools.filter.transfer.list = dir_text(&picked);
    h.app.tools.filter.transfer.match_mode = MatchMode::NameOnly;
    start(&mut h, &out3);
    assert_eq!(names(&out3), ["DSC0006.RW2"]);
}

/// "Tất cả" với Di chuyển và không có danh sách: mọi file thật rời thư mục nguồn (và chỉ chúng); file rác ở nguyên chỗ.
#[test]
fn transfer_all_with_move_moves_every_real_file_and_leaves_the_junk() {
    let (mut h, card) = ready("tr_all_move");
    add_junk(&card);
    h.app.tools.filter.transfer.exts.all = true;
    h.app.tools.filter.transfer.action = Action::Move;

    start(&mut h, &card.out());
    assert_eq!(names(&card.out()), EVERY_CARD_FILE);
    assert_eq!(h.app.tools.filter.log.lines()[0].text, head("msg_tr_done_move", 11, 11, &card.out()));
    assert_eq!(names(&card.src()), [".DS_Store", "._DSC0001.ARW", "DSC0009.ARW.peatmp", "Thumbs.db", "desktop.ini"]);
    assert_eq!(names(&card.src().join("sub")), ["._DSC0008.ARW"]);
    assert_eq!(fs::read_to_string(card.out().join("notes.txt")).unwrap(), "ghi chu");
}

/// "Tất cả" mà thư mục nguồn không có file nào ngoài file rác: câu báo riêng (không đổ cho đuôi file), không tạo gì.
#[test]
fn transfer_all_on_a_folder_with_nothing_but_junk_says_the_folder_has_no_files() {
    let (mut h, card) = ready("tr_all_empty");
    let empty = card.root.path().join("trong");
    fs::create_dir_all(&empty).unwrap();
    write(&empty.join(".DS_Store"), "rac");
    write(&empty.join("Thumbs.db"), "rac");
    h.app.tools.filter.transfer.source = dir_text(&empty);

    // Theo đuôi đã chọn: không có file nào mang các đuôi đó.
    start(&mut h, &card.out());
    assert_eq!(log(&h), text("msg_tr_none_scanned"));

    // "Tất cả": thư mục không có file nào để quét.
    h.app.tools.filter.transfer.exts.all = true;
    start(&mut h, &card.out());
    assert_eq!(log(&h), text("msg_tr_none_scanned_all"));
    assert_eq!(h.app.tools.filter.log.lines()[0].kind, LogKind::Warning);
    assert!(!card.out().exists() && !h.app.tools.filter.busy && h.app.tools.filter.progress.is_none());
    assert_eq!(names(&empty), [".DS_Store", "Thumbs.db"]);
}
