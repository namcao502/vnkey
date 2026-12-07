//! Runs update checks on a worker thread and hands the result back to the tray window.
//! Network work must never run on the hook thread: a slow hook makes Windows drop it.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use vnkey_win::settings::Config;
use vnkey_win::update::{self, Outcome};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::{KillTimer, PostMessageW, SetTimer, WM_APP};

/// Posted to the tray window when a check finished; read it with `take_result`.
pub const WM_UPDATE_DONE: u32 = WM_APP + 4;

const STARTUP_TIMER: usize = 1;
const HOURLY_TIMER: usize = 2;
/// First check shortly after start, so logging in stays quick.
const STARTUP_DELAY_MS: u32 = 60_000;
/// Hourly wake-ups only test whether the 7-day interval has passed.
const HOURLY_MS: u32 = 60 * 60 * 1000;

static RUNNING: AtomicBool = AtomicBool::new(false);
/// (started by the user?, outcome) of the last finished check.
static RESULT: Mutex<Option<(bool, Result<Outcome, String>)>> = Mutex::new(None);

pub fn start_timers(hwnd: HWND) {
    // SAFETY: timers on our own window; WM_TIMER arrives through the message loop.
    unsafe {
        SetTimer(hwnd, STARTUP_TIMER, STARTUP_DELAY_MS, None);
        SetTimer(hwnd, HOURLY_TIMER, HOURLY_MS, None);
    }
}

/// WM_TIMER: starts an automatic check when it is enabled and due.
pub fn on_timer(hwnd: HWND, timer_id: usize, config: &Config) {
    if timer_id == STARTUP_TIMER {
        // SAFETY: stopping our own one-shot timer.
        unsafe { KillTimer(hwnd, STARTUP_TIMER) };
    }
    if config.auto_update && update::is_check_due(config.last_update_check, update::unix_now()) {
        start(hwnd, false);
    }
}

/// Starts a check in the background. Returns false if one is already running.
pub fn start(hwnd: HWND, manual: bool) -> bool {
    if RUNNING.swap(true, Ordering::SeqCst) {
        return false;
    }
    // HWND is a raw pointer (not Send); carry it as an integer.
    let target = hwnd as isize;
    std::thread::spawn(move || {
        let result = update::check_and_install();
        *RESULT.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some((manual, result));
        RUNNING.store(false, Ordering::SeqCst);
        // SAFETY: posting to the tray window; it outlives the process's useful work.
        unsafe { PostMessageW(target as HWND, WM_UPDATE_DONE, 0, 0) };
    });
    true
}

pub fn take_result() -> Option<(bool, Result<Outcome, String>)> {
    RESULT.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take()
}
