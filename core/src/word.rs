//! Syllable parsing and tone placement for the word being composed.

use crate::chars::{base_of, has_shape_mark, is_vowel, Tone};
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

/// A Vietnamese vowel cluster (with its shape marks), whether it can end the syllable, and the
/// finals it takes. Mirrors UniKey's VCPairList, so "êng", "ơng", "oem" are rejected like there.
struct Cluster {
    vowels: &'static str,
    open: bool,
    finals: &'static [&'static str],
}

const fn cluster(vowels: &'static str, open: bool, finals: &'static [&'static str]) -> Cluster {
    Cluster { vowels, open, finals }
}

const ALL_FINALS: &[&str] = &["c", "ch", "m", "n", "ng", "nh", "p", "t"];
const NO_FINALS: &[&str] = &[];

const CLUSTERS: [Cluster; 54] = [
    cluster("a", true, ALL_FINALS),
    cluster("ă", true, &["c", "m", "n", "ng", "p", "t"]),
    cluster("â", true, &["c", "m", "n", "ng", "p", "t"]),
    cluster("e", true, ALL_FINALS),
    cluster("ê", true, &["c", "ch", "m", "n", "nh", "p", "t"]),
    cluster("i", true, &["c", "ch", "m", "n", "nh", "p", "t"]),
    cluster("o", true, &["c", "m", "n", "ng", "p", "t"]),
    cluster("ô", true, &["c", "m", "n", "ng", "p", "t"]),
    cluster("ơ", true, &["m", "n", "p", "t"]),
    cluster("u", true, &["c", "m", "n", "ng", "p", "t"]),
    cluster("ư", true, &["c", "m", "n", "ng", "t"]),
    cluster("y", true, &["t"]),
    cluster("oa", true, ALL_FINALS),
    cluster("oe", true, &["n", "t"]),
    cluster("uê", true, &["c", "ch", "n", "nh"]),
    cluster("uy", true, &["c", "ch", "n", "nh", "p", "t"]),
    cluster("iê", false, &["c", "m", "n", "ng", "p", "t"]),
    cluster("oă", false, &["c", "m", "n", "ng", "t"]),
    cluster("oo", false, &["c", "ng"]),
    cluster("uâ", false, &["n", "ng", "t"]),
    cluster("uô", false, &["c", "m", "n", "ng", "t"]),
    cluster("ươ", false, &["c", "m", "n", "ng", "p", "t"]),
    cluster("yê", false, &["m", "n", "ng", "p", "t"]),
    cluster("uyê", false, &["n", "t"]),
    cluster("ai", true, NO_FINALS),
    cluster("ao", true, NO_FINALS),
    cluster("au", true, NO_FINALS),
    cluster("ay", true, NO_FINALS),
    cluster("âu", true, NO_FINALS),
    cluster("ây", true, NO_FINALS),
    cluster("eo", true, NO_FINALS),
    cluster("êu", true, NO_FINALS),
    cluster("ia", true, NO_FINALS),
    cluster("iu", true, NO_FINALS),
    cluster("oi", true, NO_FINALS),
    cluster("ôi", true, NO_FINALS),
    cluster("ơi", true, NO_FINALS),
    cluster("ua", true, NO_FINALS),
    cluster("ui", true, NO_FINALS),
    cluster("ưa", true, NO_FINALS),
    cluster("ưi", true, NO_FINALS),
    cluster("ưu", true, NO_FINALS),
    cluster("uơ", true, NO_FINALS),
    cluster("iêu", true, NO_FINALS),
    cluster("oai", true, NO_FINALS),
    cluster("oay", true, NO_FINALS),
    cluster("oeo", true, NO_FINALS),
    cluster("uây", true, NO_FINALS),
    cluster("uôi", true, NO_FINALS),
    cluster("ươi", true, NO_FINALS),
    cluster("ươu", true, NO_FINALS),
    cluster("uya", true, NO_FINALS),
    cluster("uyu", true, NO_FINALS),
    cluster("yêu", true, NO_FINALS),
];

/// The only clusters k goes with (UniKey's kVseq): "kê", "kia", "kiêu", never "ka", "ko", "ku".
const K_CLUSTERS: [&str; 9] = ["e", "ê", "i", "y", "eo", "êu", "ia", "iê", "iêu"];

/// True if the typed vowels can still become `cluster`: each one equals the cluster's vowel or is
/// that vowel without its shape mark (the mark may be typed later, e.g. "uo" + w = "ươ").
fn can_become(typed: &[char], cluster: &str) -> bool {
    let cluster: Vec<char> = cluster.chars().collect();
    typed.len() <= cluster.len() && typed.iter().zip(&cluster).all(|(t, c)| t == c || *t == base_of(*c))
}

/// UniKey's exceptions to the vowel/final table: "quyn", "quynh", "giêng", "giếng".
fn initial_allows_final(initial: &str, typed: &[char], final_part: &str) -> bool {
    let base: String = typed.iter().map(|c| base_of(*c)).collect();
    (initial == "qu" && base == "y" && matches!(final_part, "n" | "nh"))
        || (initial == "gi" && base == "e" && matches!(final_part, "n" | "ng"))
}

/// While typing: the vowels can still grow or gain marks into a cluster that takes the final so far
/// (a final can still grow too: "n" -> "ng", "c" -> "ch").
fn cluster_is_possible(initial: &str, typed: &[char], final_part: &str) -> bool {
    if typed.is_empty() {
        return true;
    }
    if initial == "k" && !K_CLUSTERS.iter().any(|c| can_become(typed, c)) {
        return false;
    }
    if !final_part.is_empty() && initial_allows_final(initial, typed, final_part) {
        return true;
    }
    CLUSTERS.iter().any(|c| {
        let fits = final_part.is_empty()
            || (c.vowels.chars().count() == typed.len() && c.finals.iter().any(|f| f.starts_with(final_part)));
        fits && can_become(typed, c.vowels)
    })
}

/// At the end of a word: the vowels are exactly a cluster, and it takes this final (or none).
fn cluster_is_complete(initial: &str, typed: &[char], final_part: &str) -> bool {
    if !final_part.is_empty() && initial_allows_final(initial, typed, final_part) {
        return true;
    }
    let typed: String = typed.iter().collect();
    CLUSTERS.iter().any(|c| {
        let fits = if final_part.is_empty() { c.open } else { c.finals.contains(&final_part) };
        fits && c.vowels == typed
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
    let vowels = &chars[start..end];
    // Like UniKey: q only as "qu", "gi" never before i, "qu" never before u or ư, and no
    // "git", "gich", "gip" (g + i + c/ch/p/t), while "gìn" is fine.
    let g_i_stop = initial == "g"
        && vowels == ['i']
        && !final_part.is_empty()
        && STOP_FINALS.iter().any(|f| f.starts_with(final_part.as_str()));
    let bad_initial = (initial == "q" && !vowels.is_empty())
        || (initial == "gi" && vowels.first() == Some(&'i'))
        || (initial == "qu" && matches!(vowels.first(), Some('u' | 'ư')))
        || g_i_stop;
    let valid = !bad_initial
        && cluster_is_possible(&initial, vowels, &final_part)
        && INITIALS.contains(&initial.as_str())
        && FINALS.contains(&final_part.as_str());
    valid.then_some(Syllable { vowel_start: start, vowel_end: end })
}

/// True when the finished word is a whole Vietnamese syllable, not just the start of one.
/// The tone is checked only here, as in UniKey: "art" + s may still become "át".
pub fn is_complete(letters: &[Letter], tone: Tone) -> bool {
    let Some(syllable) = parse(letters) else {
        return false;
    };
    let vowels: Vec<char> = letters[syllable.vowel_start..syllable.vowel_end].iter().map(|l| l.ch).collect();
    if vowels.is_empty() {
        return true;
    }
    let initial: String = letters[..syllable.vowel_start].iter().map(|l| l.ch).collect();
    let final_part: String = letters[syllable.vowel_end..].iter().map(|l| l.ch).collect();
    tone_fits_final(letters, syllable, tone) && cluster_is_complete(&initial, &vowels, &final_part)
}

fn tone_fits_final(letters: &[Letter], syllable: Syllable, tone: Tone) -> bool {
    !has_stop_final(letters, syllable) || matches!(tone, Tone::None | Tone::Acute | Tone::Dot)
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
