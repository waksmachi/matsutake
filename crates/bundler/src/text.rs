//! Characters and readings: kana, kanji and punctuation, and readings as the dictionary compares
//! them.

use unicode_general_category::{GeneralCategory as G, get_general_category};
use unicode_normalization::UnicodeNormalization;

/// Hiragana as katakana.
pub fn kata(s: &str) -> String {
    s.chars().map(kata_char).collect()
}

pub fn kata_char(c: char) -> char {
    if ('ぁ'..='ゖ').contains(&c) {
        char::from_u32(c as u32 + 0x60).unwrap_or(c)
    } else {
        c
    }
}

/// Katakana as hiragana.
pub fn hiragana(s: &str) -> String {
    s.chars()
        .map(|c| {
            if ('ァ'..='ヶ').contains(&c) {
                char::from_u32(c as u32 - 0x60).unwrap_or(c)
            } else {
                c
            }
        })
        .collect()
}

pub fn nfkc(s: &str) -> String {
    s.nfkc().collect()
}

/// Each character of s in NFKC, one after another: the text of Sudachi's parse.
pub fn nfkc_by_char(s: &str) -> String {
    s.chars()
        .flat_map(|c| nfkc_char(c).chars().collect::<Vec<_>>())
        .collect()
}

pub fn nfkc_char(c: char) -> String {
    std::iter::once(c).nfkc().collect()
}

fn fold(c: char) -> char {
    match c {
        'ヂ' => 'ジ',
        'ヅ' => 'ズ',
        'ヲ' => 'オ',
        'ヮ' => 'ワ',
        'ヵ' => 'カ',
        'ヶ' => 'ケ',
        c => c,
    }
}

/// NFKC, in katakana, with ヂヅヲヮヵヶ as ジズオワカケ.
pub fn norm(s: &str) -> String {
    nfkc(s).chars().map(|c| fold(kata_char(c))).collect()
}

pub fn is_kana(c: char) -> bool {
    ('ぁ'..='ゖ').contains(&c) || ('ァ'..='ヺ').contains(&c) || c == 'ー'
}

pub fn is_kanji(c: char) -> bool {
    ('一'..='鿿').contains(&c) || ('㐀'..='䶿').contains(&c) || c == '々' || c == '〆'
}

pub fn is_punct(c: char) -> bool {
    use G::*;
    matches!(
        get_general_category(c),
        ConnectorPunctuation
            | DashPunctuation
            | OpenPunctuation
            | ClosePunctuation
            | InitialPunctuation
            | FinalPunctuation
            | OtherPunctuation
            | SpaceSeparator
            | LineSeparator
            | ParagraphSeparator
            | OtherSymbol
    ) || "・〜～…".contains(c)
}

/// A digit: a decimal digit, or a digit written another way (₂, ², ①), which NFKC writes as
/// decimal digits.
pub fn is_digit(c: char) -> bool {
    match get_general_category(c) {
        G::DecimalNumber => true,
        G::OtherNumber => {
            let n = nfkc_char(c);
            !n.is_empty()
                && n.chars()
                    .all(|d| get_general_category(d) == G::DecimalNumber)
        }
        _ => false,
    }
}

/// The vowel of a kana of the アイウエオ rows.
pub fn vowel(c: char) -> Option<char> {
    const ROWS: [(&str, char); 5] = [
        ("アカガサザタダナハバパマヤャラワァ", 'ア'),
        ("イキギシジチニヒビピミリィ", 'イ'),
        ("ウクグスズツヌフブプムユュルゥ", 'ウ'),
        ("エケゲセゼテデネヘベペメレェ", 'エ'),
        ("オコゴソゾトドノホボポモヨョロォ", 'オ'),
    ];
    ROWS.iter()
        .find(|(row, _)| row.contains(c))
        .map(|(_, v)| *v)
}

/// ー spelled as the dictionary spells it: ウ after an オ-row kana, イ after an エ-row one, else
/// the vowel (シュー is シュウ, ケー is ケイ, カー is カア).
pub fn long_vowels(s: &str) -> String {
    let mut out: Vec<char> = Vec::with_capacity(s.len());
    for mut c in s.chars() {
        if c == 'ー'
            && let Some(v) = out.last().and_then(|&p| vowel(p))
        {
            c = match v {
                'オ' => 'ウ',
                'エ' => 'イ',
                v => v,
            };
        }
        out.push(c);
    }
    out.into_iter().collect()
}

/// A reading as the dictionary compares it: katakana, ー as its vowel, ヲ as オ.
pub fn r(s: &str) -> String {
    long_vowels(&norm(s))
}

/// The reading, punctuation dropped, as [`r`] spells it, and the raw characters of each of its
/// characters (for furigana).
pub fn reading_chars(reading: &str) -> (Vec<char>, Vec<char>) {
    let mut out = String::new();
    let mut raw = Vec::new();
    for c in reading.chars() {
        for ch in nfkc_char(c).chars() {
            if is_punct(ch) {
                continue;
            }
            out.push_str(&norm(&ch.to_string()));
            raw.push(ch);
        }
    }
    (long_vowels(&out).chars().collect(), raw)
}

/// A sentence, NFKC character by character, with the index in the sentence of each character of
/// the normalized text.
#[derive(Clone, Debug)]
pub struct Text {
    pub text: Vec<char>,
    pub norm: Vec<char>,
    orig: Vec<usize>,
}

impl Text {
    pub fn new(text: &str) -> Text {
        let mut norm = Vec::new();
        let mut orig = Vec::new();
        for (i, c) in text.chars().enumerate() {
            for ch in nfkc_char(c).chars() {
                norm.push(ch);
                orig.push(i);
            }
        }
        Text {
            text: text.chars().collect(),
            norm,
            orig,
        }
    }

    pub fn norm_string(&self) -> String {
        self.norm.iter().collect()
    }

    /// The characters of the sentence that the normalized characters b..e come from.
    pub fn span(&self, b: usize, e: usize) -> (usize, usize) {
        (self.orig[b], self.orig[e - 1] + 1)
    }
}

/// The characters of s, to index them one by one.
pub fn chars(s: &str) -> Vec<char> {
    s.chars().collect()
}

pub fn starts_with_at(hay: &[char], needle: &[char], at: usize) -> bool {
    at <= hay.len() && hay[at..].starts_with(needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readings_as_the_dictionary_compares_them() {
        assert_eq!(r("しゅーきょう"), "シュウキョウ");
        assert_eq!(r("ケー"), "ケイ");
        assert_eq!(r("ヲ"), "オ");
        assert_eq!(long_vowels("カー"), "カア");
        let (out, raw) = reading_chars("キョウ、ハレ！");
        assert_eq!(out.iter().collect::<String>(), "キョウハレ");
        assert_eq!(raw.len(), 5);
    }

    #[test]
    fn a_text_maps_its_normalized_characters_back() {
        let t = Text::new("ＭＶは㌔");
        assert_eq!(t.norm_string(), "MVはキロ");
        assert_eq!(t.span(3, 5), (3, 4));
    }
}
