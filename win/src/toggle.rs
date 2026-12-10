//! Decides when a bare Ctrl+Shift press toggles Vietnamese input.
//!
//! The toggle fires on release of Ctrl or Shift, only if nothing else was pressed or clicked
//! while a modifier was held. Once a shortcut is used (Ctrl+C, Ctrl+Shift+click), the press
//! cannot toggle until every Ctrl and Shift key is released, like UniKey.

#[derive(Default)]
pub struct ToggleHotkey {
    /// Ctrl and Shift are both down with nothing else since; toggles on release.
    armed: bool,
    /// Another key or a click happened while Ctrl or Shift was held.
    shortcut_used: bool,
}

impl ToggleHotkey {
    /// A Ctrl or Shift key went down; `ctrl` / `shift` say whether each is now held.
    pub fn modifier_down(&mut self, ctrl: bool, shift: bool) {
        self.armed = ctrl && shift && !self.shortcut_used;
    }

    /// Any other key or a mouse click; `modifier_held` says whether Ctrl or Shift is down.
    pub fn other_input(&mut self, modifier_held: bool) {
        self.armed = false;
        if modifier_held {
            self.shortcut_used = true;
        }
    }

    /// A Ctrl or Shift key went up; `any_left` says whether another Ctrl or Shift is still held.
    /// Returns true when this release toggles Vietnamese input.
    pub fn modifier_up(&mut self, any_left: bool) -> bool {
        let toggle = self.armed;
        self.armed = false;
        if !any_left {
            self.shortcut_used = false;
        }
        toggle
    }
}

#[cfg(test)]
mod tests {
    use super::ToggleHotkey;

    #[test]
    fn bare_ctrl_shift_toggles_on_release() {
        let mut hotkey = ToggleHotkey::default();
        hotkey.modifier_down(true, false);
        hotkey.modifier_down(true, true);
        assert!(hotkey.modifier_up(true));
        assert!(!hotkey.modifier_up(false));
    }

    #[test]
    fn ctrl_c_then_shift_does_not_toggle() {
        let mut hotkey = ToggleHotkey::default();
        hotkey.modifier_down(true, false);
        hotkey.other_input(true);
        hotkey.modifier_down(true, true);
        assert!(!hotkey.modifier_up(true));
        assert!(!hotkey.modifier_up(false));
    }

    #[test]
    fn ctrl_shift_c_does_not_toggle() {
        let mut hotkey = ToggleHotkey::default();
        hotkey.modifier_down(true, false);
        hotkey.modifier_down(true, true);
        hotkey.other_input(true);
        assert!(!hotkey.modifier_up(true));
        assert!(!hotkey.modifier_up(false));
    }

    #[test]
    fn click_while_holding_ctrl_shift_does_not_toggle() {
        let mut hotkey = ToggleHotkey::default();
        hotkey.modifier_down(true, false);
        hotkey.modifier_down(true, true);
        hotkey.other_input(true);
        hotkey.modifier_down(true, true);
        assert!(!hotkey.modifier_up(true));
    }

    #[test]
    fn toggles_again_after_all_modifiers_released() {
        let mut hotkey = ToggleHotkey::default();
        hotkey.modifier_down(true, false);
        hotkey.other_input(true);
        hotkey.modifier_up(false);
        hotkey.modifier_down(true, false);
        hotkey.modifier_down(true, true);
        assert!(hotkey.modifier_up(true));
    }

    #[test]
    fn typing_without_modifier_keeps_hotkey_usable() {
        let mut hotkey = ToggleHotkey::default();
        hotkey.other_input(false);
        hotkey.modifier_down(false, true);
        hotkey.modifier_down(true, true);
        assert!(hotkey.modifier_up(true));
    }
}
