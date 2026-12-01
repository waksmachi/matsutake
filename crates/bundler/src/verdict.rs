//! Whether a reading of a sentence passes the checks: the dictionary's ([`crate::dictcheck`]) and
//! the parse's ([`crate::words::Lexicon::passes`]).

use std::sync::LazyLock;

use regex::Regex;

use crate::Error;
use crate::dictcheck::{Dictionary, check};
use crate::numbers::kanji_texts;
use crate::words::Lexicon;

/// The version of the check: a verdict of an older check is redone.
pub const CHECK_VERSION: u32 = 5;

static NOT_READ: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new("[0-9０-９A-Za-zＡ-Ｚａ-ｚ\u{3041}-\u{3096}\u{3400}-\u{9fff}]").unwrap()
});

/// The ends of a proper name in a text.
const NAME_START: char = '\u{e000}';
const NAME_END: char = '\u{e001}';

/// The text with the ends of its proper names, as (start, end), marked.
fn mark(text: &str, names: &[(usize, usize)]) -> String {
    let mut out = String::new();
    for (i, c) in text.chars().enumerate() {
        if names.iter().any(|n| n.0 == i) {
            out.push(NAME_START);
        }
        out.push(c);
        if names.iter().any(|n| n.1 == i + 1) {
            out.push(NAME_END);
        }
    }
    out
}

/// The text with no marks, and its proper names.
fn unmark(marked: &str) -> (String, Vec<(usize, usize)>) {
    let (mut text, mut names, mut start, mut n) = (String::new(), Vec::new(), 0, 0);
    for c in marked.chars() {
        match c {
            NAME_START => start = n,
            NAME_END => names.push((start, n)),
            c => {
                text.push(c);
                n += 1;
            }
        }
    }
    (text, names)
}

/// None if the reading of the text with the proper names `names`, as (start, end), passes, or why it
/// fails. Digits are checked as kanji numerals, each way they may be written; the reading passes if
/// one of them passes.
pub fn verdict(
    kd: &Dictionary,
    lx: &mut Lexicon,
    text: &str,
    names: &[(usize, usize)],
    reading: &str,
) -> Result<Option<String>, Error> {
    if reading.is_empty() {
        return Ok(Some("empty".into()));
    }
    if let Some(m) = NOT_READ.find(reading) {
        return Ok(Some(format!("not read: {}", m.as_str())));
    }
    let mut first = None;
    for t in kanji_texts(&mark(text, names)) {
        let (t, names) = unmark(&t);
        let r = match check(kd, &t, &names, reading) {
            Some(r) => Some(format!("dictionary: {r}")),
            None => lx
                .passes(&t, &names, reading)?
                .map(|r| format!("parse: {r}")),
        };
        match r {
            None => return Ok(None),
            Some(r) => first = first.or(Some(r)),
        }
    }
    Ok(first)
}
