//! Messages between the settings window and the tray app (separate processes).

use std::ptr::null;

use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowW, IsIconic, PostMessageW, SetForegroundWindow, ShowWindow, SW_RESTORE, WM_APP,
};

use crate::reg::wide;

/// Class and title of the tray app's hidden window.
pub const TRAY_WINDOW_CLASS: &str = "VnKeyTrayWindow";
/// Title of the settings window; must match `title` in settings-ui/ui/settings.slint.
pub const SETTINGS_WINDOW_TITLE: &str = "Cài đặt VnKey";
/// Posted to the tray window after config.json changed: reload it.
pub const WM_CONFIG_CHANGED: u32 = WM_APP + 3;
/// Posted to the tray window by "Kiểm tra cập nhật" in the settings window.
pub const WM_CHECK_UPDATE: u32 = WM_APP + 5;

fn post_to_tray(message: u32) -> bool {
    let name = wide(TRAY_WINDOW_CLASS);
    // SAFETY: the name is NUL-terminated; posting to another process's window is allowed.
    unsafe {
        let hwnd = FindWindowW(name.as_ptr(), name.as_ptr());
        !hwnd.is_null() && PostMessageW(hwnd, message, 0, 0) != 0
    }
}

/// Tells a running tray app to reload config.json. Returns false if it is not running.
pub fn notify_config_changed() -> bool {
    post_to_tray(WM_CONFIG_CHANGED)
}

/// Asks a running tray app to check for updates now. Returns false if it is not running.
pub fn request_update_check() -> bool {
    post_to_tray(WM_CHECK_UPDATE)
}

/// Brings the top-level window titled `title` to the front. Returns false if there is none.
pub fn focus_window(title: &str) -> bool {
    let title = wide(title);
    // SAFETY: the title is NUL-terminated; the calls only act on the window found.
    unsafe {
        let hwnd = FindWindowW(null(), title.as_ptr());
        if hwnd.is_null() {
            return false;
        }
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        }
        SetForegroundWindow(hwnd);
        true
    }
}
