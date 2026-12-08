//! Vietnamese input engine: turns raw keystrokes into composed text using VnKey Telex,
//! a Simple Telex variant (w, [ and ] type themselves unless w follows a, o or u).
//!
//! The engine only knows the word currently being typed. For each key it reports how the
//! text on screen must change, so a platform layer (keyboard hook or TSF) can apply it.

mod chars;
mod rules;
mod word;

use chars::{base_of, is_vowel, to_upper, with_tone, Tone};
use word::{is_complete, parse, tone_position, Letter};

/// Where the tone goes in open "oa", "oe", "uy": Old = hòa, thủy; New = hoà, thuỷ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToneStyle {
    Old,
    New,
}

/// How the text on screen must change after a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Let the key through unchanged.
    PassThrough,
    /// Swallow the key, delete `backspaces` characters, then type `text`.
    Replace { backspaces: usize, text: String },
}

pub struct Engine {
    style: ToneStyle,
    letters: Vec<Letter>,
    tone: Tone,
    /// Last tone position, kept so an invalid word still renders its existing tone.
    tone_index: Option<usize>,
    /// Set after an undo (e.g. "ss") or a restore: the rest of the word is typed as-is.
    literal: bool,
    /// Keys typed for this word, put back on screen when the word turns out not to be Vietnamese.
    keys: Vec<char>,
    /// False once a Backspace edited the word: `keys` no longer matches what is on screen.
    restorable: bool,
    /// The word before the last separator, resumed when Backspace deletes the separators.
    previous: Option<PreviousWord>,
}

/// A finished word still on screen, followed by `gap` separator characters.
struct PreviousWord {
    letters: Vec<Letter>,
    tone: Tone,
    tone_index: Option<usize>,
    literal: bool,
    keys: Vec<char>,
    restorable: bool,
    gap: usize,
}

impl Engine {
    pub fn new(style: ToneStyle) -> Self {
        Engine {
            style,
            letters: Vec::new(),
            tone: Tone::None,
            tone_index: None,
            literal: false,
            keys: Vec::new(),
            restorable: true,
            previous: None,
        }
    }

    /// Changes where tones go in "oa", "oe", "uy"; the current word is dropped.
    pub fn set_tone_style(&mut self, style: ToneStyle) {
        self.style = style;
        self.reset();
    }

    /// Forgets the current and previous word, e.g. after a click, an arrow key or a focus change.
    pub fn reset(&mut self) {
        self.clear_word();
        self.previous = None;
    }

    /// Ends the word before a separator (space, punctuation, digit, Enter). A word that is only the
    /// start of a syllable ("ue" of "uê") is restored to its keys; apply the edit before the separator.
    pub fn end_word(&mut self) -> Action {
        if self.letters.is_empty() {
            if let Some(previous) = &mut self.previous {
                previous.gap += 1;
            }
            return Action::PassThrough;
        }
        let before = self.render();
        self.open_uo_to_u_horn_o();
        let complete = is_complete(&self.letters, self.tone);
        self.restore_unless(complete);
        let action = replace(&before, &self.render());
        self.previous = Some(PreviousWord {
            letters: std::mem::take(&mut self.letters),
            tone: self.tone,
            tone_index: self.tone_index,
            literal: self.literal,
            keys: std::mem::take(&mut self.keys),
            restorable: self.restorable,
            gap: 1,
        });
        self.clear_word();
        action
    }

    fn clear_word(&mut self) {
        self.letters.clear();
        self.tone = Tone::None;
        self.tone_index = None;
        self.literal = false;
        self.keys.clear();
        self.restorable = true;
    }

    /// Handles one typed character and returns the edit to apply on screen.
    pub fn process_key(&mut self, key: char) -> Action {
        if !key.is_ascii_alphabetic() {
            // The separator itself is typed after the restored word.
            return match self.end_word() {
                Action::Replace { backspaces, mut text } => {
                    text.push(key);
                    Action::Replace { backspaces, text }
                }
                Action::PassThrough => Action::PassThrough,
            };
        }
        let before = self.render();
        self.keys.push(key);
        self.apply_key(key);
        self.refresh_tone_index();
        let valid = parse(&self.letters).is_some();
        self.restore_unless(valid);
        diff(&before, &self.render(), key)
    }

    /// Mirrors a Backspace the user typed: the last composed character is removed.
    /// Deleting the last separator after a word resumes that word ("thí " + Backspace + f = "thì").
    pub fn backspace(&mut self) {
        if self.letters.is_empty() {
            self.delete_separator();
            return;
        }
        self.letters.pop();
        if self.letters.is_empty() {
            self.clear_word();
            return;
        }
        self.restorable = false;
        self.literal = false;
        self.refresh_tone_index();
        if self.tone_index.is_none() {
            self.tone = Tone::None;
        }
    }

    /// "ươ" needs a final, so a word ending in it is "uơ" (thuở, huơ): w cannot tell them apart earlier.
    fn open_uo_to_u_horn_o(&mut self) {
        let n = self.letters.len();
        if n >= 2 && self.letters[n - 2].ch == 'ư' && self.letters[n - 1].ch == 'ơ' {
            self.letters[n - 2].ch = 'u';
            self.refresh_tone_index();
        }
    }

    fn delete_separator(&mut self) {
        let Some(previous) = &mut self.previous else {
            return;
        };
        previous.gap -= 1;
        if previous.gap > 0 {
            return;
        }
        if let Some(word) = self.previous.take() {
            self.letters = word.letters;
            self.tone = word.tone;
            self.tone_index = word.tone_index;
            self.literal = word.literal;
            self.keys = word.keys;
            self.restorable = word.restorable;
        }
    }

    /// Like UniKey's "restore keys for invalid words": once the word cannot be Vietnamese, the
    /// typed keys replace the composed text ("ânl" -> "anal"). Vowel-less shorthand ("đc") is kept.
    /// As in UniKey, only a word that still carries a mark is restored, and with every key typed:
    /// "necessary" comes back whole, while "mapss" (mark undone, "maps") stays as it is.
    fn restore_unless(&mut self, is_vietnamese: bool) {
        let has_vowel = self.letters.iter().any(|l| is_vowel(base_of(l.ch)));
        let has_mark = self.tone != Tone::None || self.letters.iter().any(|l| base_of(l.ch) != l.ch);
        if self.restorable && has_vowel && has_mark && !is_vietnamese {
            self.put_keys_back();
        }
    }

    /// Esc: puts the typed keys back when they differ from the composed word ("mĩ" -> "mix"),
    /// for English words that happen to be Vietnamese syllables. `PassThrough` lets Esc through.
    pub fn restore_keys(&mut self) -> Action {
        let before = self.render();
        if !self.restorable || before == self.keys {
            return Action::PassThrough;
        }
        self.put_keys_back();
        replace(&before, &self.render())
    }

    fn put_keys_back(&mut self) {
        self.letters = self.keys.iter().map(|&k| Letter::plain(k)).collect();
        self.tone = Tone::None;
        self.tone_index = None;
        self.literal = true;
    }

    fn refresh_tone_index(&mut self) {
        if self.letters.is_empty() {
            self.tone_index = None;
        } else if let Some(syllable) = parse(&self.letters) {
            self.tone_index = tone_position(&self.letters, syllable, self.style);
        }
    }

    fn render(&self) -> Vec<char> {
        self.letters
            .iter()
            .enumerate()
            .map(|(i, letter)| {
                let tone = if Some(i) == self.tone_index { self.tone } else { Tone::None };
                let ch = with_tone(letter.ch, tone);
                if letter.upper { to_upper(ch) } else { ch }
            })
            .collect()
    }
}

/// Turns a before/after pair into the smallest edit; a plain append of `key` passes through.
fn diff(before: &[char], after: &[char], key: char) -> Action {
    let is_plain_append = after.len() == before.len() + 1
        && after.starts_with(before)
        && after.last() == Some(&key);
    if is_plain_append {
        return Action::PassThrough;
    }
    replace(before, after)
}

/// The smallest Backspace-and-type edit from `before` to `after`.
fn replace(before: &[char], after: &[char]) -> Action {
    if before == after {
        return Action::PassThrough;
    }
    let common = before.iter().zip(after).take_while(|(b, a)| b == a).count();
    Action::Replace {
        backspaces: before.len() - common,
        text: after[common..].iter().collect(),
    }
}
