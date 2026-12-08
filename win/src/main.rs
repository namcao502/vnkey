//! VnKey for Windows: Vietnamese input as a tray app around vnkey-core.
//!
//! Ctrl+Shift or a left click on the tray icon toggles Vietnamese / English;
//! the right-click menu holds the settings. Debug builds keep a console for logs.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod browser;
mod hook;
mod icon;
mod keys;
mod tray;
mod updater;

use std::ptr::null_mut;
use std::time::Duration;

use vnkey_win::{reg, settings, update};

use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, MSG,
    WH_KEYBOARD_LL, WH_MOUSE_LL,
};

/// Holds a named mutex for the process lifetime; `None` if another VnKey already runs,
/// since two copies would both rewrite every key.
fn single_instance() -> Option<HANDLE> {
    let name = reg::wide(r"Local\VnKey.SingleInstance");
    // SAFETY: the name is NUL-terminated; a winning handle is intentionally kept until exit.
    unsafe {
        let mutex = CreateMutexW(null_mut(), 0, name.as_ptr());
        if mutex.is_null() {
            return None;
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            // Our handle would keep the mutex alive after the other copy exits.
            CloseHandle(mutex);
            return None;
        }
        Some(mutex)
    }
}

/// After a self-update the old copy is still exiting; wait up to 10 s for its lock.
fn single_instance_after_update() -> Option<HANDLE> {
    for _ in 0..50 {
        if let Some(mutex) = single_instance() {
            return Some(mutex);
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    None
}

/// "--updated v1.2.3" is passed by the previous version after it installed this one.
fn updated_to() -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    let position = args.iter().position(|arg| arg == "--updated")?;
    args.get(position + 1).cloned()
}

fn main() {
    // SAFETY: called once at startup, before any window exists. Crisp icons at any scaling.
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let updated = updated_to();
    let instance = if updated.is_some() { single_instance_after_update() } else { single_instance() };
    let Some(_instance) = instance else {
        tray::show_error("VnKey đang chạy rồi (xem icon ở khay hệ thống).");
        return;
    };
    if let Some(dir) = std::env::current_exe().ok().and_then(|exe| exe.parent().map(|dir| dir.to_path_buf())) {
        update::cleanup_old_files(&dir);
    }

    let config = settings::load();
    // The hook must know its state before the tray draws the first icon from it.
    hook::init(&config, null_mut());

    // SAFETY: plain Win32 calls; the hooks live until the message loop ends on this thread.
    unsafe {
        let module = GetModuleHandleW(null_mut());
        let keyboard = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook::keyboard_proc), module, 0);
        let mouse = SetWindowsHookExW(WH_MOUSE_LL, Some(hook::mouse_proc), module, 0);
        if keyboard.is_null() || mouse.is_null() {
            tray::show_error(&format!("Không cài được hook bàn phím: {}", std::io::Error::last_os_error()));
            return;
        }
        let Some(hwnd) = tray::create(config) else {
            tray::show_error("Không tạo được icon ở khay hệ thống.");
            return;
        };
        hook::set_notify_window(hwnd);
        if let Some(tag) = updated {
            tray::show_balloon("VnKey đã được cập nhật", &format!("Đang dùng phiên bản {tag}."));
            update::refresh_shell_icons();
        }

        // Hooks and the tray window are both served by this thread's message loop.
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        UnhookWindowsHookEx(keyboard);
        UnhookWindowsHookEx(mouse);
    }
}
