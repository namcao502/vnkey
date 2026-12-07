//! Key-to-character mapping and synthetic input.

use std::mem::size_of;

use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
    KEYEVENTF_UNICODE, VIRTUAL_KEY, VK_BACK, VK_CAPITAL, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};

/// Tags our own synthetic events so the hook can skip them.
pub const INJECTED_TAG: usize = 0x564E_4B59; // "VNKY"

const VK_A: u16 = 0x41;
const VK_Z: u16 = 0x5A;
const VK_UNASSIGNED_MASK: VIRTUAL_KEY = 0xE8;

pub fn is_down(vk: VIRTUAL_KEY) -> bool {
    // SAFETY: GetAsyncKeyState only reads global key state. A low-level hook must use it:
    // the hook thread's own GetKeyState state is not updated for other apps' input.
    unsafe { GetAsyncKeyState(vk as i32) < 0 }
}

pub fn shortcut_modifier_down() -> bool {
    [VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN].into_iter().any(is_down)
}

/// The letter a key produces, or `None` for any key that is not A-Z.
pub fn char_for(vk: VIRTUAL_KEY) -> Option<char> {
    if !(VK_A..=VK_Z).contains(&vk) {
        return None;
    }
    // SAFETY: GetKeyState has no preconditions; the low bit is the Caps Lock toggle.
    let caps = unsafe { GetKeyState(VK_CAPITAL as i32) } & 1 == 1;
    let letter = char::from(vk as u8);
    Some(if is_down(VK_SHIFT) != caps { letter } else { letter.to_ascii_lowercase() })
}

fn key_event(vk: VIRTUAL_KEY, scan: u16, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: INJECTED_TAG },
        },
    }
}

/// Deletes `backspaces` characters, then types `text`, as one batch of synthetic input.
pub fn send_edit(backspaces: usize, text: &str) {
    let mut inputs = Vec::with_capacity(2 * (backspaces + text.len()));
    for _ in 0..backspaces {
        inputs.push(key_event(VK_BACK, 0, 0));
        inputs.push(key_event(VK_BACK, 0, KEYEVENTF_KEYUP));
    }
    for unit in text.encode_utf16() {
        inputs.push(key_event(0, unit, KEYEVENTF_UNICODE));
        inputs.push(key_event(0, unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
    }
    send(&inputs);
}

/// Taps an unassigned key so a swallowed Alt+key does not leave a "lone Alt" behind,
/// which would move focus to the app's menu bar. Same trick as AutoHotkey's menu mask key.
pub fn send_mask_key() {
    send(&[key_event(VK_UNASSIGNED_MASK, 0, 0), key_event(VK_UNASSIGNED_MASK, 0, KEYEVENTF_KEYUP)]);
}

fn send(inputs: &[INPUT]) {
    if inputs.is_empty() {
        return;
    }
    // SAFETY: `inputs` is a valid, initialised slice of INPUT for the duration of the call.
    let sent = unsafe { SendInput(inputs.len() as u32, inputs.as_ptr(), size_of::<INPUT>() as i32) };
    if sent as usize != inputs.len() {
        eprintln!("SendInput accepted {sent} of {} events (blocked by UIPI?)", inputs.len());
    }
}
