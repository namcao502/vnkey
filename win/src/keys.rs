//! Key-to-character mapping and synthetic input.

use std::mem::size_of;

use windows_sys::Win32::UI::WindowsAndMessaging::LLKHF_EXTENDED;

use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_UNICODE, VIRTUAL_KEY, VK_BACK, VK_CAPITAL, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
    VK_SPACE,
};

/// Tags our own synthetic events so the hook can skip them.
pub const INJECTED_TAG: usize = 0x564E_4B59; // "VNKY"

const VK_A: u16 = 0x41;
const VK_Z: u16 = 0x5A;
const VK_0: u16 = 0x30;
const VK_9: u16 = 0x39;
/// Numpad digits and operators (VK_NUMPAD0..VK_DIVIDE).
const NUMPAD_CHARS: std::ops::RangeInclusive<u16> = 0x60..=0x6F;
/// Punctuation keys: ; = , - . / ` (VK_OEM_1..VK_OEM_3) and [ \ ] ' (VK_OEM_4..VK_OEM_7), plus VK_OEM_102.
const OEM_CHARS: [std::ops::RangeInclusive<u16>; 3] = [0xBA..=0xC0, 0xDB..=0xDE, 0xE2..=0xE2];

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

/// True for keys that type one visible separator (space, digit, punctuation), which one
/// Backspace removes again. Enter, Tab and navigation keys are not: they may move the caret.
pub fn types_separator(vk: VIRTUAL_KEY) -> bool {
    vk == VK_SPACE
        || (VK_0..=VK_9).contains(&vk)
        || NUMPAD_CHARS.contains(&vk)
        || OEM_CHARS.iter().any(|range| range.contains(&vk))
}

fn key_event(vk: VIRTUAL_KEY, scan: u16, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: INJECTED_TAG },
        },
    }
}

/// A key swallowed by the hook, to be pressed again after an edit.
pub struct Replay {
    pub vk: VIRTUAL_KEY,
    pub scan: u16,
    /// KBDLLHOOKSTRUCT flags; only LLKHF_EXTENDED is carried over.
    pub flags: u32,
}

/// Typed and deleted before an edit in browsers: it replaces a selected inline suggestion, and
/// with no selection it simply comes and goes. Narrow no-break space, invisible if ever left over.
const PLACEHOLDER: u16 = 0x202F;

/// Deletes `backspaces` characters, types `text`, then presses `replay`, as one batch of synthetic
/// input so nothing the user types can land in between. The user's own key-up releases `replay`.
/// `clear_selection` first types and deletes a placeholder, which removes a selected suggestion.
pub fn send_edit(backspaces: usize, text: &str, replay: Option<Replay>, clear_selection: bool) {
    let mut inputs = Vec::with_capacity(2 * (backspaces + text.len() + 2));
    let mut backspaces = backspaces;
    if clear_selection {
        inputs.push(key_event(0, PLACEHOLDER, KEYEVENTF_UNICODE));
        inputs.push(key_event(0, PLACEHOLDER, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
        backspaces += 1;
    }
    for _ in 0..backspaces {
        inputs.push(key_event(VK_BACK, 0, 0));
        inputs.push(key_event(VK_BACK, 0, KEYEVENTF_KEYUP));
    }
    for unit in text.encode_utf16() {
        inputs.push(key_event(0, unit, KEYEVENTF_UNICODE));
        inputs.push(key_event(0, unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
    }
    if let Some(key) = replay {
        let extended = if key.flags & LLKHF_EXTENDED != 0 { KEYEVENTF_EXTENDEDKEY } else { 0 };
        inputs.push(key_event(key.vk, key.scan, extended));
    }
    send(&inputs);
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

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        VK_DECIMAL, VK_LEFT, VK_NUMPAD5, VK_OEM_2, VK_OEM_PERIOD, VK_RETURN, VK_TAB,
    };

    #[test]
    fn separators_are_visible_characters_only() {
        for vk in [VK_SPACE, 0x31, VK_NUMPAD5, VK_DECIMAL, VK_OEM_PERIOD, VK_OEM_2] {
            assert!(types_separator(vk), "{vk:#x} should be a separator");
        }
        for vk in [VK_RETURN, VK_TAB, VK_LEFT, VK_BACK, VK_A] {
            assert!(!types_separator(vk), "{vk:#x} should not be a separator");
        }
    }
}
