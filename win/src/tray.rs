//! Notification-area icon, its menu, and the hidden window that receives their messages.

use std::cell::RefCell;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu, DestroyWindow,
    GetCursorPos,
    MessageBoxW, PostMessageW, PostQuitMessage, RegisterClassW, RegisterWindowMessageW, SetForegroundWindow,
    TrackPopupMenu, HICON, MB_ICONERROR, MB_ICONINFORMATION, MB_OK, MF_CHECKED, MF_SEPARATOR, MF_STRING,
    TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_APP, WM_DESTROY, WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP, WM_SETTINGCHANGE,
    WM_TIMER, WNDCLASSW, WS_OVERLAPPED,
};

use vnkey_win::ipc::{TRAY_WINDOW_CLASS, WM_CHECK_UPDATE, WM_CONFIG_CHANGED};
use vnkey_win::reg::wide;
use vnkey_win::settings::{self, Config};
use vnkey_win::update::{self, Outcome};

use crate::hook;
use crate::icon::{create_letter_icon, taskbar_is_light, tray_icon_size};
use crate::updater::{self, WM_UPDATE_DONE};

/// Mouse events on the tray icon.
const WM_TRAY: u32 = WM_APP + 1;
/// Posted by the keyboard hook after the hotkey toggled Vietnamese input.
pub const WM_STATE_CHANGED: u32 = WM_APP + 2;

const ID_VIETNAMESE: usize = 1;
const ID_NEW_TONE: usize = 2;
const ID_AUTOSTART: usize = 3;
const ID_EXIT: usize = 4;
const ID_SETTINGS: usize = 5;
const ID_CHECK_UPDATE: usize = 6;

struct Tray {
    hwnd: HWND,
    icon: HICON,
    config: Config,
    /// Explorer broadcasts this after a restart; the icon must be added again.
    taskbar_created: u32,
}

thread_local! {
    static TRAY: RefCell<Option<Tray>> = const { RefCell::new(None) };
}

fn message_box(text: &str, icon: u32) {
    // SAFETY: both strings are NUL-terminated and outlive the call.
    unsafe { MessageBoxW(null_mut(), wide(text).as_ptr(), wide("VnKey").as_ptr(), MB_OK | icon) };
}

pub fn show_error(text: &str) {
    message_box(text, MB_ICONERROR);
}

fn show_info(text: &str) {
    message_box(text, MB_ICONINFORMATION);
}

/// A notification balloon from the tray icon (a toast on Windows 10 and later).
pub fn show_balloon(title: &str, text: &str) {
    let Some(hwnd) = TRAY.with(|cell| cell.borrow().as_ref().map(|tray| tray.hwnd)) else {
        return;
    };
    // SAFETY: NOTIFYICONDATAW is plain data; only the info fields are modified.
    unsafe {
        let mut data: NOTIFYICONDATAW = std::mem::zeroed();
        data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = hwnd;
        data.uFlags = NIF_INFO;
        data.dwInfoFlags = NIIF_INFO;
        for (slot, unit) in data.szInfoTitle.iter_mut().zip(title.encode_utf16().take(63)) {
            *slot = unit;
        }
        for (slot, unit) in data.szInfo.iter_mut().zip(text.encode_utf16().take(255)) {
            *slot = unit;
        }
        Shell_NotifyIconW(NIM_MODIFY, &data);
    }
}

/// Creates the hidden window and the tray icon. Must run on the thread that pumps messages.
pub fn create(config: Config) -> Option<HWND> {
    let class_name = wide(TRAY_WINDOW_CLASS);
    // SAFETY: the class and window use this module's window procedure and live for the process.
    let hwnd = unsafe {
        let instance = GetModuleHandleW(null_mut());
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            lpszClassName: class_name.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassW(&class);
        // A real (never shown) top-level window: it receives WM_SETTINGCHANGE and can own the menu.
        CreateWindowExW(0, class_name.as_ptr(), class_name.as_ptr(), WS_OVERLAPPED, 0, 0, 0, 0, null_mut(), null_mut(), instance, null_mut())
    };
    if hwnd.is_null() {
        return None;
    }
    // SAFETY: the string is NUL-terminated.
    let taskbar_created = unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) };
    let tray = Tray { hwnd, icon: null_mut(), config, taskbar_created };
    TRAY.with(|cell| *cell.borrow_mut() = Some(tray));
    update_icon(NIM_ADD);
    updater::start_timers(hwnd);
    Some(hwnd)
}

/// Redraws the icon for the current state and theme, then adds or modifies it.
/// No RefCell borrow is held across Shell calls: they may re-enter the window procedure.
fn update_icon(message: u32) {
    let Some(hwnd) = TRAY.with(|cell| cell.borrow().as_ref().map(|tray| tray.hwnd)) else {
        return;
    };
    let hotkey = current_config().map(|config| config.toggle_hotkey.label()).unwrap_or_default();
    let enabled = hook::is_enabled();
    let icon = create_letter_icon(if enabled { 'V' } else { 'E' }, taskbar_is_light(), tray_icon_size());
    let language = if enabled { "Tiếng Việt" } else { "English" };
    let tip = format!("VnKey - {language} ({hotkey})");
    // SAFETY: NOTIFYICONDATAW is plain data; the shell copies the icon during the call.
    unsafe {
        let mut data: NOTIFYICONDATAW = std::mem::zeroed();
        data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = hwnd;
        data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        data.uCallbackMessage = WM_TRAY;
        data.hIcon = icon;
        for (slot, unit) in data.szTip.iter_mut().zip(tip.encode_utf16()) {
            *slot = unit;
        }
        Shell_NotifyIconW(message, &data);
    }
    let old = TRAY.with(|cell| cell.borrow_mut().as_mut().map(|tray| std::mem::replace(&mut tray.icon, icon)));
    if let Some(old) = old {
        if !old.is_null() {
            // SAFETY: the old icon is no longer used by the shell.
            unsafe { DestroyIcon(old) };
        }
    }
}

fn remove_icon(hwnd: HWND) {
    // SAFETY: deleting needs only the window handle and icon id (0).
    unsafe {
        let mut data: NOTIFYICONDATAW = std::mem::zeroed();
        data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = hwnd;
        Shell_NotifyIconW(NIM_DELETE, &data);
    }
}

fn current_config() -> Option<Config> {
    TRAY.with(|cell| cell.borrow().as_ref().map(|tray| tray.config.clone()))
}

/// Saves a change through config.json and keeps the in-memory copy in step.
fn persist(change: impl FnOnce(&mut Config)) -> Option<Config> {
    match settings::update(change) {
        Ok(config) => {
            TRAY.with(|cell| {
                if let Some(tray) = cell.borrow_mut().as_mut() {
                    tray.config = config.clone();
                }
            });
            Some(config)
        }
        Err(err) => {
            eprintln!("Cannot save settings: {err}");
            None
        }
    }
}

/// The settings window saved config.json: apply everything except the on/off state we own.
fn reload_config() {
    let config = settings::load();
    hook::apply_config(&config);
    TRAY.with(|cell| {
        if let Some(tray) = cell.borrow_mut().as_mut() {
            tray.config = config;
        }
    });
    update_icon(NIM_MODIFY);
}

fn check_updates_now(hwnd: HWND) {
    if !updater::start(hwnd, true) {
        show_info("VnKey đang kiểm tra cập nhật, vui lòng đợi.");
    }
}

/// The update worker finished: record the check, report manual checks, restart after an install.
fn on_update_done(hwnd: HWND) {
    let Some((manual, result)) = updater::take_result() else {
        return;
    };
    match result {
        Ok(Outcome::UpToDate) => {
            persist(|config| config.last_update_check = update::unix_now());
            if manual {
                show_info(&format!("Bạn đang dùng bản mới nhất (VnKey {}).", update::CURRENT_VERSION));
            }
        }
        Ok(Outcome::Installed(tag)) => {
            persist(|config| config.last_update_check = update::unix_now());
            restart_after_update(hwnd, &tag);
        }
        Err(err) => {
            eprintln!("Update check failed: {err}");
            if manual {
                show_error(&format!("Không kiểm tra được cập nhật: {err}"));
            }
        }
    }
}

/// Starts the freshly installed exe, then exits; it waits for our single-instance lock.
fn restart_after_update(hwnd: HWND, tag: &str) {
    // current_exe() may already report the renamed *.old file, so rebuild the name.
    let launched = settings::main_exe_path().and_then(|exe| std::process::Command::new(exe).args(["--updated", tag]).spawn());
    match launched {
        // SAFETY: destroying our own window ends the message loop and the process.
        Ok(_) => unsafe {
            DestroyWindow(hwnd);
        },
        Err(err) => show_error(&format!("Đã cài bản {tag} nhưng không khởi động lại được: {err}. Hãy mở lại VnKey.")),
    }
}

fn open_settings() {
    let launched = std::env::current_exe()
        .map(|exe| exe.with_file_name(settings::SETTINGS_EXE))
        .and_then(|path| std::process::Command::new(path).spawn());
    if let Err(err) = launched {
        show_error(&format!("Không mở được cửa sổ cài đặt ({}): {err}", settings::SETTINGS_EXE));
    }
}

/// Vietnamese on/off changed (click, menu or Ctrl+Shift): redraw and remember it.
fn on_vietnamese_changed() {
    let enabled = hook::is_enabled();
    update_icon(NIM_MODIFY);
    persist(|config| config.vietnamese = enabled);
}

fn toggle_vietnamese() {
    hook::set_enabled(!hook::is_enabled());
    on_vietnamese_changed();
}

fn show_menu(hwnd: HWND) {
    let Some(config) = current_config() else {
        return;
    };
    let checked = |on: bool| if on { MF_STRING | MF_CHECKED } else { MF_STRING };
    // The tab right-aligns the hotkey in the menu, like built-in accelerator text.
    let vietnamese_label = format!("Tiếng Việt{}{}", '\u{9}', config.toggle_hotkey.label());
    let items = [
        (checked(hook::is_enabled()), ID_VIETNAMESE, vietnamese_label.as_str()),
        (MF_SEPARATOR, 0, ""),
        (checked(config.new_tone_style), ID_NEW_TONE, "Đặt dấu kiểu mới (hoà, thuỷ)"),
        (checked(settings::starts_with_windows()), ID_AUTOSTART, "Khởi động cùng Windows"),
        (MF_SEPARATOR, 0, ""),
        (MF_STRING, ID_CHECK_UPDATE, "Kiểm tra cập nhật"),
        (MF_STRING, ID_SETTINGS, "Cài đặt..."),
        (MF_STRING, ID_EXIT, "Thoát"),
    ];
    // SAFETY: the menu is created, shown and destroyed here; strings outlive each AppendMenuW call.
    let command = unsafe {
        let menu = CreatePopupMenu();
        for (flags, id, text) in items {
            AppendMenuW(menu, flags, id, wide(text).as_ptr());
        }
        let mut point = POINT { x: 0, y: 0 };
        GetCursorPos(&mut point);
        // Without this the menu does not close when the user clicks elsewhere.
        SetForegroundWindow(hwnd);
        let command = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, point.x, point.y, 0, hwnd, null_mut());
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);
        command as usize
    };
    run_command(hwnd, command);
}

fn run_command(hwnd: HWND, command: usize) {
    match command {
        ID_VIETNAMESE => toggle_vietnamese(),
        ID_NEW_TONE => {
            if let Some(config) = persist(|config| config.new_tone_style = !config.new_tone_style) {
                hook::apply_config(&config);
            }
        }
        ID_AUTOSTART => {
            let result = settings::main_exe_path()
                .and_then(|exe| settings::set_starts_with_windows(!settings::starts_with_windows(), &exe));
            if let Err(err) = result {
                show_error(&format!("Không đổi được chế độ khởi động cùng Windows: {err}"));
            }
        }
        ID_CHECK_UPDATE => check_updates_now(hwnd),
        ID_SETTINGS => open_settings(),
        // SAFETY: destroying our own window; WM_DESTROY removes the icon and ends the loop.
        ID_EXIT => unsafe {
            DestroyWindow(hwnd);
        },
        _ => {}
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let taskbar_created = TRAY.with(|cell| cell.try_borrow().ok().and_then(|tray| tray.as_ref().map(|t| t.taskbar_created)));
    match message {
        WM_TRAY => {
            match lparam as u32 {
                WM_LBUTTONUP => toggle_vietnamese(),
                WM_RBUTTONUP => show_menu(hwnd),
                _ => {}
            }
            0
        }
        WM_STATE_CHANGED => {
            on_vietnamese_changed();
            0
        }
        WM_CONFIG_CHANGED => {
            reload_config();
            0
        }
        WM_CHECK_UPDATE => {
            check_updates_now(hwnd);
            0
        }
        WM_UPDATE_DONE => {
            on_update_done(hwnd);
            0
        }
        WM_TIMER => {
            if let Some(config) = current_config() {
                updater::on_timer(hwnd, wparam, &config);
            }
            0
        }
        WM_DESTROY => {
            remove_icon(hwnd);
            // SAFETY: ends this thread's message loop.
            unsafe { PostQuitMessage(0) };
            0
        }
        _ if Some(message) == taskbar_created => {
            update_icon(NIM_ADD);
            0
        }
        _ => {
            if message == WM_SETTINGCHANGE {
                // The taskbar theme may have switched between light and dark.
                update_icon(NIM_MODIFY);
            }
            // SAFETY: default handling with the unchanged arguments.
            unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
        }
    }
}
