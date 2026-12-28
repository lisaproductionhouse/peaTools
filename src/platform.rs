//! Những việc riêng của Windows (theo bản cũ): chỉ chạy một bản, khởi động cùng Windows, ẩn/hiện
//! cửa sổ khi thu xuống khay. Hệ khác dùng bản rỗng để vẫn build được.

pub use imp::*;

#[cfg(windows)]
mod imp {
    use std::ptr;

    use gpui_kit::Window;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use tray_icon::menu::{Menu, MenuEvent, MenuItem};
    use tray_icon::{
        Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    };
    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, ERROR_FILE_NOT_FOUND, GetLastError,
        HANDLE, HWND,
    };
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ, RegCloseKey,
        RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    };
    use windows_sys::Win32::System::Threading::CreateMutexW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MB_ICONWARNING, MB_OK, MessageBoxW, SW_HIDE, SW_RESTORE, SW_SHOW, SetForegroundWindow,
        ShowWindow,
    };

    // Trùng bản cũ để bản cũ và bản mới không chạy song song, và dùng lại mục khởi động đã có.
    const MUTEX_NAME: &str = "Global\\PeaMark_RS_App_Mutex";
    const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    const RUN_VALUE: &str = "PeaMark";

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(Some(0)).collect()
    }

    pub struct InstanceGuard(HANDLE);

    impl Drop for InstanceGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { CloseHandle(self.0) };
            }
        }
    }

    /// `None`: app đang chạy rồi.
    pub fn single_instance() -> Option<InstanceGuard> {
        let name = wide(MUTEX_NAME);
        let (handle, error) = unsafe {
            let handle = CreateMutexW(ptr::null(), 0, name.as_ptr());
            (handle, GetLastError())
        };
        if handle.is_null() {
            return (error != ERROR_ACCESS_DENIED).then_some(InstanceGuard(ptr::null_mut()));
        }
        if error == ERROR_ALREADY_EXISTS {
            unsafe { CloseHandle(handle) };
            return None;
        }
        Some(InstanceGuard(handle))
    }

    pub fn message_box(title: &str, text: &str) {
        let (title, text) = (wide(title), wide(text));
        unsafe {
            MessageBoxW(
                ptr::null_mut(),
                text.as_ptr(),
                title.as_ptr(),
                MB_OK | MB_ICONWARNING,
            )
        };
    }

    pub fn autostart_enabled() -> bool {
        let (path, value) = (wide(RUN_KEY), wide(RUN_VALUE));
        let mut key: HKEY = ptr::null_mut();
        unsafe {
            if RegOpenKeyExW(
                HKEY_CURRENT_USER,
                path.as_ptr(),
                0,
                KEY_QUERY_VALUE,
                &mut key,
            ) != 0
            {
                return false;
            }
            let found = RegQueryValueExW(
                key,
                value.as_ptr(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
            ) == 0;
            RegCloseKey(key);
            found
        }
    }

    pub fn set_autostart(enable: bool) -> bool {
        let (path, value) = (wide(RUN_KEY), wide(RUN_VALUE));
        let command = match std::env::current_exe() {
            Ok(exe) if enable => Some(wide(&format!("\"{}\"", exe.display()))),
            Ok(_) => None,
            Err(_) => return false,
        };
        let mut key: HKEY = ptr::null_mut();
        unsafe {
            if RegOpenKeyExW(HKEY_CURRENT_USER, path.as_ptr(), 0, KEY_SET_VALUE, &mut key) != 0 {
                return false;
            }
            let code = match &command {
                Some(data) => RegSetValueExW(
                    key,
                    value.as_ptr(),
                    0,
                    REG_SZ,
                    data.as_ptr().cast::<u8>(),
                    (data.len() * 2) as u32,
                ),
                None => match RegDeleteValueW(key, value.as_ptr()) {
                    ERROR_FILE_NOT_FOUND => 0,
                    code => code,
                },
            };
            RegCloseKey(key);
            code == 0
        }
    }

    fn hwnd(window: &Window) -> Option<HWND> {
        match HasWindowHandle::window_handle(window).ok()?.as_raw() {
            RawWindowHandle::Win32(handle) => Some(handle.hwnd.get() as HWND),
            _ => None,
        }
    }

    pub enum TrayAction {
        Open,
        Quit,
    }

    /// Biểu tượng khay; bỏ giá trị này thì biểu tượng biến mất.
    pub struct Tray {
        _icon: TrayIcon,
    }

    impl Tray {
        /// Bấm trái = mở lại; chuột phải = menu Mở / Thoát.
        pub fn show(open: &str, quit: &str, tooltip: &str) -> Option<Tray> {
            let menu = Menu::new();
            menu.append(&MenuItem::with_id("open", open, true, None))
                .ok()?;
            menu.append(&MenuItem::with_id("quit", quit, true, None))
                .ok()?;
            let icon = TrayIconBuilder::new()
                .with_menu(Box::new(menu))
                .with_menu_on_left_click(false)
                .with_tooltip(tooltip)
                .with_icon(Icon::from_resource(1, None).ok()?)
                .build()
                .ok()?;
            Some(Tray { _icon: icon })
        }

        pub fn poll(&self) -> Option<TrayAction> {
            while let Ok(event) = MenuEvent::receiver().try_recv() {
                match event.id.0.as_str() {
                    "open" => return Some(TrayAction::Open),
                    "quit" => return Some(TrayAction::Quit),
                    _ => {}
                }
            }
            while let Ok(event) = TrayIconEvent::receiver().try_recv() {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
                {
                    return Some(TrayAction::Open);
                }
            }
            None
        }
    }

    pub fn hide_window(window: &Window) {
        if let Some(hwnd) = hwnd(window) {
            unsafe { ShowWindow(hwnd, SW_HIDE) };
        }
    }

    pub fn show_window(window: &Window) {
        if let Some(hwnd) = hwnd(window) {
            unsafe {
                ShowWindow(hwnd, SW_SHOW);
                ShowWindow(hwnd, SW_RESTORE);
                SetForegroundWindow(hwnd);
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use gpui_kit::Window;

    pub struct InstanceGuard;

    /// Hệ khác chưa có khay: đóng cửa sổ là thoát.
    #[allow(dead_code)]
    pub enum TrayAction {
        Open,
        Quit,
    }

    pub struct Tray;

    impl Tray {
        pub fn show(_open: &str, _quit: &str, _tooltip: &str) -> Option<Tray> {
            None
        }

        pub fn poll(&self) -> Option<TrayAction> {
            None
        }
    }

    pub fn hide_window(_window: &Window) {}

    pub fn show_window(_window: &Window) {}

    pub fn single_instance() -> Option<InstanceGuard> {
        Some(InstanceGuard)
    }

    pub fn message_box(title: &str, text: &str) {
        eprintln!("{title}: {text}");
    }

    pub fn autostart_enabled() -> bool {
        false
    }

    pub fn set_autostart(_enable: bool) -> bool {
        true
    }
}
