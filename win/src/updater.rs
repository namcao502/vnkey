//! Runs a user-requested update check on a worker thread and hands the result back to the tray window.
//! Network work must never run on the hook thread: a slow hook makes Windows drop it.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use vnkey_win::update::{self, Outcome};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

/// Posted to the tray window when a check finished; read it with `take_result`.
pub const WM_UPDATE_DONE: u32 = WM_APP + 4;

static RUNNING: AtomicBool = AtomicBool::new(false);
/// Outcome of the last finished check.
static RESULT: Mutex<Option<Result<Outcome, String>>> = Mutex::new(None);

/// Starts a check in the background. Returns false if one is already running.
pub fn start(hwnd: HWND) -> bool {
    if RUNNING.swap(true, Ordering::SeqCst) {
        return false;
    }
    // HWND is a raw pointer (not Send); carry it as an integer.
    let target = hwnd as isize;
    std::thread::spawn(move || {
        let result = update::check_and_install();
        *RESULT.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(result);
        RUNNING.store(false, Ordering::SeqCst);
        // SAFETY: posting to the tray window; it outlives the process's useful work.
        unsafe { PostMessageW(target as HWND, WM_UPDATE_DONE, 0, 0) };
    });
    true
}

pub fn take_result() -> Option<Result<Outcome, String>> {
    RESULT.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take()
}
