//! Vietnamese letter tables: vowels, shape marks and tone composition.

/// The six Vietnamese tones. `None` is the level tone (no mark).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    None,
    Grave,
    Acute,
    Hook,
    Tilde,
    Dot,
}

impl Tone {
    fn column(self) -> usize {
        match self {
            Tone::None => 0,
            Tone::Grave => 1,
            Tone::Acute => 2,
            Tone::Hook => 3,
            Tone::Tilde => 4,
            Tone::Dot => 5,
        }
    }
}

/// Each row is a base vowel followed by its grave, acute, hook, tilde and dot forms.
const TONE_TABLE: [&str; 12] = [
    "aàáảãạ", "ăằắẳẵặ", "âầấẩẫậ", "eèéẻẽẹ", "êềếểễệ", "iìíỉĩị", "oòóỏõọ", "ôồốổỗộ",
    "ơờớởỡợ", "uùúủũụ", "ưừứửữự", "yỳýỷỹỵ",
];

/// Returns true for a lowercase Vietnamese vowel without tone (a, ă, â, e, ...).
pub fn is_vowel(c: char) -> bool {
    TONE_TABLE.iter().any(|row| row.starts_with(c))
}

/// Returns true for a vowel carrying a shape mark (ă, â, ê, ô, ơ, ư).
pub fn has_shape_mark(c: char) -> bool {
    matches!(c, 'ă' | 'â' | 'ê' | 'ô' | 'ơ' | 'ư')
}

/// Strips the shape mark: ă/â -> a, ê -> e, ô/ơ -> o, ư -> u, đ -> d.
pub fn base_of(c: char) -> char {
    match c {
        'ă' | 'â' => 'a',
        'ê' => 'e',
        'ô' | 'ơ' => 'o',
        'ư' => 'u',
        'đ' => 'd',
        other => other,
    }
}

/// Applies `tone` to a lowercase toneless vowel; other characters are returned unchanged.
pub fn with_tone(c: char, tone: Tone) -> char {
    TONE_TABLE
        .iter()
        .find(|row| row.starts_with(c))
        .and_then(|row| row.chars().nth(tone.column()))
        .unwrap_or(c)
}

/// Uppercases a single (possibly precomposed) character.
pub fn to_upper(c: char) -> char {
    c.to_uppercase().next().unwrap_or(c)
}
