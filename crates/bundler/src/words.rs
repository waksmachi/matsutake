//! The words of a sentence, from Sudachi's parse (mode C) and a reading of the sentence.
//!
//! A piece is 1 word of the parse, or neighbouring words whose text is a JMdict written form with
//! kanji (二十 + 日 = 二十日). A piece takes any reading that Sudachi or JMdict lists for it; an
//! inflected word takes the readings of its dictionary form, inflected the way Sudachi inflects it
//! (燃やし: もやす -> モヤシ). Names, numbers, counters, unknown words, and a single kanji that
//! Sudachi cut from a longer run of kanji may also be read kanji by kanji, with KANJIDIC2 and
//! nanori. Where no cut spells the reading otherwise, a proper name that a model marked is a piece
//! with any reading.
//!
//! [`Lexicon::passes`] checks a reading: some cut of the sentence into pieces must spell it, with
//! any merge allowed. [`Lexicon::cut`] gives the words of a reading: the cut with the fewest
//! pieces, where a merge takes in no particle or auxiliary (彼の stays 彼 + の, 変わった stays
//! 変わっ + た) and makes no JMdict expression (良くなる stays 良く + なる), unless only such a
//! merge spells the reading.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use rusqlite::Connection;
use sudachi::analysis::Mode;

use crate::Error;
use crate::dictcheck::{Dictionary, NAME_KANA, Reading, Readings, variants};
use crate::sudachi::{Sudachi, Word};
use crate::text::{
    Text, chars, is_kana, is_kanji, is_punct, nfkc, r, reading_chars, starts_with_at,
};

const MERGE: usize = 6;
/// What a proper name of any reading counts as in a cut: more than any number of pieces.
const UNREAD_NAME: usize = 1000;
const GRAMMAR: [&str; 2] = ["助詞", "助動詞"];

pub fn e_to_u(c: char) -> Option<char> {
    let (a, b) = ("えけげせぜてでねべぺめれ", "うくぐすずつづぬぶぷむる");
    a.chars()
        .position(|x| x == c)
        .and_then(|i| b.chars().nth(i))
}

fn rc(s: &str) -> Reading {
    chars(&r(s))
}

/// は as ワ and へ as エ, where the text has them.
pub fn particles(surface: &str, readings: Readings) -> Readings {
    let mut out = readings;
    for (x, k, v) in [('は', 'ハ', 'ワ'), ('へ', 'ヘ', 'エ')] {
        if surface.contains(x) {
            let more: Vec<Reading> = out
                .iter()
                .map(|r| r.iter().map(|&c| if c == k { v } else { c }).collect())
                .collect();
            out.extend(more);
        }
    }
    out
}

/// r, a reading of a dictionary form, inflected as lemma (its reading) inflects to form.
pub fn inflect(r: &[char], lemma: &[char], form: &[char]) -> Option<Reading> {
    let mut p = 0;
    while p < lemma.len().min(form.len()) && lemma[p] == form[p] {
        p += 1;
    }
    let (x, y) = (&lemma[p..], &form[p..]);
    r.ends_with(x)
        .then(|| [&r[..r.len() - x.len()], y].concat())
}

/// Words i..j of the parse, their text, the reading they take (as [`r`] spells it, and raw), and
/// the characters of the sentence they cover.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub i: usize,
    pub j: usize,
    pub text: String,
    pub reading: Reading,
    pub raw: String,
    pub by_char: bool,
    pub start: usize,
    pub end: usize,
}

/// The words i..j of a parse, which a proper name lies in, and how many characters they have.
struct NameWords {
    i: usize,
    j: usize,
    length: usize,
}

/// The words that each proper name, as (start, end), lies in.
fn name_words(t: &Text, ms: &[Word], names: &[(usize, usize)]) -> Vec<NameWords> {
    names
        .iter()
        .filter_map(|&(s, e)| {
            let inside = |m: &Word| {
                let (b, f) = t.span(m.begin, m.end);
                b < e && s < f
            };
            let i = ms.iter().position(inside)?;
            let j = ms.iter().rposition(inside)? + 1;
            Some(NameWords {
                i,
                j,
                length: ms[j - 1].end - ms[i].begin,
            })
        })
        .collect()
}

struct PieceOption {
    i: usize,
    j: usize,
    readings: Readings,
    by_char: bool,
    grammar: bool,
}

/// What the cut reads from content.db: the JMdict written forms with kanji, and those all of whose
/// entries are expressions.
pub struct LexiconData {
    jm: HashMap<String, Readings>,
    expressions: HashSet<String>,
}

impl LexiconData {
    pub fn load(con: &Connection) -> Result<LexiconData, Error> {
        let mut jm: HashMap<String, Readings> = HashMap::new();
        let mut stmt = con.prepare(
            "select w.text, r.text from written_form w join reading r on r.word_id = w.word_id",
        )?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let (text, rd): (String, String) = (row.get(0)?, row.get(1)?);
            if text.chars().any(is_kanji) {
                jm.entry(nfkc(&text)).or_default().insert(rc(&rd));
            }
        }
        let mut exp = HashSet::new();
        let mut stmt = con.prepare(
            "select distinct s.word_id from sense s join sense_tag st on st.sense_id = s.id
             join tag t on t.id = st.tag_id where t.name = 'exp'",
        )?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            exp.insert(row.get::<_, i64>(0)?);
        }
        let mut forms: HashMap<String, HashSet<i64>> = HashMap::new();
        let mut stmt = con.prepare("select word_id, text from written_form")?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            forms
                .entry(nfkc(&row.get::<_, String>(1)?))
                .or_default()
                .insert(row.get(0)?);
        }
        let expressions = forms
            .into_iter()
            .filter(|(_, ws)| ws.is_subset(&exp))
            .map(|(t, _)| t)
            .collect();
        Ok(LexiconData { jm, expressions })
    }
}

/// The cut, with a tokenizer of its own: 1 for each thread.
pub struct Lexicon {
    pub kd: Arc<Dictionary>,
    pub sd: Sudachi,
    data: Arc<LexiconData>,
    lemma_cache: HashMap<(String, String, Reading), Option<Reading>>,
}

type Lemma = (String, Reading, Reading);
/// The fewest pieces of a cut to each (word, place in the reading), and the step that got there:
/// (word, place, read character by character).
type Best = HashMap<(usize, usize), (usize, Option<(usize, usize, bool)>)>;
/// As [`Best`], with the text of each step: None for punctuation, empty for digits or Latin.
type FineBest = HashMap<(usize, usize), (usize, Option<(usize, usize, Option<String>)>)>;
/// The sentence of a cut, the words of its parse, and its pieces.
pub type Cut = (Text, Vec<Word>, Vec<Piece>);

impl Lexicon {
    pub fn new(kd: Arc<Dictionary>, sd: Sudachi, data: Arc<LexiconData>) -> Lexicon {
        Lexicon {
            kd,
            sd,
            data,
            lemma_cache: HashMap::new(),
        }
    }

    pub fn jm(&self, text: &str) -> Option<&Readings> {
        self.data.jm.get(text)
    }

    /// The words of the parse (mode C) of a Text, punctuation left out.
    pub fn parse(&mut self, text: &Text) -> Result<Vec<Word>, Error> {
        Ok(self
            .sd
            .parse(&text.norm_string())?
            .into_iter()
            .filter(|m| !m.surface.chars().all(is_punct))
            .collect())
    }

    pub fn lookup(&self, surface: &str) -> Vec<Word> {
        self.sd.lookup(surface).unwrap_or_default()
    }

    /// Sudachi's reading of a dictionary form: the one closest to the inflected reading.
    fn lemma_reading(&mut self, dform: &str, pos0: &str, form: &[char]) -> Option<Reading> {
        let key = (dform.to_owned(), pos0.to_owned(), form.to_vec());
        if let Some(v) = self.lemma_cache.get(&key) {
            return v.clone();
        }
        let mut best: Option<(usize, Reading)> = None;
        for m in self.lookup(dform) {
            if m.pos[0] != pos0 {
                continue;
            }
            let rd = rc(&m.reading);
            let common = rd.iter().zip(form).take_while(|(a, b)| a == b).count();
            if best.as_ref().is_none_or(|(c, _)| common > *c) {
                best = Some((common, rd));
            }
        }
        let v = best.map(|(_, r)| r);
        self.lemma_cache.insert(key, v.clone());
        v
    }

    /// (dictionary form, lemma reading, inflected reading) of each Sudachi entry of the text of m
    /// that inflects, and of m itself.
    fn dictionary_forms(&mut self, m: &Word) -> HashSet<Lemma> {
        let mut out = HashSet::new();
        let mut all = vec![m.clone()];
        all.extend(self.lookup(&m.surface));
        for x in all {
            let (df, form) = (x.dictionary_form.clone(), rc(&x.reading));
            if df == x.surface || form.is_empty() {
                continue;
            }
            if let Some(lem) = self.lemma_reading(&df, &x.pos[0], &form) {
                out.insert((df, lem, form));
            }
        }
        out
    }

    /// (dictionary form, lemma reading, inflected reading) for mapping a word read `reading` to
    /// its entry: the parsed word's own, if it inflects to that reading; else those of the other
    /// Sudachi entries of its text that do, modern before classical (良い is not 良し).
    pub fn lemmas(&mut self, m: &Word, reading: &[char]) -> HashSet<Lemma> {
        let own: HashSet<Lemma> = self
            .forms_of(m)
            .into_iter()
            .filter(|x| x.2 == reading)
            .collect();
        if !own.is_empty() || (m.dictionary_form == m.surface && rc(&m.reading) == reading) {
            return own;
        }
        let (mut out, mut classical) = (HashSet::new(), HashSet::new());
        for x in self.lookup(&m.surface) {
            let (df, form) = (x.dictionary_form.clone(), rc(&x.reading));
            if df == x.surface || form != reading {
                continue;
            }
            if let Some(lem) = self.lemma_reading(&df, &x.pos[0], &form) {
                if x.pos[4].starts_with("文語") {
                    &mut classical
                } else {
                    &mut out
                }
                .insert((df, lem, form));
            }
        }
        if out.is_empty() { classical } else { out }
    }

    fn forms_of(&mut self, m: &Word) -> Vec<Lemma> {
        let (df, form) = (m.dictionary_form.clone(), rc(&m.reading));
        if df == m.surface || form.is_empty() {
            return Vec::new();
        }
        match self.lemma_reading(&df, &m.pos[0], &form) {
            Some(lem) => vec![(df, lem, form)],
            None => Vec::new(),
        }
    }

    /// Readings of JMdict entries for prefix + the dictionary form of m, inflected as m. A
    /// potential verb (隠せる) takes the readings of its verb (隠す).
    pub fn inflected_jm(&mut self, prefix: &str, m: &Word) -> Readings {
        let mut out = HashSet::new();
        for (df, lem, form) in self.dictionary_forms(m) {
            let full = format!("{prefix}{df}");
            for r in self.data.jm.get(&full).into_iter().flatten() {
                if let Some(x) = inflect(r, &lem, &form) {
                    out.insert(x);
                }
            }
            let d = chars(&df);
            if d.len() >= 2
                && d[d.len() - 1] == 'る'
                && let Some(u) = e_to_u(d[d.len() - 2])
            {
                let base: String =
                    format!("{prefix}{}{u}", d[..d.len() - 2].iter().collect::<String>());
                let ku = crate::text::kata_char(u);
                for r in self.data.jm.get(&base).into_iter().flatten() {
                    if r.last() == Some(&ku) {
                        let mut x = r[..r.len() - 1].to_vec();
                        x.push(crate::text::kata_char(d[d.len() - 2]));
                        x.push('ル');
                        if let Some(x) = inflect(&x, &lem, &form) {
                            out.insert(x);
                        }
                    }
                }
            }
        }
        out
    }

    pub fn word_readings(&mut self, m: &Word) -> Readings {
        let sf = &m.surface;
        let mut rs: Readings = self
            .lookup(sf)
            .iter()
            .filter(|x| !x.reading.is_empty())
            .map(|x| rc(&x.reading))
            .collect();
        rs.insert(rc(&m.reading));
        if let Some(x) = self.data.jm.get(sf) {
            rs.extend(x.iter().cloned());
        }
        rs.extend(self.inflected_jm("", m));
        if let Some(last) = sf.chars().last()
            && (last == 'は' || last == 'へ')
            && (m.pos[0] == "助詞" || m.pos[0] == "感動詞")
        {
            let v = if last == 'は' { 'ワ' } else { 'エ' };
            let more: Vec<Reading> = rs
                .iter()
                .map(|r| {
                    let mut x = r[..r.len().saturating_sub(1)].to_vec();
                    x.push(v);
                    x
                })
                .collect();
            rs.extend(more);
        }
        rs.retain(|r| !r.is_empty());
        rs
    }

    /// Names, numbers, counters and unknown words may be read kanji by kanji.
    pub fn relaxed(m: &Word) -> bool {
        m.oov
            || m.pos[1] == "固有名詞"
            || m.pos[1] == "数詞"
            || m.pos[2] == "助数詞"
            || m.pos[3] == "助数詞"
    }

    fn pieces(&mut self, ms: &[Word]) -> Vec<PieceOption> {
        let mut out = Vec::new();
        let kanji_word: Vec<bool> = ms.iter().map(|m| m.surface.chars().any(is_kanji)).collect();
        for (i, m) in ms.iter().enumerate() {
            let mut rs = self.word_readings(m);
            let sf = &m.surface;
            let sfc = chars(sf);
            let mut by_char = Self::relaxed(m) || !rs.iter().any(|r| *r != sfc);
            if Self::relaxed(m)
                && let Some(x) = self.kd.name.get(sf)
            {
                rs.extend(x.iter().cloned());
            }
            if sfc.len() == 1
                && is_kanji(sfc[0])
                && ((i > 0 && kanji_word[i - 1]) || (i + 1 < ms.len() && kanji_word[i + 1]))
            {
                by_char = true; // 縦 + 桟, 海蝕 + 崖: a compound Sudachi lacks
            }
            out.push(PieceOption {
                i,
                j: i + 1,
                readings: rs,
                by_char,
                grammar: false,
            });
            for j in (i + 2)..=ms.len().min(i + MERGE) {
                let text: String = ms[i..j].iter().map(|x| x.surface.as_str()).collect();
                if text.chars().count() > 16 {
                    break;
                }
                let mut rs: Readings = self.data.jm.get(&text).cloned().unwrap_or_default();
                let prefix: String = ms[i..j - 1].iter().map(|x| x.surface.as_str()).collect();
                rs.extend(self.inflected_jm(&prefix, &ms[j - 1]));
                if !rs.is_empty() {
                    let df = format!("{prefix}{}", ms[j - 1].dictionary_form);
                    let grammar = ms[i..j]
                        .iter()
                        .any(|x| GRAMMAR.contains(&x.pos[0].as_str()))
                        || self.data.expressions.contains(&text)
                        || self.data.expressions.contains(&df);
                    out.push(PieceOption {
                        i,
                        j,
                        readings: particles(&text, rs),
                        by_char: false,
                        grammar,
                    });
                }
            }
        }
        out
    }

    /// Ends in out of surface read char by char from p.
    fn char_ends(&self, surface: &str, out: &[char], p: usize) -> HashSet<usize> {
        let big_p = out.len();
        let mut ends = HashSet::from([p]);
        for c in surface.chars() {
            let mut next = HashSet::new();
            for &q in &ends {
                let rs: Readings = if is_kanji(c) {
                    let mut rs: Readings = self.kd.char.get(&c).cloned().unwrap_or_default();
                    rs.extend(
                        self.kd
                            .name
                            .get(&c.to_string())
                            .cloned()
                            .unwrap_or_default(),
                    );
                    rs.extend(
                        self.lookup(&c.to_string())
                            .iter()
                            .filter(|x| !x.reading.is_empty())
                            .map(|x| rc(&x.reading)),
                    );
                    rs
                } else if c == 'ヶ' || c == 'ヵ' {
                    "カコガケ".chars().map(|c| vec![c]).collect()
                } else if is_kana(c) {
                    HashSet::from([rc(&c.to_string())])
                } else {
                    // digits, Latin: a few kana each
                    next.extend(q..=big_p.min(q + 6));
                    continue;
                };
                next.extend(
                    rs.iter()
                        .filter(|r| starts_with_at(out, r, q))
                        .map(|r| q + r.len()),
                );
                if "ーッっ".contains(c) {
                    next.insert(q);
                }
            }
            ends = next;
        }
        ends
    }

    /// The fewest pieces that spell out: {(i, p): (pieces, back)}.
    fn search(
        &mut self,
        ms: &[Word],
        out: &[char],
        allow_grammar: bool,
        names: &[NameWords],
    ) -> Best {
        let n = ms.len();
        let mut by_start: Vec<Vec<PieceOption>> = (0..n).map(|_| Vec::new()).collect();
        for x in self.pieces(ms) {
            if allow_grammar || !x.grammar {
                by_start[x.i].push(x);
            }
        }
        let mut best: Best = HashMap::new();
        best.insert((0, 0), (0, None));
        for i in 0..n {
            let mut ps: Vec<usize> = best
                .keys()
                .filter(|(a, _)| *a == i)
                .map(|(_, q)| *q)
                .collect();
            ps.sort();
            for p in ps {
                let k = best[&(i, p)].0;
                for x in &by_start[i] {
                    let sf: String = ms[i..x.j].iter().map(|w| w.surface.as_str()).collect();
                    let mut ends: BTreeMap<usize, bool> = BTreeMap::new();
                    for r in &x.readings {
                        if starts_with_at(out, r, p) {
                            ends.insert(p + r.len(), false);
                        }
                    }
                    if x.by_char {
                        for q in self.char_ends(&sf, out, p) {
                            ends.entry(q).or_insert(true);
                        }
                    }
                    for (q, bc) in ends {
                        if best.get(&(x.j, q)).is_none_or(|b| k + 1 < b.0) {
                            best.insert((x.j, q), (k + 1, Some((i, p, bc))));
                        }
                    }
                }
                for name in names.iter().filter(|name| name.i == i) {
                    let k = k + UNREAD_NAME;
                    for q in p + 1..=out.len().min(p + NAME_KANA * name.length) {
                        if best.get(&(name.j, q)).is_none_or(|b| k < b.0) {
                            best.insert((name.j, q), (k, Some((i, p, true))));
                        }
                    }
                }
            }
        }
        best
    }

    /// None if some cut of the sentence with the proper names `names`, as (start, end), spells the
    /// reading, any merge allowed, else why not.
    pub fn passes(
        &mut self,
        sentence: &str,
        names: &[(usize, usize)],
        reading: &str,
    ) -> Result<Option<&'static str>, Error> {
        let (out, _) = reading_chars(reading);
        if out.is_empty() {
            return Ok(Some("empty"));
        }
        let t = Text::new(sentence);
        let ms = self.parse(&t)?;
        let names = name_words(&t, &ms, names);
        let end = (ms.len(), out.len());
        let passes = self.search(&ms, &out, true, &[]).contains_key(&end)
            || !names.is_empty() && self.search(&ms, &out, true, &names).contains_key(&end);
        Ok((!passes).then_some("does not align"))
    }

    /// (Text, words of the parse, pieces) of the reading of the sentence with the proper names
    /// `names`, as (start, end), or None if no cut spells it.
    pub fn cut(
        &mut self,
        sentence: &str,
        names: &[(usize, usize)],
        reading: &str,
    ) -> Result<Option<Cut>, Error> {
        let t = Text::new(sentence);
        let (out, raw) = reading_chars(reading);
        let ms = self.parse(&t)?;
        let (n, big_p) = (ms.len(), out.len());
        let names = name_words(&t, &ms, names);
        let mut found = None;
        for (allow_grammar, names) in [
            (false, &[][..]),
            (true, &[]),
            (false, &names),
            (true, &names),
        ] {
            let best = self.search(&ms, &out, allow_grammar, names);
            if best.contains_key(&(n, big_p)) {
                found = Some(best);
                break;
            }
        }
        let Some(best) = found else {
            return Ok(self.fine_cut(t, &out, &raw, &ms));
        };
        let mut pieces = Vec::new();
        let mut key = (n, big_p);
        while let Some((i, p, bc)) = best[&key].1 {
            let (j, q) = key;
            let (start, end) = t.span(ms[i].begin, ms[j - 1].end);
            pieces.push(Piece {
                i,
                j,
                text: ms[i..j].iter().map(|x| x.surface.as_str()).collect(),
                reading: out[p..q].to_vec(),
                raw: raw[p..q].iter().collect(),
                by_char: bc,
                start,
                end,
            });
            key = (i, p);
        }
        pieces.reverse();
        Ok(Some((t, ms, pieces)))
    }

    /// The cut of a reading that Sudachi's parse cannot spell (木の間 is コノマ to Sudachi,
    /// キノアイダ to the reader). A piece is whole words of the parse, or lies inside 1 word: any
    /// word of Sudachi or JMdict there, a kanji by its KANJIDIC2 readings, a word after a kanji with
    /// rendaku. The fewest pieces win; a piece inside a word is a word of the Sudachi entry that fits
    /// it best. None if even so no cut spells it.
    fn fine_cut(&mut self, t: Text, out: &[char], raw: &[char], ms: &[Word]) -> Option<Cut> {
        let s = t.norm.clone();
        let (n, big_p) = (s.len(), out.len());
        let mut word_at = HashMap::new();
        let mut starts = HashMap::new();
        let mut ends_at = HashMap::new();
        for (k, m) in ms.iter().enumerate() {
            for c in m.begin..m.end {
                word_at.insert(c, k);
            }
            starts.insert(m.begin, k);
            ends_at.insert(m.end, k);
        }
        let mut best: FineBest = HashMap::new();
        best.insert((0, 0), (0, None));
        for i in 0..n {
            let mut ps: Vec<usize> = best
                .keys()
                .filter(|(a, _)| *a == i)
                .map(|(_, q)| *q)
                .collect();
            ps.sort();
            for p in ps {
                let k = best[&(i, p)].0;
                if is_punct(s[i]) {
                    if best.get(&(i + 1, p)).is_none_or(|b| k < b.0) {
                        best.insert((i + 1, p), (k, Some((i, p, None))));
                    }
                    continue;
                }
                for j in (i + 1)..=n.min(i + 16) {
                    let span: String = s[i..j].iter().collect();
                    if s[i..j].iter().any(|c| is_punct(*c)) {
                        break;
                    }
                    let whole = starts.contains_key(&i) && ends_at.contains_key(&j);
                    if !whole && word_at.get(&i) != word_at.get(&(j - 1)) {
                        continue;
                    }
                    let mut entries = self.lookup(&span);
                    if whole && starts[&i] == ends_at[&j] {
                        entries.push(ms[starts[&i]].clone());
                    }
                    let mut rs: Readings = entries
                        .iter()
                        .filter(|x| !x.reading.is_empty())
                        .map(|x| rc(&x.reading))
                        .collect();
                    rs.extend(self.data.jm.get(&span).cloned().unwrap_or_default());
                    for x in &entries {
                        rs.extend(self.inflected_jm("", x));
                    }
                    if j == i + 1 {
                        let c = s[i];
                        if is_kanji(c) {
                            rs.extend(self.kd.char.get(&c).cloned().unwrap_or_default());
                            rs.extend(
                                self.kd
                                    .name
                                    .get(&c.to_string())
                                    .cloned()
                                    .unwrap_or_default(),
                            );
                        } else if is_kana(c) {
                            rs.insert(rc(&c.to_string()));
                        }
                    }
                    if i > 0 && is_kanji(s[i - 1]) && is_kanji(s[i]) {
                        let more: Vec<Reading> = rs.iter().flat_map(|r| variants(r)).collect();
                        rs.extend(more);
                    }
                    let rs = particles(&span, rs);
                    let mut ends: HashSet<usize> = rs
                        .iter()
                        .filter(|r| !r.is_empty() && starts_with_at(out, r, p))
                        .map(|r| p + r.len())
                        .collect();
                    if j == i + 1 && !s[i..j].iter().any(|c| is_kana(*c) || is_kanji(*c)) {
                        let mut jj = i;
                        while jj < n && !(is_kana(s[jj]) || is_kanji(s[jj]) || is_punct(s[jj])) {
                            jj += 1;
                        }
                        for q in p..=big_p.min(p + 4 * (jj - i) + 6) {
                            if best.get(&(jj, q)).is_none_or(|b| k + 1 < b.0) {
                                best.insert((jj, q), (k + 1, Some((i, p, Some(String::new())))));
                            }
                        }
                    }
                    if j == i + 1 && "ーッっ".contains(s[i]) {
                        ends.insert(p);
                    }
                    for q in ends {
                        if best.get(&(j, q)).is_none_or(|b| k + 1 < b.0) {
                            best.insert((j, q), (k + 1, Some((i, p, Some(span.clone())))));
                        }
                    }
                }
            }
        }
        if !best.contains_key(&(n, big_p)) {
            return None;
        }
        let mut found = Vec::new();
        let mut key = (n, big_p);
        while let Some((i, p, span)) = best[&key].1.clone() {
            let (j, q) = key;
            if span.is_some() {
                found.push((i, j, p, q));
            }
            key = (i, p);
        }
        let mut stubs = Vec::new();
        let mut pieces = Vec::new();
        for (k, (i, j, p, q)) in found.into_iter().rev().enumerate() {
            let span: String = s[i..j].iter().collect();
            let reading: Reading = out[p..q].to_vec();
            let fit =
                if starts.contains_key(&i) && ends_at.contains_key(&j) && starts[&i] == ends_at[&j]
                {
                    stubs.push(ms[starts[&i]].clone()); // a word of the parse, as it is
                    true
                } else {
                    let entries = self.lookup(&span);
                    let fits: Vec<&Word> = entries
                        .iter()
                        .filter(|x| rc(&x.reading) == reading)
                        .collect();
                    let entry = fits.first().copied().or(entries.first());
                    let rd: String = reading.iter().collect();
                    stubs.push(match entry {
                        Some(e) => Word {
                            surface: span.clone(),
                            begin: i,
                            end: j,
                            oov: false,
                            split_a: Vec::new(),
                            split_b: Vec::new(),
                            ..e.clone()
                        },
                        None => Word::unknown(&span, &rd, i, j),
                    });
                    !fits.is_empty()
                };
            let (start, end) = t.span(i, j);
            pieces.push(Piece {
                i: k,
                j: k + 1,
                text: span,
                reading,
                raw: raw[p..q].iter().collect(),
                by_char: !fit,
                start,
                end,
            });
        }
        Some((t, stubs, pieces))
    }

    /// The parts of a word (Sudachi's modes B, then A) that spell its reading: [(word, reading)],
    /// or none if it has no parts or they do not spell it.
    pub fn split(&mut self, m: &Word, reading: &[char]) -> Vec<(Word, Reading)> {
        for mode in [Mode::B, Mode::A] {
            let parts = m.split(mode).to_vec();
            if parts.len() < 2 {
                continue;
            }
            let mut ends: BTreeMap<usize, Vec<(Word, Reading)>> = BTreeMap::from([(0, Vec::new())]);
            for x in parts {
                let mut next: BTreeMap<usize, Vec<(Word, Reading)>> = BTreeMap::new();
                let mut rs = self.word_readings(&x);
                let more: Vec<Reading> = rs.iter().flat_map(|r| variants(r)).collect();
                rs.extend(more);
                let mut rs: Vec<Reading> = rs.into_iter().collect();
                rs.sort();
                for (p, path) in &ends {
                    for r in &rs {
                        if starts_with_at(reading, r, *p) && !next.contains_key(&(p + r.len())) {
                            let mut path = path.clone();
                            path.push((x.clone(), r.clone()));
                            next.insert(p + r.len(), path);
                        }
                    }
                }
                ends = next;
            }
            if let Some(path) = ends.remove(&reading.len()) {
                return path;
            }
        }
        Vec::new()
    }
}
