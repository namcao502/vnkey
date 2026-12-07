//! Low-level keyboard and mouse hooks that drive the engine.

use std::cell::RefCell;
use std::ptr::null_mut;

use vnkey_core::{Action, Engine, ToneStyle};
use vnkey_win::settings::{is_excluded, Config, Hotkey};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    VIRTUAL_KEY, VK_BACK, VK_CONTROL, VK_LCONTROL, VK_LSHIFT, VK_MENU, VK_RCONTROL, VK_RSHIFT, VK_SHIFT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetForegroundWindow, PostMessageW, HC_ACTION, KBDLLHOOKSTRUCT, WM_KEYDOWN,
    WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_RBUTTONDOWN, WM_SYSKEYDOWN,
};

use crate::keys::{char_for, is_down, send_edit, send_mask_key, shortcut_modifier_down, INJECTED_TAG};
use crate::process::exe_name_of_window;
use crate::tray::WM_STATE_CHANGED;

const VK_Z: VIRTUAL_KEY = 0x5A;

struct State {
    engine: Engine,
    enabled: bool,
    hotkey: Hotkey,
    excluded_apps: Vec<String>,
    /// The foreground app is in `excluded_apps`: every key passes through untouched.
    excluded: bool,
    /// Foreground window of the last key; a change means the word on screen is gone.
    foreground: isize,
    /// Ctrl+Shift were pressed together with nothing else; toggles on release.
    toggle_armed: bool,
    /// Tray window told about hotkey toggles, so it can redraw the icon.
    notify: HWND,
}

enum KeyOutcome {
    Pass,
    Edit(usize, String),
    /// Alt+Z toggled: swallow the Z and mask the Alt.
    Hotkey,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

pub fn tone_style(config: &Config) -> ToneStyle {
    if config.new_tone_style { ToneStyle::New } else { ToneStyle::Old }
}

pub fn init(config: &Config, notify: HWND) {
    let state = State {
        engine: Engine::new(tone_style(config)),
        enabled: config.vietnamese,
        hotkey: config.toggle_hotkey,
        excluded_apps: config.excluded_apps.clone(),
        excluded: false,
        foreground: 0,
        toggle_armed: false,
        notify,
    };
    STATE.with(|cell| *cell.borrow_mut() = Some(state));
}

/// Applies settings changed elsewhere; the on/off state is left alone.
pub fn apply_config(config: &Config) {
    with_state(|state| {
        state.engine.set_tone_style(tone_style(config));
        state.hotkey = config.toggle_hotkey;
        state.excluded_apps = config.excluded_apps.clone();
        state.foreground = 0; // re-check the current app against the new list on the next key
    });
}

pub fn set_notify_window(notify: HWND) {
    with_state(|state| state.notify = notify);
}

pub fn is_enabled() -> bool {
    with_state(|state| state.enabled).unwrap_or(false)
}

pub fn set_enabled(enabled: bool) {
    with_state(|state| {
        state.enabled = enabled;
        state.engine.reset();
    });
}

fn with_state<T>(f: impl FnOnce(&mut State) -> T) -> Option<T> {
    STATE.with(|cell| cell.borrow_mut().as_mut().map(f))
}

fn is_ctrl_or_shift(vk: VIRTUAL_KEY) -> bool {
    matches!(vk, VK_CONTROL | VK_LCONTROL | VK_RCONTROL | VK_SHIFT | VK_LSHIFT | VK_RSHIFT)
}

fn toggle(state: &mut State) {
    state.enabled = !state.enabled;
    state.engine.reset();
    // SAFETY: posting to our own window; the tray reads the new state when it handles it.
    unsafe { PostMessageW(state.notify, WM_STATE_CHANGED, 0, 0) };
}

fn on_key_down(state: &mut State, vk: VIRTUAL_KEY) -> KeyOutcome {
    if state.hotkey == Hotkey::AltZ && vk == VK_Z && is_down(VK_MENU) && !is_down(VK_CONTROL) {
        toggle(state);
        return KeyOutcome::Hotkey;
    }
    if is_ctrl_or_shift(vk) {
        // The hook runs before the key state updates, so check the other modifier only.
        let ctrl = matches!(vk, VK_CONTROL | VK_LCONTROL | VK_RCONTROL) || is_down(VK_CONTROL);
        let shift = matches!(vk, VK_SHIFT | VK_LSHIFT | VK_RSHIFT) || is_down(VK_SHIFT);
        state.toggle_armed = state.hotkey == Hotkey::CtrlShift && ctrl && shift;
        return KeyOutcome::Pass;
    }
    state.toggle_armed = false;
    if !state.enabled {
        return KeyOutcome::Pass;
    }

    // SAFETY: GetForegroundWindow has no preconditions.
    let foreground = unsafe { GetForegroundWindow() };
    if foreground as isize != state.foreground {
        state.engine.reset();
        state.foreground = foreground as isize;
        state.excluded = exe_name_of_window(foreground).is_some_and(|exe| is_excluded(&state.excluded_apps, &exe));
    }
    if state.excluded {
        return KeyOutcome::Pass;
    }
    if shortcut_modifier_down() {
        state.engine.reset();
        return KeyOutcome::Pass;
    }
    if vk == VK_BACK {
        state.engine.backspace();
        return KeyOutcome::Pass;
    }
    let Some(key) = char_for(vk) else {
        state.engine.reset();
        return KeyOutcome::Pass;
    };
    match state.engine.process_key(key) {
        Action::PassThrough => KeyOutcome::Pass,
        Action::Replace { backspaces, text } => KeyOutcome::Edit(backspaces, text),
    }
}

fn on_key_up(state: &mut State, vk: VIRTUAL_KEY) {
    if state.toggle_armed && is_ctrl_or_shift(vk) {
        state.toggle_armed = false;
        toggle(state);
    }
}

pub unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for WH_KEYBOARD_LL with HC_ACTION, lparam points to a KBDLLHOOKSTRUCT.
        let info = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
        let vk = info.vkCode as VIRTUAL_KEY;
        if info.dwExtraInfo != INJECTED_TAG {
            let message = wparam as u32;
            let is_down = message == WM_KEYDOWN || message == WM_SYSKEYDOWN;
            // Decide inside the borrow, send after it: SendInput may re-enter this hook.
            let outcome = with_state(|state| {
                if is_down {
                    on_key_down(state, vk)
                } else {
                    on_key_up(state, vk);
                    KeyOutcome::Pass
                }
            });
            match outcome.unwrap_or(KeyOutcome::Pass) {
                KeyOutcome::Pass => {}
                KeyOutcome::Edit(backspaces, text) => {
                    send_edit(backspaces, &text);
                    return 1;
                }
                KeyOutcome::Hotkey => {
                    send_mask_key();
                    return 1;
                }
            }
        }
    }
    // SAFETY: forwarding the unchanged hook arguments.
    unsafe { CallNextHookEx(null_mut(), code, wparam, lparam) }
}

pub unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let message = wparam as u32;
    let is_click = matches!(message, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN);
    if code == HC_ACTION as i32 && is_click {
        with_state(|state| state.engine.reset());
    }
    // SAFETY: forwarding the unchanged hook arguments.
    unsafe { CallNextHookEx(null_mut(), code, wparam, lparam) }
}
