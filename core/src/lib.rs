//! Vietnamese input engine: turns raw keystrokes into composed text using VnKey Telex,
//! a Simple Telex variant (w, [ and ] type themselves unless w follows a, o or u).
//!
//! The engine only knows the word currently being typed. For each key it reports how the
//! text on screen must change, so a platform layer (keyboard hook or TSF) can apply it.

mod chars;
mod rules;
mod word;

use chars::{to_upper, with_tone, Tone};
use word::{parse, tone_position, Letter};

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
    /// Set after an undo (e.g. "ss"): the rest of the word is typed as-is.
    literal: bool,
}

impl Engine {
    pub fn new(style: ToneStyle) -> Self {
        Engine { style, letters: Vec::new(), tone: Tone::None, tone_index: None, literal: false }
    }

    /// Changes where tones go in "oa", "oe", "uy"; the current word is dropped.
    pub fn set_tone_style(&mut self, style: ToneStyle) {
        self.style = style;
        self.reset();
    }

    /// Forgets the current word, e.g. after a click, a focus change or a non-letter key.
    pub fn reset(&mut self) {
        self.letters.clear();
        self.tone = Tone::None;
        self.tone_index = None;
        self.literal = false;
    }

    /// Handles one typed character and returns the edit to apply on screen.
    pub fn process_key(&mut self, key: char) -> Action {
        if !key.is_ascii_alphabetic() {
            self.reset();
            return Action::PassThrough;
        }
        let before = self.render();
        self.apply_key(key);
        self.refresh_tone_index();
        diff(&before, &self.render(), key)
    }

    /// Mirrors a Backspace the user typed: the last composed character is removed.
    pub fn backspace(&mut self) {
        self.letters.pop();
        self.literal = false;
        self.refresh_tone_index();
        if self.tone_index.is_none() {
            self.tone = Tone::None;
        }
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
    let common = before.iter().zip(after).take_while(|(b, a)| b == a).count();
    Action::Replace {
        backspaces: before.len() - common,
        text: after[common..].iter().collect(),
    }
}
