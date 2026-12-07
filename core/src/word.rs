//! Syllable parsing and tone placement for the word being composed.

use crate::chars::{has_shape_mark, is_vowel};
use crate::ToneStyle;

/// One letter of the composed word, stored lowercase with its shape mark (e.g. 'â', 'đ').
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Letter {
    pub ch: char,
    pub upper: bool,
}

impl Letter {
    pub fn plain(key: char) -> Self {
        Letter { ch: key.to_ascii_lowercase(), upper: key.is_ascii_uppercase() }
    }
}

/// Valid initial consonants. Every prefix of an entry is itself an entry, so partial input stays valid.
const INITIALS: [&str; 29] = [
    "", "b", "c", "ch", "d", "đ", "g", "gh", "gi", "h", "k", "kh", "l", "m", "n", "ng", "ngh", "nh",
    "p", "ph", "q", "qu", "r", "s", "t", "th", "tr", "v", "x",
];

const FINALS: [&str; 9] = ["", "c", "ch", "m", "n", "ng", "nh", "p", "t"];

/// Finals after which only the acute and dot tones are allowed.
const STOP_FINALS: [&str; 4] = ["c", "ch", "p", "t"];

const MAX_VOWELS: usize = 3;

/// Index range of the vowel cluster; letters before it are the initial, after it the final.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Syllable {
    pub vowel_start: usize,
    pub vowel_end: usize,
}

/// Splits `letters` into initial + vowels + final. Returns `None` if it cannot be Vietnamese.
pub fn parse(letters: &[Letter]) -> Option<Syllable> {
    let chars: Vec<char> = letters.iter().map(|l| l.ch).collect();
    let mut start = chars.iter().take_while(|c| !is_vowel(**c)).count();

    // "qu" always takes the u; "gi" takes the i only when another vowel follows ("gia", not "gì").
    let mut initial: String = chars[..start].iter().collect();
    let next_is = |i: usize, c: char| chars.get(i) == Some(&c);
    if initial == "q" && next_is(start, 'u') {
        start += 1;
        initial.push('u');
    } else if initial == "g" && next_is(start, 'i') && chars.get(start + 1).is_some_and(|c| is_vowel(*c)) {
        start += 1;
        initial.push('i');
    }

    let end = start + chars[start..].iter().take_while(|c| is_vowel(**c)).count();
    let final_part: String = chars[end..].iter().collect();
    let valid = end - start <= MAX_VOWELS
        && INITIALS.contains(&initial.as_str())
        && FINALS.contains(&final_part.as_str());
    valid.then_some(Syllable { vowel_start: start, vowel_end: end })
}

/// True when the syllable ends in c, ch, p or t.
pub fn has_stop_final(letters: &[Letter], syllable: Syllable) -> bool {
    let final_part: String = letters[syllable.vowel_end..].iter().map(|l| l.ch).collect();
    STOP_FINALS.contains(&final_part.as_str())
}

/// Index of the letter that carries the tone mark, or `None` if there is no vowel.
pub fn tone_position(letters: &[Letter], syllable: Syllable, style: ToneStyle) -> Option<usize> {
    let cluster: Vec<char> = letters[syllable.vowel_start..syllable.vowel_end].iter().map(|l| l.ch).collect();
    if cluster.is_empty() {
        return None;
    }
    // A shaped vowel always takes the tone; for "ươ" that is the ơ.
    if let Some(k) = cluster.iter().rposition(|c| has_shape_mark(*c)) {
        return Some(syllable.vowel_start + k);
    }
    let has_final = syllable.vowel_end < letters.len();
    let offset = if has_final {
        cluster.len() - 1
    } else {
        match cluster.len() {
            1 => 0,
            2 => {
                let pair: String = cluster.iter().collect();
                let is_new_style_pair = matches!(pair.as_str(), "oa" | "oe" | "uy");
                if style == ToneStyle::New && is_new_style_pair { 1 } else { 0 }
            }
            _ => 1,
        }
    };
    Some(syllable.vowel_start + offset)
}
