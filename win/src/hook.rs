//! Low-level keyboard and mouse hooks that drive the engine.

use std::cell::RefCell;
use std::ptr::null_mut;

use vnkey_core::{Action, Engine, ToneStyle};
use vnkey_win::settings::Config;
use vnkey_win::toggle::ToggleHotkey;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    VIRTUAL_KEY, VK_BACK, VK_CONTROL, VK_ESCAPE, VK_LCONTROL, VK_LSHIFT, VK_RCONTROL, VK_RETURN, VK_RSHIFT, VK_SHIFT, VK_TAB,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetForegroundWindow, PostMessageW, HC_ACTION, KBDLLHOOKSTRUCT, WM_KEYDOWN,
    WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_RBUTTONDOWN, WM_SYSKEYDOWN,
};

use crate::browser::window_is_browser;
use crate::keys::{char_for, is_down, send_edit, shortcut_modifier_down, types_separator, Replay, INJECTED_TAG};
use crate::tray::WM_STATE_CHANGED;

struct State {
    engine: Engine,
    enabled: bool,
    /// Foreground window of the last key; a change means the word on screen is gone.
    foreground: isize,
    /// The foreground window is a browser: edits clear an address-bar suggestion first.
    browser: bool,
    /// Ctrl+Shift pressed alone toggles Vietnamese on release.
    hotkey: ToggleHotkey,
    /// Tray window told about Ctrl+Shift toggles, so it can redraw the icon.
    notify: HWND,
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
        foreground: 0,
        browser: false,
        hotkey: ToggleHotkey::default(),
        notify,
    };
    STATE.with(|cell| *cell.borrow_mut() = Some(state));
}

pub fn set_tone_style(style: ToneStyle) {
    with_state(|state| state.engine.set_tone_style(style));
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

fn ctrl_or_shift_held() -> bool {
    is_down(VK_CONTROL) || is_down(VK_SHIFT)
}

/// Whether a Ctrl or Shift key other than `released` is still held.
fn other_ctrl_or_shift_held(released: VIRTUAL_KEY) -> bool {
    // Injected generic Ctrl / Shift (keybd_event 0x11 / 0x10) lands on the left key.
    let released = match released {
        VK_CONTROL => VK_LCONTROL,
        VK_SHIFT => VK_LSHIFT,
        other => other,
    };
    [VK_LCONTROL, VK_RCONTROL, VK_LSHIFT, VK_RSHIFT].into_iter().any(|vk| vk != released && is_down(vk))
}

/// An edit to send instead of the key; `replay` re-sends the key itself after the edit.
struct Edit {
    backspaces: usize,
    text: String,
    replay: bool,
    /// Type and delete a placeholder first, so a selected address-bar suggestion is not what the
    /// first Backspace removes ("maps" would become "maáp").
    clear_selection: bool,
}

/// Returns the edit to send for a key-down, or `None` to let the key through untouched.
fn on_key_down(state: &mut State, vk: VIRTUAL_KEY) -> Option<Edit> {
    if is_ctrl_or_shift(vk) {
        // The hook runs before the key state updates, so check the other modifier only.
        let ctrl = matches!(vk, VK_CONTROL | VK_LCONTROL | VK_RCONTROL) || is_down(VK_CONTROL);
        let shift = matches!(vk, VK_SHIFT | VK_LSHIFT | VK_RSHIFT) || is_down(VK_SHIFT);
        state.hotkey.modifier_down(ctrl, shift);
        return None;
    }
    state.hotkey.other_input(ctrl_or_shift_held());
    if !state.enabled {
        return None;
    }

    // SAFETY: GetForegroundWindow has no preconditions.
    let foreground = unsafe { GetForegroundWindow() } as isize;
    if foreground != state.foreground {
        state.engine.reset();
        state.foreground = foreground;
        state.browser = window_is_browser(foreground as HWND);
    }
    if shortcut_modifier_down() {
        state.engine.reset();
        return None;
    }
    if vk == VK_BACK {
        state.engine.backspace();
        return None;
    }
    if vk == VK_ESCAPE {
        return restore_keys(state);
    }
    let Some(key) = char_for(vk) else {
        return end_word(state, vk);
    };
    match state.engine.process_key(key) {
        Action::PassThrough => None,
        Action::Replace { backspaces, text } => {
            Some(Edit { backspaces, text, replay: false, clear_selection: state.browser && backspaces > 0 })
        }
    }
}

/// Esc turns the word back into the keys typed ("mĩ" -> "mix") and is swallowed; with nothing
/// to restore it goes through to the app (close a dialog, cancel an edit).
fn restore_keys(state: &mut State) -> Option<Edit> {
    match state.engine.restore_keys() {
        Action::Replace { backspaces, text } => {
            Some(Edit { backspaces, text, replay: false, clear_selection: state.browser && backspaces > 0 })
        }
        Action::PassThrough => {
            state.engine.reset();
            None
        }
    }
}

/// A key that ends the word may first restore it ("ủe" -> "ue"); the key then follows the edit.
fn end_word(state: &mut State, vk: VIRTUAL_KEY) -> Option<Edit> {
    let separator = types_separator(vk);
    if !separator && vk != VK_RETURN && vk != VK_TAB {
        state.engine.reset();
        return None;
    }
    let action = state.engine.end_word();
    // Enter and Tab may move the caret, so only a typed separator keeps the word for Backspace.
    if !separator {
        state.engine.reset();
    }
    match action {
        Action::PassThrough => None,
        Action::Replace { backspaces, text } => {
            Some(Edit { backspaces, text, replay: true, clear_selection: state.browser && backspaces > 0 })
        }
    }
}

fn on_key_up(state: &mut State, vk: VIRTUAL_KEY) {
    if !is_ctrl_or_shift(vk) {
        return;
    }
    // The hook runs before the key state updates, so the released key still reads as down.
    if state.hotkey.modifier_up(other_ctrl_or_shift_held(vk)) {
        state.enabled = !state.enabled;
        state.engine.reset();
        // SAFETY: posting to our own window; the tray reads the new state when it handles it.
        unsafe { PostMessageW(state.notify, WM_STATE_CHANGED, 0, 0) };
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
            let edit = with_state(|state| {
                if is_down {
                    on_key_down(state, vk)
                } else {
                    on_key_up(state, vk);
                    None
                }
            })
            .flatten();
            if let Some(edit) = edit {
                let replay = edit.replay.then_some(Replay { vk, scan: info.scanCode as u16, flags: info.flags });
                send_edit(edit.backspaces, &edit.text, replay, edit.clear_selection);
                return 1;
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
        with_state(|state| {
            state.engine.reset();
            // Ctrl+Shift+click (extend a selection) is a shortcut, not the toggle.
            state.hotkey.other_input(ctrl_or_shift_held());
        });
    }
    // SAFETY: forwarding the unchanged hook arguments.
    unsafe { CallNextHookEx(null_mut(), code, wparam, lparam) }
}
