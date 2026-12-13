//! Windows: mở Explorer và chọn sẵn các mục đã tính (thay cho `focus_explorer_opt` của bản Python).
//!
//! Bản Python thu nhỏ cửa sổ, chạy `explorer "<thư mục>"`, chờ 1,2 giây, giả lập phím (Space, rồi giữ Ctrl và nhấn Down
//! từng dòng) để chọn từng mục và cuối cùng nhấn Alt+Enter. Cách đó hỏng khi Explorer chậm, khi cửa sổ không lên trên
//! cùng hoặc khi người dùng đang gõ phím. Bản Rust nhờ Shell chọn thẳng bằng `SHOpenFolderAndSelectItems`.
//!
//! Bước Alt+Enter (mở hộp Properties để xem tổng dung lượng các mục đang chọn) được giữ lại, nhưng chỉ gửi khi cửa sổ
//! trên cùng đúng là cửa sổ Explorer của thư mục cuối, để phím không rơi vào một ứng dụng khác.
//!
//! Chỉ dùng `windows-sys` nên còn kiểm tra kiểu được trên Linux bằng feature `check-windows`.

use std::{
    mem::size_of,
    path::Path,
    ptr, thread,
    time::{Duration, Instant},
};

use peamark_core::tools::space::ExplorerTask;
use windows_sys::Win32::{
    System::Com::{COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize},
    UI::{
        Input::KeyboardAndMouse::{
            INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VK_MENU, VK_RETURN,
        },
        Shell::{
            Common::ITEMIDLIST, ILCreateFromPathW, ILFindLastID, ILFree, SHOpenFolderAndSelectItems, ShellExecuteW,
        },
        WindowsAndMessaging::{GetClassNameW, GetForegroundWindow, GetWindowTextW, SW_SHOWNORMAL},
    },
};

use super::win::wide;

/// Lớp cửa sổ của một cửa sổ thư mục trong Explorer.
const EXPLORER_CLASS: &str = "CabinetWClass";
/// Nghỉ giữa hai thư mục để Shell xử lý lần lượt và cửa sổ thư mục cuối nằm trên cùng.
const PAUSE_BETWEEN_FOLDERS: Duration = Duration::from_millis(250);
/// Chờ tối đa chừng này cho cửa sổ Explorer của thư mục cuối lên trên cùng trước khi bỏ qua bước Alt+Enter.
const FOREGROUND_TIMEOUT: Duration = Duration::from_secs(3);
/// Để Explorer chọn xong các mục trước khi nhấn Alt+Enter (`time.sleep(0.5)` của bản Python).
const SETTLE: Duration = Duration::from_millis(500);

/// Khởi tạo COM cho luồng hiện tại (luồng nền chưa có sẵn) và thả khi xong.
struct Com {
    initialised: bool,
}

impl Com {
    fn new() -> Com {
        // SAFETY: tham số đầu phải null; cờ hợp lệ.
        let hr = unsafe { CoInitializeEx(ptr::null(), (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32) };
        // S_OK và S_FALSE (đã khởi tạo cùng kiểu) đều cần một CoUninitialize tương ứng. RPC_E_CHANGED_MODE (luồng đã khởi
        // tạo kiểu khác) là mã lỗi: dùng tiếp COM sẵn có và không được gọi CoUninitialize.
        Com { initialised: hr >= 0 }
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.initialised {
            // SAFETY: cặp với CoInitializeEx thành công ở `new`, trên cùng luồng.
            unsafe { CoUninitialize() };
        }
    }
}

/// PIDL tuyệt đối của một đường dẫn, tự giải phóng.
struct Pidl(*mut ITEMIDLIST);

impl Pidl {
    /// `None` nếu đường dẫn không tồn tại (mục đã bị xoá hoặc đổi tên sau khi quét).
    fn from_path(path: &Path) -> Option<Pidl> {
        let text = wide(&path.to_string_lossy());
        // SAFETY: `text` kết thúc bằng 0 và sống suốt lời gọi.
        let pidl = unsafe { ILCreateFromPathW(text.as_ptr()) };
        (!pidl.is_null()).then_some(Pidl(pidl))
    }

    /// Phần cuối của PIDL (tương đối với thư mục cha). Con trỏ trả về nằm trong chính PIDL này.
    fn last_id(&self) -> *const ITEMIDLIST {
        // SAFETY: `self.0` là PIDL hợp lệ.
        unsafe { ILFindLastID(self.0) }
    }
}

impl Drop for Pidl {
    fn drop(&mut self) {
        // SAFETY: PIDL do ILCreateFromPathW cấp, giải phóng đúng một lần.
        unsafe { ILFree(self.0) };
    }
}

fn hresult_error(what: &str, hr: i32) -> String {
    format!("{what} lỗi 0x{:08X}", hr as u32)
}

/// Mở thư mục mà không chọn gì (khi không còn mục nào để chọn).
fn open_folder(dir: &Path) -> Result<(), String> {
    let (verb, target) = (wide("open"), wide(&dir.to_string_lossy()));
    // SAFETY: các chuỗi UTF-16 kết thúc bằng 0 và sống suốt lời gọi; các tham số còn lại có thể null.
    let rc = unsafe {
        ShellExecuteW(ptr::null_mut(), verb.as_ptr(), target.as_ptr(), ptr::null(), ptr::null(), SW_SHOWNORMAL)
    };
    // Quy ước của ShellExecute: giá trị trả về lớn hơn 32 là thành công.
    if rc as usize > 32 { Ok(()) } else { Err(format!("ShellExecute lỗi (mã {})", rc as usize)) }
}

/// Mở thư mục `dir` trong Explorer và chọn các mục `names` (tên trực tiếp trong thư mục đó).
fn select_in_folder(dir: &Path, names: &[String]) -> Result<(), String> {
    let folder = Pidl::from_path(dir).ok_or_else(|| "thư mục không còn tồn tại".to_string())?;
    // Mục đã bị xoá hoặc đổi tên sau khi quét thì bỏ qua, không làm hỏng cả lần chọn.
    let children: Vec<Pidl> = names.iter().filter_map(|name| Pidl::from_path(&dir.join(name))).collect();
    if children.is_empty() {
        return open_folder(dir);
    }
    let relative: Vec<*const ITEMIDLIST> = children.iter().map(Pidl::last_id).collect();
    // SAFETY: `folder` và `children` sống tới hết lời gọi; `relative` chỉ trỏ vào các PIDL trong `children`.
    let hr = unsafe { SHOpenFolderAndSelectItems(folder.0, relative.len() as u32, relative.as_ptr(), 0) };
    if hr < 0 { Err(hresult_error("SHOpenFolderAndSelectItems", hr)) } else { Ok(()) }
}

/// Tiêu đề cửa sổ Explorer có chứa tên thư mục không (không phân biệt hoa thường)? Giống
/// `os.path.basename(d_path).lower() in title.lower()` của bản Python; thư mục gốc ổ đĩa không có tên nên luôn khớp.
fn title_matches(dir: &Path, title: &str) -> bool {
    let name = dir.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    title.to_lowercase().contains(&name)
}

/// Tiêu đề của cửa sổ trên cùng nếu đó là một cửa sổ thư mục Explorer.
fn foreground_explorer_title() -> Option<String> {
    // SAFETY: các bộ đệm là mảng cục bộ có kích thước đúng như đã truyền; HWND chỉ dùng trong lời gọi này.
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return None;
        }
        let mut class = [0u16; 64];
        let n = GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32);
        if n <= 0 || String::from_utf16_lossy(&class[..n as usize]) != EXPLORER_CLASS {
            return None;
        }
        let mut title = [0u16; 512];
        let n = GetWindowTextW(hwnd, title.as_mut_ptr(), title.len() as i32);
        Some(String::from_utf16_lossy(&title[..n.max(0) as usize]))
    }
}

/// Chờ tối đa `timeout` cho cửa sổ trên cùng là Explorer của thư mục `dir`.
fn wait_for_explorer(dir: &Path, timeout: Duration) -> bool {
    let start = Instant::now();
    loop {
        if foreground_explorer_title().is_some_and(|title| title_matches(dir, &title)) {
            return true;
        }
        if start.elapsed() >= timeout {
            return false;
        }
        thread::sleep(Duration::from_millis(100));
    }
}

fn key_event(vk: u16, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: if up { KEYEVENTF_KEYUP } else { 0 },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn send(inputs: &[INPUT]) -> u32 {
    // SAFETY: `inputs` hợp lệ trong suốt lời gọi và `size_of::<INPUT>()` đúng kích thước phần tử.
    unsafe { SendInput(inputs.len() as u32, inputs.as_ptr(), size_of::<INPUT>() as i32) }
}

/// Alt+Enter: mở hộp Properties của các mục đang chọn.
fn press_alt_enter() -> Result<(), String> {
    let sequence =
        [key_event(VK_MENU, false), key_event(VK_RETURN, false), key_event(VK_RETURN, true), key_event(VK_MENU, true)];
    if send(&sequence) as usize == sequence.len() {
        return Ok(());
    }
    // Không gửi đủ (bị chặn): nhả phím cho chắc để Alt không bị kẹt.
    send(&[key_event(VK_RETURN, true), key_event(VK_MENU, true)]);
    Err("không gửi được phím Alt+Enter".to_string())
}

/// `focus_explorer_opt`: mở từng thư mục và chọn các mục, rồi hiện hộp Properties của thư mục cuối.
///
/// Chạy trên luồng nền (có nghỉ giữa các bước). Lỗi ở một thư mục không chặn các thư mục còn lại; mọi lỗi được gộp
/// thành một chuỗi.
pub fn reveal(tasks: &[ExplorerTask]) -> Result<(), String> {
    let _com = Com::new();
    let mut failures = Vec::new();
    for (i, task) in tasks.iter().enumerate() {
        if i > 0 {
            thread::sleep(PAUSE_BETWEEN_FOLDERS);
        }
        if let Err(e) = select_in_folder(&task.dir, &task.names) {
            failures.push(format!("{}: {e}", task.dir.display()));
        }
    }
    if let Some(last) = tasks.last()
        && wait_for_explorer(&last.dir, FOREGROUND_TIMEOUT)
    {
        thread::sleep(SETTLE);
        if let Err(e) = press_alt_enter() {
            failures.push(e);
        }
    }
    if failures.is_empty() { Ok(()) } else { Err(failures.join("; ")) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_must_contain_the_folder_name() {
        let dir = Path::new("D:/Photos/Wedding_2026");
        assert!(title_matches(dir, "Wedding_2026"));
        assert!(title_matches(dir, "wedding_2026 - File Explorer"));
        assert!(title_matches(dir, "D:\\Photos\\WEDDING_2026"));
        assert!(!title_matches(dir, "Downloads"));
        assert!(!title_matches(dir, ""));
    }

    #[test]
    fn drive_roots_match_any_title_like_the_original() {
        // Trên Windows `Path::new("D:\\").file_name()` là `None` (như `os.path.basename("D:\\") == ""`).
        assert!(title_matches(Path::new(""), "Local Disk (D:)"));
    }

    #[test]
    fn alt_enter_is_four_keyboard_events() {
        let down = key_event(VK_MENU, false);
        let up = key_event(VK_RETURN, true);
        assert_eq!(down.r#type, INPUT_KEYBOARD);
        // SAFETY: `key_event` luôn tạo biến thể `ki`.
        unsafe {
            assert_eq!(down.Anonymous.ki.wVk, VK_MENU);
            assert_eq!(down.Anonymous.ki.dwFlags, 0);
            assert_eq!(up.Anonymous.ki.wVk, VK_RETURN);
            assert_eq!(up.Anonymous.ki.dwFlags, KEYEVENTF_KEYUP);
        }
    }

    #[test]
    fn hresults_print_as_unsigned_hex() {
        assert_eq!(hresult_error("X", 0x8000_4005_u32 as i32), "X lỗi 0x80004005");
    }
}
