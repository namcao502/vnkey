//! VnKey Telex key rules.

use crate::chars::{base_of, Tone};
use crate::word::{has_stop_final, parse, Letter, Syllable};
use crate::Engine;

fn tone_for_key(key: char) -> Option<Tone> {
    match key {
        's' => Some(Tone::Acute),
        'f' => Some(Tone::Grave),
        'r' => Some(Tone::Hook),
        'x' => Some(Tone::Tilde),
        'j' => Some(Tone::Dot),
        _ => None,
    }
}

/// The `w` form of a vowel: a/â -> ă, o/ô -> ơ, u -> ư.
fn breve_or_horn(c: char) -> Option<char> {
    match base_of(c) {
        'a' => Some('ă'),
        'o' => Some('ơ'),
        'u' => Some('ư'),
        _ => None,
    }
}

impl Engine {
    pub(crate) fn apply_key(&mut self, key: char) {
        let syllable = match parse(&self.letters) {
            Some(syllable) if !self.literal => syllable,
            _ => return self.letters.push(Letter::plain(key)),
        };
        let lower = key.to_ascii_lowercase();
        let handled = match lower {
            'z' => self.remove_tone(syllable),
            'd' => self.apply_stroke(syllable, key),
            'a' | 'e' | 'o' => self.apply_circumflex(syllable, key),
            'w' => self.apply_w(syllable, key),
            _ => match tone_for_key(lower) {
                Some(tone) => self.apply_tone(syllable, tone, key),
                None => false,
            },
        };
        if !handled {
            self.letters.push(Letter::plain(key));
            self.horn_o_after_u_horn();
        }
    }

    /// "ưo" followed by another letter is "ươ", as in UniKey: "nguwoif" = "người" with one w.
    fn horn_o_after_u_horn(&mut self) {
        let n = self.letters.len();
        if n >= 3 && self.letters[n - 3].ch == 'ư' && self.letters[n - 2].ch == 'o' {
            self.letters[n - 2].ch = 'ơ';
        }
    }

    /// Reverts a mark and types the key itself; the rest of the word stays literal.
    fn undo_with(&mut self, key: char) -> bool {
        self.letters.push(Letter::plain(key));
        self.literal = true;
        true
    }

    fn remove_tone(&mut self, syllable: Syllable) -> bool {
        let has_vowel = syllable.vowel_end > syllable.vowel_start;
        if !has_vowel || self.tone == Tone::None {
            return false;
        }
        self.tone = Tone::None;
        true
    }

    fn apply_tone(&mut self, syllable: Syllable, tone: Tone, key: char) -> bool {
        if syllable.vowel_end == syllable.vowel_start {
            return false;
        }
        if has_stop_final(&self.letters, syllable) && !matches!(tone, Tone::Acute | Tone::Dot) {
            return false;
        }
        if self.tone == tone {
            self.tone = Tone::None;
            return self.undo_with(key);
        }
        self.tone = tone;
        true
    }

    /// dd -> đ, also when the second d comes at the end of the word ("dinhd").
    fn apply_stroke(&mut self, syllable: Syllable, key: char) -> bool {
        if syllable.vowel_start != 1 {
            return false;
        }
        match self.letters[0].ch {
            'd' => self.letters[0].ch = 'đ',
            'đ' => {
                self.letters[0].ch = 'd';
                return self.undo_with(key);
            }
            _ => return false,
        }
        true
    }

    /// aa -> â, ee -> ê, oo -> ô on the matching vowel of the cluster, unless that leaves no
    /// Vietnamese word: "oe" + o is "oeo" (ngoèo), not "ôe".
    fn apply_circumflex(&mut self, syllable: Syllable, key: char) -> bool {
        let base = key.to_ascii_lowercase();
        let cluster = syllable.vowel_start..syllable.vowel_end;
        let Some(i) = cluster.rev().find(|i| base_of(self.letters[*i].ch) == base) else {
            return false;
        };
        let circumflex = match base {
            'a' => 'â',
            'e' => 'ê',
            _ => 'ô',
        };
        if self.letters[i].ch == circumflex {
            self.letters[i].ch = base;
            return self.undo_with(key);
        }
        let previous = self.letters[i].ch;
        self.letters[i].ch = circumflex;
        if parse(&self.letters).is_none() {
            self.letters[i].ch = previous;
            return false;
        }
        true
    }

    /// w: uo -> ươ, then oa -> oă, then the first u, o or a of the cluster.
    /// With no such vowel the w types itself (no lone w -> ư, unlike classic Telex).
    fn apply_w(&mut self, syllable: Syllable, key: char) -> bool {
        let (start, end) = (syllable.vowel_start, syllable.vowel_end);
        if start == end {
            return false;
        }

        let base_at = |i: usize| base_of(self.letters[i].ch);
        if let Some(i) = (start..end - 1).find(|i| base_at(*i) == 'u' && base_at(i + 1) == 'o') {
            if self.letters[i].ch == 'ư' && self.letters[i + 1].ch == 'ơ' {
                self.letters[i].ch = 'u';
                self.letters[i + 1].ch = 'o';
                return self.undo_with(key);
            }
            self.letters[i].ch = 'ư';
            self.letters[i + 1].ch = 'ơ';
            return true;
        }

        let first_of = |base: char| (start..end).find(|i| base_at(*i) == base);
        let after_o = (start + 1..end).find(|i| base_at(*i) == 'a' && base_at(i - 1) == 'o');
        let target = after_o.or_else(|| first_of('u')).or_else(|| first_of('o')).or_else(|| first_of('a'));
        let Some(i) = target else {
            return false;
        };
        let Some(form) = breve_or_horn(self.letters[i].ch) else {
            return false;
        };
        if self.letters[i].ch == form {
            self.letters[i].ch = base_of(form);
            return self.undo_with(key);
        }
        self.letters[i].ch = form;
        true
    }
}
