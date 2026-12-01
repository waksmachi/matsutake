//! Furigana in the format of the bundle, `[場所|ば|しょ]とかある？`, from the pieces of a cut.
//!
//! The reading of a piece is shared out among its runs of kanji by its kana: 食べ タベ gives 食 た.
//! A run takes a reading for each kanji where JmdictFurigana splits that run and reading so
//! (場所 ばしょ: ば, しょ), else 1 reading for the run (今日 きょう). Text that is not kanji has no
//! furigana. A piece whose kana do not match its reading takes 1 reading for all of its text.

use std::collections::HashMap;
use std::sync::Mutex;

use regex::Regex;
use rusqlite::Connection;

use crate::Error;
use crate::dictcheck::Reading;
use crate::text::{chars, hiragana, is_kana, is_kanji, nfkc, norm, r};
use crate::words::Piece;

/// The furigana of a written form: (start, length, kana) of each piece.
type Segments = Vec<(usize, usize, String)>;

pub struct Furigana {
    /// (run, reading) -> the length of the kana of each kanji, from JmdictFurigana.
    split: HashMap<(String, Reading), Vec<usize>>,
    patterns: Mutex<HashMap<String, Regex>>,
}

impl Furigana {
    pub fn load(con: &Connection) -> Result<Furigana, Error> {
        let mut split = HashMap::new();
        let mut stmt = con.prepare(
            "select f.written_form_id, f.reading_id, w.text, f.start, f.length, f.kana
             from furigana f join written_form w on w.id = f.written_form_id
             order by f.written_form_id, f.reading_id, f.position",
        )?;
        let mut rows = stmt.query([])?;
        let mut group: Option<((i64, i64), String, Segments)> = None;
        let mut flush = |text: &str, ss: &[(usize, usize, String)]| {
            let text = chars(&nfkc(text));
            let mut i = 0;
            while i < text.len() {
                if !is_kanji(text[i]) {
                    i += 1;
                    continue;
                }
                let mut j = i;
                while j < text.len() && is_kanji(text[j]) {
                    j += 1;
                }
                let mut inside: Vec<&(usize, usize, String)> =
                    ss.iter().filter(|s| s.0 >= i && s.0 + s.1 <= j).collect();
                if j - i > 1 && inside.len() == j - i && inside.iter().all(|s| s.1 == 1) {
                    inside.sort();
                    let kana: String = inside.iter().map(|s| s.2.as_str()).collect();
                    split
                        .entry((text[i..j].iter().collect::<String>(), chars(&r(&kana))))
                        .or_insert_with(|| inside.iter().map(|s| s.2.chars().count()).collect());
                }
                i = j;
            }
        };
        while let Some(row) = rows.next()? {
            let key = (row.get::<_, i64>(0)?, row.get::<_, i64>(1)?);
            let seg = (
                row.get::<_, i64>(3)? as usize,
                row.get::<_, i64>(4)? as usize,
                row.get::<_, String>(5)?,
            );
            match &mut group {
                Some((k, _, ss)) if *k == key => ss.push(seg),
                _ => {
                    if let Some((_, text, ss)) = group.take() {
                        flush(&text, &ss);
                    }
                    group = Some((key, row.get(2)?, vec![seg]));
                }
            }
        }
        if let Some((_, text, ss)) = group.take() {
            flush(&text, &ss);
        }
        Ok(Furigana {
            split,
            patterns: Mutex::new(HashMap::new()),
        })
    }

    fn regex(&self, pattern: &str) -> Regex {
        let mut cache = self.patterns.lock().unwrap_or_else(|e| e.into_inner());
        cache
            .entry(pattern.to_owned())
            .or_insert_with(|| Regex::new(pattern).expect("a furigana pattern"))
            .clone()
    }

    /// Furigana of 1 piece: text (normalized) and orig (its characters in the sentence, as many),
    /// reading (as [`r`] spells it) and raw (the reader's characters, as many).
    pub fn piece(&self, text: &str, orig: &str, reading: &[char], raw: &str) -> String {
        let t = chars(text);
        let o = chars(orig);
        let raw_c = chars(raw);
        if !t.iter().any(|c| is_kanji(*c)) {
            return orig.to_owned();
        }
        if o.len() != t.len() {
            // NFKC changed the length: 1 reading for all
            return format!("[{orig}|{}]", hiragana(raw));
        }
        let mut pattern = String::from("^(?:");
        let mut runs = Vec::new();
        let mut i = 0;
        while i < t.len() {
            let c = t[i];
            if is_kanji(c) {
                let mut j = i;
                while j < t.len() && is_kanji(t[j]) {
                    j += 1;
                }
                pattern += if j < t.len() { "(.+?)" } else { "(.+)" };
                runs.push((i, j));
                i = j;
            } else if is_kana(c) {
                pattern += &match c {
                    'ー' => ".".to_owned(),
                    'は' => "[ハワ]".to_owned(),
                    'へ' => "[ヘエ]".to_owned(),
                    'ッ' | 'っ' => "ッ?".to_owned(),
                    _ => regex::escape(&norm(&c.to_string())),
                };
                i += 1;
            } else {
                // digits, Latin: their reading, no furigana
                let mut j = i;
                while j < t.len() && !(is_kanji(t[j]) || is_kana(t[j])) {
                    j += 1;
                }
                pattern += if j < t.len() { "(?:.*?)" } else { "(?:.*)" };
                i = j;
            }
        }
        pattern += ")$";
        let target: String = reading.iter().collect();
        let Some(m) = self.regex(&pattern).captures(&target) else {
            return format!("[{orig}|{}]", hiragana(raw));
        };
        let char_at = |byte: usize| target[..byte].chars().count();
        let mut out = String::new();
        let mut last = 0;
        for (g, (a, b)) in runs.iter().enumerate() {
            out.extend(&o[last..*a]);
            let span = m.get(g + 1).expect("each run has its group");
            let (s, e) = (char_at(span.start()), char_at(span.end()));
            let kana: String = raw_c[s..e].iter().collect();
            let run: String = t[*a..*b].iter().collect();
            let lengths = if b - a > 1 {
                self.split.get(&(run, chars(&r(&kana))))
            } else {
                None
            };
            let orig_run: String = o[*a..*b].iter().collect();
            match lengths {
                Some(lengths) if lengths.iter().sum::<usize>() == e - s => {
                    let kc = chars(&kana);
                    let mut pieces = Vec::new();
                    let mut k = 0;
                    for n in lengths {
                        pieces.push(hiragana(&kc[k..k + n].iter().collect::<String>()));
                        k += n;
                    }
                    out += &format!("[{orig_run}|{}]", pieces.join("|"));
                }
                _ => out += &format!("[{orig_run}|{}]", hiragana(&kana)),
            }
            last = *b;
        }
        out.extend(&o[last..]);
        out
    }

    /// Furigana of a sentence (its text as it is) from the pieces of its cut.
    pub fn sentence(&self, text: &str, pieces: &[Piece]) -> String {
        let t = chars(text);
        let mut out = String::new();
        let mut last = 0;
        for p in pieces {
            out.extend(&t[last..p.start]);
            let orig: String = t[p.start..p.end].iter().collect();
            out += &self.piece(&p.text, &orig, &p.reading, &p.raw);
            last = p.end;
        }
        out.extend(&t[last..]);
        out
    }
}
