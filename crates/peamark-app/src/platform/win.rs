//! Windows: chạy một bản duy nhất (mutex), hộp thoại thông báo, khởi động cùng Windows (Registry).
//!
//! Chỉ dùng `windows-sys` (khai báo FFI thuần), nên file này còn kiểm tra kiểu được trên Linux bằng feature
//! `check-windows`. Không dùng `std::os::windows` vì nó không có trên Linux.

use std::ptr;

use windows_sys::Win32::{
    Foundation::{
        CloseHandle, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, ERROR_FILE_NOT_FOUND, GetLastError, HANDLE, POINT, RECT,
    },
    Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint},
    System::{
        Registry::{
            HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ, RegCloseKey, RegDeleteValueW,
            RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
        },
        Threading::CreateMutexW,
    },
    UI::{
        HiDpi::{
            DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI,
            SetProcessDpiAwarenessContext,
        },
        WindowsAndMessaging::{MB_ICONWARNING, MB_OK, MessageBoxW},
    },
};

use super::WorkArea;

/// Tên mutex của bản Rust. Khác tên của bản Python (`Global\PeaMark_App_Mutex`) để hai bản chạy song song được trong
/// lúc đối chiếu; khi bỏ bản Python chỉ cần đổi lại hằng này.
const MUTEX_NAME: &str = "Global\\PeaMark_RS_App_Mutex";

/// Khoá Registry và tên giá trị giống bản Python, nên bật ở bản nào cũng thay đúng mục khởi động của bản kia.
const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_VALUE: &str = "PeaMark";

pub(super) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Có bản khác của PeaTools đang chạy.
#[derive(Debug)]
pub struct AlreadyRunning;

/// Giữ mutex suốt vòng đời tiến trình; thả khi thoát.
pub struct InstanceGuard(HANDLE);

impl Drop for InstanceGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `self.0` là handle do CreateMutexW trả về và chưa đóng.
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

/// `win32event.CreateMutex` + kiểm tra `ERROR_ALREADY_EXISTS` của bản Python.
pub fn acquire_single_instance() -> Result<InstanceGuard, AlreadyRunning> {
    let name = wide(MUTEX_NAME);
    // SAFETY: `name` là chuỗi UTF-16 kết thúc bằng 0 và sống suốt lời gọi; tham số bảo mật null là hợp lệ.
    let (handle, err) = unsafe {
        let handle = CreateMutexW(ptr::null(), 0, name.as_ptr());
        // Phải đọc mã lỗi ngay sau CreateMutexW.
        (handle, GetLastError())
    };
    if handle.is_null() {
        // Mutex tồn tại nhưng do tiến trình quyền cao hơn/người dùng khác tạo: cũng là "đang chạy".
        return if err == ERROR_ACCESS_DENIED {
            Err(AlreadyRunning)
        } else {
            // Lỗi lạ: không chặn người dùng mở app vì một mutex hỏng.
            Ok(InstanceGuard(ptr::null_mut()))
        };
    }
    if err == ERROR_ALREADY_EXISTS {
        // SAFETY: handle vừa nhận được, đóng đúng một lần.
        unsafe {
            CloseHandle(handle);
        }
        return Err(AlreadyRunning);
    }
    Ok(InstanceGuard(handle))
}

/// `MessageBoxW(0, text, title, MB_ICONWARNING)` (không cần cửa sổ cha, dùng được trước khi tạo giao diện).
pub fn show_message_box(title: &str, text: &str) {
    let (title, text) = (wide(title), wide(text));
    // SAFETY: hai chuỗi UTF-16 kết thúc bằng 0, sống suốt lời gọi.
    unsafe {
        MessageBoxW(ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONWARNING);
    }
}

/// Bật nhận biết DPI theo từng màn hình (PerMonitorV2) ngay từ đầu tiến trình. Manifest nhúng trong `.exe` đã khai báo
/// điều này (khi đó lời gọi bị từ chối, vô hại); hàm chỉ bảo đảm các phép đo màn hình bên dưới luôn ra điểm ảnh thật kể
/// cả khi manifest không nhúng được (winit cũng làm đúng việc này, nhưng chỉ sau khi ta đã đo xong).
pub fn init_dpi_awareness() {
    // SAFETY: hằng số hợp lệ của Win32; kết quả (thất bại nghĩa là đã có chế độ DPI) không cần dùng.
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

/// Vùng làm việc (không gồm thanh tác vụ) của màn hình chính, theo điểm logic của egui: `rcWork` chia cho hệ số thu
/// phóng hiện tại của chính màn hình đó. Hỏi không được thì `None` (cửa sổ dùng kích thước mặc định).
pub fn primary_work_area() -> Option<WorkArea> {
    let empty = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, rcMonitor: empty, rcWork: empty, dwFlags: 0 };
    let (mut dpi_x, mut dpi_y) = (0u32, 0u32);
    // SAFETY: `MONITOR_DEFAULTTOPRIMARY` luôn cho ra màn hình chính (vẫn kiểm tra NULL); `info` có `cbSize` đúng; các con
    // trỏ chỉ tới biến cục bộ còn sống suốt lời gọi.
    let scale = unsafe {
        let monitor = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        if monitor.is_null() || GetMonitorInfoW(monitor, &mut info) == 0 {
            return None;
        }
        // HRESULT âm là lỗi: coi như màn hình 100%.
        if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) >= 0 && dpi_x > 0 {
            dpi_x as f32 / 96.0
        } else {
            1.0
        }
    };
    let work = info.rcWork;
    WorkArea::from_pixels(work.left, work.top, work.right, work.bottom, scale)
}

pub fn autostart_supported() -> bool {
    true
}

/// `is_autostart_enabled`: chỉ kiểm tra giá trị `PeaMark` có tồn tại trong khoá Run của người dùng hiện tại.
pub fn autostart_enabled() -> bool {
    let (key_path, value) = (wide(RUN_KEY), wide(RUN_VALUE));
    let mut key: HKEY = ptr::null_mut();
    // SAFETY: các chuỗi UTF-16 kết thúc bằng 0; `key` chỉ được dùng khi mở thành công và được đóng lại.
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, key_path.as_ptr(), 0, KEY_QUERY_VALUE, &mut key) != 0 {
            return false;
        }
        let found =
            RegQueryValueExW(key, value.as_ptr(), ptr::null(), ptr::null_mut(), ptr::null_mut(), ptr::null_mut()) == 0;
        RegCloseKey(key);
        found
    }
}

/// `set_autostart`: bật thì ghi đường dẫn file .exe hiện tại (có ngoặc kép), tắt thì xoá giá trị (không có cũng không lỗi).
pub fn set_autostart(enable: bool) -> Result<(), String> {
    let (key_path, value) = (wide(RUN_KEY), wide(RUN_VALUE));
    let command = if enable {
        let exe = std::env::current_exe().map_err(|e| format!("không xác định được đường dẫn app: {e}"))?;
        Some(wide(&format!("\"{}\"", exe.display())))
    } else {
        None
    };
    let mut key: HKEY = ptr::null_mut();
    // SAFETY: như `autostart_enabled`; dữ liệu REG_SZ gồm cả ký tự kết thúc 0, độ dài tính bằng byte.
    unsafe {
        let rc = RegOpenKeyExW(HKEY_CURRENT_USER, key_path.as_ptr(), 0, KEY_SET_VALUE, &mut key);
        if rc != 0 {
            return Err(format!("không mở được khoá Registry (mã {rc})"));
        }
        let rc = match &command {
            Some(data) => {
                RegSetValueExW(key, value.as_ptr(), 0, REG_SZ, data.as_ptr().cast::<u8>(), (data.len() * 2) as u32)
            }
            None => {
                let rc = RegDeleteValueW(key, value.as_ptr());
                if rc == ERROR_FILE_NOT_FOUND { 0 } else { rc }
            }
        };
        RegCloseKey(key);
        if rc != 0 {
            return Err(format!("không ghi được Registry (mã {rc})"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_strings_are_nul_terminated_utf16() {
        assert_eq!(wide("Ab"), vec![0x41, 0x62, 0]);
        assert_eq!(wide("ệ"), vec![0x1EC7, 0]);
        // Ký tự ngoài BMP cần cặp surrogate.
        assert_eq!(wide("😀"), vec![0xD83D, 0xDE00, 0]);
    }
}
