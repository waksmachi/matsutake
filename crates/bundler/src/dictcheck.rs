//! The dictionary check of a reading. [`check`] gives `None` if the reading passes, or why it
//! fails.
//!
//! The reading is aligned to the sentence: kana in the sentence must appear in the reading (は may
//! be ワ, へ may be エ, を may be オ), and each run of kanji must take a reading that the dictionary
//! allows. A run of kanji is cut into pieces, where a piece is the kanji of a JMdict written form
//! (with the readings of the word) or a single kanji (with its KANJIDIC readings as well). The cut
//! must use the fewest pieces, where each word counts as 1 piece, so 水分 must be read as スイブン,
//! not as 水 + 分 (ミズブン). When kana follow the run, its last kanji may also stand alone, as the
//! stem of a word that the kana inflect (夜見た is 夜 + 見た, though 夜見 is a word), unless the
//! kana is a particle that follows nouns (水分を is still 水分).
//!
//! Numbers and counters: a word made only of numerals counts as many pieces as it has, so 二八一八
//! may be read digit by digit (ニハチイチハチ), and after a number (3日間, 三ヶ月間) the first kanji
//! of the run may stand alone as the counter (日 + 間, 月 + 間), though 日間 and 月間 are words.
//!
//! Sound changes: a reading may voice its first kana (rendaku), and a ク or キ before a カ-row kana,
//! or a ツ or チ before a カ-, サ-, タ- or ハ-row kana, may become ッ (with ハ becoming パ), at the
//! end of a piece or inside it (屋上緑化 オクジョウリョクカ is also オクジョウリョッカ).
//!
//! A reading that fails is checked again with the name readings of the kanji (KANJIDIC2's nanori) as
//! pieces too, and then with the kanji of the proper names that a model marked in the sentence read
//! in any way. A name never counts as fewer pieces, so it can allow a reading but not force one.

use std::collections::{HashMap, HashSet};

use rusqlite::Connection;

use crate::Error;
use crate::text::{
    chars, is_digit, is_kana, is_kanji, is_punct, long_vowels, nfkc, norm, starts_with_at,
};

pub type Reading = Vec<char>;
/// The furigana of a written form: (start, length, kana) of each piece.
type Segments = Vec<(usize, usize, String)>;
pub type Readings = HashSet<Reading>;

const NUMERALS: &str = "〇一二三四五六七八九十百千万億兆";

fn voiced(c: char) -> Option<char> {
    let (a, b) = (
        "カキクケコサシスセソタチツテトハヒフヘホ",
        "ガギグゲゴザジズゼゾダヂヅデドバビブベボ",
    );
    a.chars()
        .position(|x| x == c)
        .and_then(|i| b.chars().nth(i))
}

fn semi(c: char) -> Option<char> {
    "ハヒフヘホ"
        .chars()
        .position(|x| x == c)
        .and_then(|i| "パピプペポ".chars().nth(i))
}

fn geminates(c: char, next: char) -> bool {
    match c {
        'ク' | 'キ' => "カキクケコ".contains(next),
        'ツ' | 'チ' => "カキクケコサシスセソタチツテトハヒフヘホ".contains(next),
        _ => false,
    }
}

/// Rendaku at the start, a small ッ for a final ツ, チ, ク or キ, and ッ inside the reading where two
/// pieces of a compound join (緑化 リョクカ, リョッカ). Not the reading itself.
pub fn variants(r: &[char]) -> Readings {
    let mut forms: Readings = HashSet::from([r.to_vec()]);
    for i in 0..r.len().saturating_sub(1) {
        if geminates(r[i], r[i + 1]) {
            let next = semi(r[i + 1]).unwrap_or(r[i + 1]);
            let more: Vec<Reading> = forms
                .iter()
                .map(|f| {
                    let mut g = f[..i].to_vec();
                    g.push('ッ');
                    g.push(next);
                    g.extend_from_slice(&f[i + 2..]);
                    g
                })
                .collect();
            forms.extend(more);
        }
    }
    let mut out = forms.clone();
    for f in &forms {
        if f.is_empty() {
            continue;
        }
        if let Some(v) = voiced(f[0]) {
            out.insert([&[v], &f[1..]].concat());
        }
        if let Some(v) = semi(f[0]) {
            out.insert([&[v], &f[1..]].concat());
        }
        if f.len() > 1 && "ツチクキ".contains(f[f.len() - 1]) {
            out.insert([&f[..f.len() - 1], &['ッ'][..]].concat());
        }
        if f.ends_with(&['ジ', 'ュ', 'ウ']) {
            out.insert([&f[..f.len() - 1], &['ッ'][..]].concat());
            out.insert([&f[..f.len() - 2], &['ッ'][..]].concat());
        }
    }
    out.remove(r);
    out
}

fn with_variants(map: HashMap<String, Readings>) -> HashMap<String, Readings> {
    map.into_iter()
        .map(|(k, rs)| {
            let mut all = rs.clone();
            for r in &rs {
                all.extend(variants(r));
            }
            (k, all)
        })
        .collect()
}

/// A part of a written form, to match against a reading: a run of kanji, which takes 1 or more
/// characters (as few as can be, but all that are left at the end), or a kana that must be there.
enum Part {
    Run,
    Literal(Vec<char>),
}

/// The readings of the kanji runs of a written form, or None if its kana do not match the reading
/// or it has no run or more than 3.
pub fn align(text: &str, reading: &str) -> Option<Vec<(String, Reading)>> {
    let t = chars(text);
    let mut parts = Vec::new();
    let mut runs = Vec::new();
    let mut i = 0;
    while i < t.len() {
        if is_kanji(t[i]) {
            let mut j = i;
            while j < t.len() && is_kanji(t[j]) {
                j += 1;
            }
            parts.push(Part::Run);
            runs.push(t[i..j].iter().collect::<String>());
            i = j;
        } else {
            parts.push(Part::Literal(chars(&norm(&t[i].to_string()))));
            i += 1;
        }
    }
    if runs.is_empty() || runs.len() > 3 {
        return None;
    }
    let target = chars(&norm(reading));
    let mut groups = Vec::new();
    if !match_parts(&parts, &target, 0, &mut groups) {
        return None;
    }
    Some(runs.into_iter().zip(groups).collect())
}

/// Whether parts match target[at..] whole, as a regular expression of them would: each run but a
/// final one as short as can be, and a run takes no line break. The readings of the runs go to
/// groups.
fn match_parts(parts: &[Part], target: &[char], at: usize, groups: &mut Vec<Reading>) -> bool {
    let Some((first, rest)) = parts.split_first() else {
        return at == target.len();
    };
    match first {
        Part::Literal(l) => {
            starts_with_at(target, l, at) && match_parts(rest, target, at + l.len(), groups)
        }
        Part::Run => {
            let lengths: Vec<usize> = if rest.is_empty() {
                vec![target.len().saturating_sub(at)]
            } else {
                (1..=target.len().saturating_sub(at)).collect()
            };
            for n in lengths {
                if n == 0 || target[at..at + n].contains(&'\n') {
                    if target[at..at + n].contains(&'\n') {
                        break;
                    }
                    continue;
                }
                groups.push(target[at..at + n].to_vec());
                if match_parts(rest, target, at + n, groups) {
                    return true;
                }
                groups.pop();
            }
            false
        }
    }
}

/// The readings that the check allows: of runs of kanji in words, of single kanji, and of single
/// kanji in names.
pub struct Dictionary {
    word: HashMap<String, Readings>,
    pub char: HashMap<char, Readings>,
    pub name: HashMap<String, Readings>,
    longest: usize,
}

impl Dictionary {
    /// The dictionary of content.db.
    pub fn load(con: &Connection) -> Result<Dictionary, Error> {
        let mut word: HashMap<String, Readings> = HashMap::new();
        let mut stmt = con.prepare(
            "select f.written_form_id, f.reading_id, w.text, f.start, f.length, f.kana
             from furigana f join written_form w on w.id = f.written_form_id
             order by f.written_form_id, f.reading_id, f.position",
        )?;
        let mut rows = stmt.query([])?;
        let mut group: Option<((i64, i64), Vec<char>, Segments)> = None;
        let flush = |g: &(Vec<char>, Vec<(usize, usize, String)>),
                     word: &mut HashMap<String, Readings>| {
            let (text, ss) = g;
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
                let inside: Vec<&(usize, usize, String)> =
                    ss.iter().filter(|s| s.0 >= i && s.0 + s.1 <= j).collect();
                if inside.iter().map(|s| s.1).sum::<usize>() == j - i {
                    let kana: String = inside.iter().map(|s| s.2.as_str()).collect();
                    word.entry(text[i..j].iter().collect())
                        .or_default()
                        .insert(chars(&norm(&kana)));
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
                        flush(&(text, ss), &mut word);
                    }
                    group = Some((key, chars(&row.get::<_, String>(2)?), vec![seg]));
                }
            }
        }
        if let Some((_, text, ss)) = group.take() {
            flush(&(text, ss), &mut word);
        }
        // The furigana miss many readings (彼方 かなた, 水面 みなも), so also align each written form
        // with each reading of its word: its kana must match, its kanji runs take the rest.
        let mut stmt = con.prepare(
            "select w.text, r.text from written_form w join reading r on r.word_id = w.word_id",
        )?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let (text, reading): (String, String) = (row.get(0)?, row.get(1)?);
            for (run, g) in align(&text, &reading).unwrap_or_default() {
                word.entry(run).or_default().insert(g);
            }
        }
        let word = with_variants(word);
        let mut char: HashMap<char, Readings> = HashMap::new();
        let mut stmt = con.prepare("select character_id, text from character_reading")?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let (cp, text): (u32, String) = (row.get(0)?, row.get(1)?);
            let stem = norm(text.trim_matches('-').split('.').next().unwrap_or(""));
            if let (Some(c), false) = (char::from_u32(cp), stem.is_empty()) {
                let stem = chars(&stem);
                let e = char.entry(c).or_default();
                e.extend(variants(&stem));
                e.insert(stem);
            }
        }
        // a zero read out digit by digit (numbers.rs)
        char.entry('零')
            .or_default()
            .extend([chars("ゼロ"), chars("マル")]);
        let mut name: HashMap<String, Readings> = HashMap::new();
        let mut stmt = con.prepare("select character_id, text from character_nanori")?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let (cp, text): (u32, String) = (row.get(0)?, row.get(1)?);
            if let Some(c) = char::from_u32(cp) {
                name.entry(c.to_string())
                    .or_default()
                    .insert(chars(&norm(&text)));
            }
        }
        let name = with_variants(name);
        // ー in the dictionary's readings spelled as in the model's (炒飯 チャーハン is チャアハン)
        let lv = |m: HashMap<String, Readings>| -> HashMap<String, Readings> {
            m.into_iter()
                .map(|(k, rs)| {
                    let rs = rs
                        .into_iter()
                        .map(|r| chars(&long_vowels(&r.iter().collect::<String>())))
                        .collect();
                    (k, rs)
                })
                .collect()
        };
        let (word, name) = (lv(word), lv(name));
        let longest = word
            .keys()
            .chain(name.keys())
            .map(|k| k.chars().count())
            .max()
            .unwrap_or(1);
        Ok(Dictionary {
            word,
            char,
            name,
            longest,
        })
    }

    pub fn word_readings(&self, run: &str) -> Option<&Readings> {
        self.word.get(run)
    }

    /// 1 for a piece, but a word of numerals only (二八, 一八) is its length: any cut of a number is
    /// as good.
    fn cost(k: &[char]) -> usize {
        if k.len() > 1 && k.iter().all(|c| NUMERALS.contains(*c)) {
            k.len()
        } else {
            1
        }
    }

    /// (length, readings) of each piece that starts at run[i]. With names, a piece also takes the
    /// readings of the names; a single kanji only with single_names.
    fn pieces(
        &self,
        run: &[char],
        i: usize,
        prev: Option<char>,
        names: bool,
        single_names: bool,
    ) -> Vec<(usize, Readings)> {
        let mut out = Vec::new();
        for n in 1..=self.longest.min(run.len() - i) {
            let k: String = run[i..i + n].iter().collect();
            let mut rs: Readings = self.word.get(&k).cloned().unwrap_or_default();
            if names
                && (n > 1 || single_names)
                && let Some(x) = self.name.get(&k)
            {
                rs.extend(x.iter().cloned());
            }
            if n == 1 {
                let c = if run[i] != '々' { Some(run[i]) } else { prev };
                if let Some(x) = c.and_then(|c| self.char.get(&c)) {
                    rs.extend(x.iter().cloned());
                }
                if run[i] == '々'
                    && let Some(p) = prev
                {
                    let mut base: Readings =
                        self.word.get(&p.to_string()).cloned().unwrap_or_default();
                    base.extend(self.char.get(&p).cloned().unwrap_or_default());
                    for r in &base {
                        rs.extend(variants(r));
                    }
                }
            }
            if !rs.is_empty() {
                out.push((n, rs));
            }
        }
        out
    }

    /// The least cost of a cut of run into pieces (None if it cannot be cut).
    fn fewest(&self, run: &[char]) -> Option<usize> {
        let mut best: Vec<Option<usize>> = vec![None; run.len() + 1];
        best[0] = Some(0);
        for i in 0..run.len() {
            let Some(b) = best[i] else { continue };
            let prev = if i > 0 { Some(run[i - 1]) } else { None };
            for (n, _) in self.pieces(run, i, prev, false, true) {
                let c = b + Self::cost(&run[i..i + n]);
                if best[i + n].is_none_or(|x| c < x) {
                    best[i + n] = Some(c);
                }
            }
        }
        best[run.len()]
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Kana(char),
    Kanji(Vec<char>),
    /// As many kanji of a proper name.
    Name(usize),
    Any(Vec<char>),
}

/// A kanji of a proper name, in a sentence that [`tokens`] reads.
const NAME: char = '\u{e000}';
/// The most kana of each character of a proper name.
pub const NAME_KANA: usize = 5;

/// The sentence with each kanji of its proper names, as (start, end), replaced by [`NAME`].
fn hide_names(sentence: &str, names: &[(usize, usize)]) -> String {
    sentence
        .chars()
        .enumerate()
        .map(|(i, c)| {
            if is_kanji(c) && names.iter().any(|&(s, e)| s <= i && i < e) {
                NAME
            } else {
                c
            }
        })
        .collect()
}

/// The sentence as kana, runs of kanji, and runs of anything else; punctuation left out.
fn tokens(sentence: &str) -> Vec<Tok> {
    let s = chars(&nfkc(sentence));
    let mut out = Vec::new();
    let mut i = 0;
    while i < s.len() {
        let c = s[i];
        if is_kanji(c) {
            let mut j = i;
            while j < s.len() && is_kanji(s[j]) {
                j += 1;
            }
            out.push(Tok::Kanji(s[i..j].to_vec()));
            i = j;
        } else if c == NAME {
            let mut j = i;
            while j < s.len() && s[j] == NAME {
                j += 1;
            }
            out.push(Tok::Name(j - i));
            i = j;
        } else if c == 'ヶ' || c == 'ヵ' {
            out.push(Tok::Kana('ヶ'));
            i += 1;
        } else if is_kana(c) {
            out.push(Tok::Kana(norm(&c.to_string()).chars().next().unwrap_or(c)));
            i += 1;
        } else if is_punct(c) {
            i += 1;
        } else {
            let mut j = i;
            while j < s.len()
                && !(is_kana(s[j]) || is_kanji(s[j]) || is_punct(s[j]) || s[j] == NAME)
            {
                j += 1;
            }
            out.push(Tok::Any(s[i..j].to_vec()));
            i = j;
        }
    }
    out
}

const NOUN_NEXT: &str = "オガハノモヘヤトデダニナヶ";

/// None if the reading of the sentence with the proper names `names`, as (start, end), passes, or
/// why it fails.
pub fn check(
    d: &Dictionary,
    sentence: &str,
    names: &[(usize, usize)],
    reading: &str,
) -> Option<&'static str> {
    let r = check1(d, sentence, reading, false);
    if r == Some("does not align")
        && (check1(d, sentence, reading, true).is_none()
            || !names.is_empty()
                && check1(d, &hide_names(sentence, names), reading, true).is_none())
    {
        return None;
    }
    r
}

fn check1(d: &Dictionary, sentence: &str, reading: &str, names: bool) -> Option<&'static str> {
    let out: Vec<char> = chars(&long_vowels(
        &norm(reading)
            .chars()
            .filter(|c| !is_punct(*c))
            .collect::<String>(),
    ));
    if out.is_empty() {
        return Some("empty");
    }
    if out.iter().any(|c| is_kanji(*c)) {
        return Some("kanji in the reading");
    }
    let c = Check {
        d,
        out: &out,
        names,
        toks: tokens(sentence),
        memo: HashMap::new(),
    };
    let mut c = c;
    if c.go(0, 0) {
        None
    } else {
        Some("does not align")
    }
}

struct Check<'a> {
    d: &'a Dictionary,
    out: &'a [char],
    names: bool,
    toks: Vec<Tok>,
    memo: HashMap<(usize, usize), bool>,
}

impl Check<'_> {
    /// Positions in out where run, read from p, can end. A run with a number inside may also be
    /// read as the kanji before the number, the number, and the rest after it with its counter
    /// first (下四桁 シモ + ヨン + ケタ, though 四桁 is ヨケタ).
    fn run_ends(
        &self,
        run: &[char],
        p: usize,
        before_kana: bool,
        after_number: bool,
    ) -> HashSet<usize> {
        let mut ends = self.cut_ends(run, p, before_kana, after_number);
        let Some(a) = run.iter().position(|c| NUMERALS.contains(*c)) else {
            return ends;
        };
        let mut b = a;
        while b < run.len() && NUMERALS.contains(run[b]) {
            b += 1;
        }
        if b == run.len() {
            return ends;
        }
        let starts = if a > 0 {
            self.cut_ends(&run[..a], p, false, after_number)
        } else {
            HashSet::from([p])
        };
        for q in starts {
            for q2 in self.cut_ends(&run[a..b], q, false, false) {
                ends.extend(self.run_ends(&run[b..], q2, before_kana, true));
            }
        }
        ends
    }

    fn cut_ends(
        &self,
        run: &[char],
        p: usize,
        before_kana: bool,
        after_number: bool,
    ) -> HashSet<usize> {
        let d = self.d;
        let need = d.fewest(run);
        let strict = need.is_some();
        let stem = if strict && before_kana && run.len() > 1 {
            d.fewest(&run[..run.len() - 1])
        } else {
            None
        };
        let head = if strict && after_number && run.len() > 1 {
            d.fewest(&run[1..])
        } else {
            None
        };
        // 3日間続いた: 日 + 間 + 続
        let both = if head.is_some() && stem.is_some() && run.len() > 2 {
            d.fewest(&run[1..run.len() - 1])
        } else {
            None
        };
        let top = need.map(|need| {
            need.max(stem.unwrap_or(0) + 1)
                .max(head.unwrap_or(0) + 1)
                .max(both.unwrap_or(0) + 2)
        });
        let mut ends = HashSet::new();
        let mut stack = vec![(0usize, p, 0usize, 0usize, 0usize)];
        let mut seen = HashSet::new();
        while let Some(state) = stack.pop() {
            if !seen.insert(state) {
                continue;
            }
            let (i, q, k, last, first) = state;
            if i == run.len() {
                if !strict
                    || Some(k) == need
                    || (stem.is_some_and(|s| last == 1 && k == s + 1))
                    || (head.is_some_and(|h| first == 1 && k == h + 1))
                    || (both.is_some_and(|b| first == 1 && last == 1 && k == b + 2))
                {
                    ends.insert(q);
                }
                continue;
            }
            // a lone kanji before its inflection (安く, 高すぎる) is no name: no name reading there
            let prev = if i > 0 { Some(run[i - 1]) } else { None };
            for (n, rs) in d.pieces(run, i, prev, self.names, !before_kana) {
                let k2 = k + if strict {
                    Dictionary::cost(&run[i..i + n])
                } else {
                    0
                };
                if top.is_some_and(|t| k2 > t) {
                    continue;
                }
                for r in &rs {
                    if starts_with_at(self.out, r, q) {
                        stack.push((i + n, q + r.len(), k2, n, if first > 0 { first } else { n }));
                    }
                }
            }
        }
        ends
    }

    fn go(&mut self, t: usize, p: usize) -> bool {
        if let Some(&v) = self.memo.get(&(t, p)) {
            return v;
        }
        let v = self.go1(t, p);
        self.memo.insert((t, p), v);
        v
    }

    fn go1(&mut self, t: usize, p: usize) -> bool {
        let l = self.out.len();
        if t == self.toks.len() {
            return p == l;
        }
        match self.toks[t].clone() {
            Tok::Kana(v) => {
                if p < l {
                    let c = self.out[p];
                    let ok: Vec<char> = if v == 'ー' {
                        match p.checked_sub(1).map(|q| crate::text::vowel(self.out[q])) {
                            Some(Some(pv)) => vec![
                                'ー',
                                pv,
                                match pv {
                                    'オ' => 'ウ',
                                    'エ' => 'イ',
                                    x => x,
                                },
                            ],
                            Some(None) => vec!['ー'],
                            None => vec![],
                        }
                    } else {
                        match v {
                            'ハ' => vec!['ハ', 'ワ'],
                            'ヘ' => vec!['ヘ', 'エ'],
                            'ヶ' => vec!['カ', 'コ', 'ガ', 'ケ'],
                            v => vec![v],
                        }
                    };
                    let long = c == 'ー'
                        && p > 0
                        && crate::text::vowel(self.out[p - 1]) == crate::text::vowel(v);
                    if (ok.contains(&c) || long) && self.go(t + 1, p + 1) {
                        return true;
                    }
                }
                // a small kana or ー that the reading leaves out
                (v == 'ー' || v == 'ッ') && self.go(t + 1, p)
            }
            Tok::Name(n) => (p + 1..=l.min(p + NAME_KANA * n)).any(|q| self.go(t + 1, q)),
            Tok::Any(v) => (p..=l.min(p + 4 * v.len() + 6)).any(|q| self.go(t + 1, q)),
            Tok::Kanji(run) => {
                // kana that can inflect the last kanji (見た, 代わり), not a particle after a noun (水分を)
                let before_kana =
                    matches!(self.toks.get(t + 1), Some(Tok::Kana(k)) if !NOUN_NEXT.contains(*k));
                // the counter after a number (3日間, 三ヶ月間), whose first kanji may stand alone
                let after_number = t > 0
                    && match &self.toks[t - 1] {
                        Tok::Kana('ヶ') => true,
                        Tok::Any(x) => x.last().is_some_and(|c| is_digit(*c)),
                        _ => false,
                    };
                let ends = self.run_ends(&run, p, before_kana, after_number);
                ends.into_iter().any(|q| self.go(t + 1, q))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variants_voice_the_start_and_double_the_join() {
        let v = variants(&chars("リョクカ"));
        assert!(v.contains(&chars("リョッカ")));
        assert!(!v.contains(&chars("ジュウ")));
        assert!(variants(&chars("カミ")).contains(&chars("ガミ")));
        assert!(variants(&chars("ジュウ")).contains(&chars("ジッ")));
    }

    #[test]
    fn align_gives_the_readings_of_the_runs() {
        assert_eq!(
            align("食べ物", "たべもの"),
            Some(vec![
                ("食".into(), chars("タ")),
                ("物".into(), chars("モノ"))
            ])
        );
        assert_eq!(align("食べる", "のむ"), None);
    }
}
