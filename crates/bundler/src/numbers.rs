//! Digits as kanji numerals, so that a number is checked like 三十 rather than read as anything.
//!
//! `kanji_texts("7時30分")` gives the sentence with each run of digits written as a number
//! (七時三十分) and digit by digit (七時三零分), in every combination up to a limit.

use std::sync::LazyLock;

use regex::Regex;

use crate::text::{is_digit, nfkc_char};

const DIGIT: [char; 10] = ['零', '一', '二', '三', '四', '五', '六', '七', '八', '九'];
const LIMIT: usize = 16;
static RUN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[0-9]{1,3}(?:,[0-9]{3})+(?:\.[0-9]+)?|[0-9]+(?:\.[0-9]+)?").unwrap()
});

/// 七千八百万 for 78000000, in groups of 4 digits.
fn as_number(mut n: u64) -> String {
    if n == 0 {
        return "零".into();
    }
    let mut out = String::new();
    for (unit, size) in [
        ("兆", 1_000_000_000_000u64),
        ("億", 100_000_000),
        ("万", 10_000),
        ("", 1),
    ] {
        let mut g = n / size;
        n %= size;
        if g == 0 {
            continue;
        }
        let mut s = String::new();
        for (k, place) in [(1000, '千'), (100, '百'), (10, '十')] {
            let d = g / k;
            g %= k;
            if d > 0 {
                if d != 1 {
                    s.push(DIGIT[d as usize]);
                }
                s.push(place);
            }
        }
        if g > 0 {
            s.push(DIGIT[g as usize]);
        }
        out += if s.is_empty() { "一" } else { &s };
        out += unit;
    }
    out
}

fn by_digit(s: &str) -> String {
    s.chars()
        .filter_map(|c| c.to_digit(10))
        .map(|d| DIGIT[d as usize])
        .collect()
}

/// The ways a run of digits may be written in kanji.
fn readings(run: &str) -> Vec<String> {
    let plain = run.replace(',', "");
    let (whole, frac) = plain.split_once('.').unwrap_or((&plain, ""));
    let tail = if frac.is_empty() {
        String::new()
    } else {
        format!("点{}", by_digit(frac))
    };
    let mut out = vec![by_digit(whole) + &tail];
    if whole.len() <= 16 && !(whole.len() > 1 && whole.starts_with('0')) {
        let k = as_number(whole.parse().unwrap_or(0));
        let mut front = vec![k.clone() + &tail];
        if k.starts_with('千') {
            front.push(format!("一{k}{tail}"));
        }
        front.extend(out);
        out = front;
    }
    dedup(out)
}

fn dedup(v: Vec<String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    v.into_iter().filter(|x| seen.insert(x.clone())).collect()
}

/// The text with its digits in kanji: every combination of the ways to write each run, or the text
/// itself if it has no digits.
pub fn kanji_texts(text: &str) -> Vec<String> {
    let t: String = text
        .chars()
        .map(|c| {
            if is_digit(c) || "，．％".contains(c) {
                nfkc_char(c)
            } else {
                c.to_string()
            }
        })
        .collect::<String>()
        .replace('%', "パーセント");
    let runs: Vec<regex::Match> = RUN.find_iter(&t).collect();
    if runs.is_empty() {
        return vec![text.to_owned()];
    }
    let options: Vec<Vec<String>> = runs.iter().map(|m| readings(m.as_str())).collect();
    // itertools.product: the last run changes fastest
    let mut combos: Vec<Vec<usize>> = Vec::new();
    let mut idx = vec![0usize; options.len()];
    'outer: loop {
        combos.push(idx.clone());
        if combos.len() == LIMIT {
            break;
        }
        for k in (0..options.len()).rev() {
            idx[k] += 1;
            if idx[k] < options[k].len() {
                continue 'outer;
            }
            idx[k] = 0;
        }
        break;
    }
    if combos.len() == LIMIT {
        // too many: all as numbers, or all digit by digit
        combos = vec![
            vec![0; options.len()],
            options.iter().map(|o| o.len() - 1).collect(),
        ];
    }
    let out = combos
        .iter()
        .map(|c| {
            let mut s = String::new();
            let mut last = 0;
            for (m, (k, o)) in runs.iter().zip(c.iter().zip(&options)) {
                s += &t[last..m.start()];
                s += &o[*k];
                last = m.end();
            }
            s + &t[last..]
        })
        .collect();
    dedup(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digits_become_numbers_and_digit_by_digit() {
        assert_eq!(kanji_texts("7時30分"), ["七時三十分", "七時三零分"]);
        assert_eq!(as_number(78_000_000), "七千八百万");
        assert_eq!(readings("1000"), ["千", "一千", "一零零零"]);
        assert_eq!(kanji_texts("犬"), ["犬"]);
    }
}
