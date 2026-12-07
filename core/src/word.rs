//! Syllable parsing and tone placement for the word being composed.

use crate::chars::{base_of, has_shape_mark, is_vowel};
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

/// Whether a vowel cluster takes a final consonant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Final {
    Optional,
    Required,
    Forbidden,
}

/// Every Vietnamese vowel cluster, with its shape marks.
const CLUSTERS: [(&str, Final); 55] = [
    ("a", Final::Optional), ("ă", Final::Optional), ("â", Final::Optional), ("e", Final::Optional),
    ("ê", Final::Optional), ("i", Final::Optional), ("o", Final::Optional), ("ô", Final::Optional),
    ("ơ", Final::Optional), ("u", Final::Optional), ("ư", Final::Optional), ("y", Final::Optional),
    ("oa", Final::Optional), ("oe", Final::Optional), ("uê", Final::Optional), ("uy", Final::Optional),
    ("iê", Final::Required), ("oă", Final::Required), ("oo", Final::Required), ("uâ", Final::Required),
    ("uô", Final::Required), ("ươ", Final::Required), ("yê", Final::Required), ("uyê", Final::Required),
    ("ai", Final::Forbidden), ("ao", Final::Forbidden), ("au", Final::Forbidden), ("ay", Final::Forbidden),
    ("âu", Final::Forbidden), ("ây", Final::Forbidden), ("eo", Final::Forbidden), ("êu", Final::Forbidden),
    ("ia", Final::Forbidden), ("iu", Final::Forbidden), ("oi", Final::Forbidden), ("ôi", Final::Forbidden),
    ("ơi", Final::Forbidden), ("ua", Final::Forbidden), ("ui", Final::Forbidden), ("ưa", Final::Forbidden),
    ("ưi", Final::Forbidden), ("ưu", Final::Forbidden), ("uơ", Final::Forbidden), ("iêu", Final::Forbidden),
    ("oai", Final::Forbidden), ("oay", Final::Forbidden), ("oeo", Final::Forbidden), ("uây", Final::Forbidden),
    ("uôi", Final::Forbidden), ("ươi", Final::Forbidden), ("oao", Final::Forbidden), ("uya", Final::Forbidden),
    ("uyu", Final::Forbidden), ("ươu", Final::Forbidden), ("yêu", Final::Forbidden),
];

/// True if the typed vowels can still become `cluster`: each one equals the cluster's vowel or is
/// that vowel without its shape mark (the mark may be typed later, e.g. "uo" + w = "ươ").
fn can_become(typed: &[char], cluster: &str) -> bool {
    let cluster: Vec<char> = cluster.chars().collect();
    typed.len() <= cluster.len() && typed.iter().zip(&cluster).all(|(t, c)| t == c || *t == base_of(*c))
}

/// While typing: the vowels can still grow or gain marks into a Vietnamese cluster that fits the final.
fn cluster_is_possible(typed: &[char], has_final: bool) -> bool {
    typed.is_empty()
        || CLUSTERS.iter().any(|(cluster, rule)| {
            let fits = if has_final {
                cluster.chars().count() == typed.len() && *rule != Final::Forbidden
            } else {
                true
            };
            fits && can_become(typed, cluster)
        })
}

/// At the end of a word: the vowels are exactly a Vietnamese cluster that fits the final.
fn cluster_is_complete(typed: &[char], has_final: bool) -> bool {
    let typed: String = typed.iter().collect();
    CLUSTERS.iter().any(|(cluster, rule)| {
        let fits = match rule {
            Final::Optional => true,
            Final::Required => has_final,
            Final::Forbidden => !has_final,
        };
        fits && *cluster == typed
    })
}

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
    let valid = cluster_is_possible(&chars[start..end], end < chars.len())
        && INITIALS.contains(&initial.as_str())
        && FINALS.contains(&final_part.as_str());
    valid.then_some(Syllable { vowel_start: start, vowel_end: end })
}

/// True when the finished word is a whole Vietnamese syllable, not just the start of one.
pub fn is_complete(letters: &[Letter]) -> bool {
    let Some(syllable) = parse(letters) else {
        return false;
    };
    let vowels: Vec<char> = letters[syllable.vowel_start..syllable.vowel_end].iter().map(|l| l.ch).collect();
    vowels.is_empty() || cluster_is_complete(&vowels, syllable.vowel_end < letters.len())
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
