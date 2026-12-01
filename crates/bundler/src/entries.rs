//! The JMdict entry of each piece of a cut.
//!
//! A piece with kanji names the entries with its text (or the dictionary form of its last word) as
//! a written form, and its reading as a reading of that form. Forms that JMdict marks rare,
//! irregular, out-dated or search-only count only when no other form fits. Of a noun and the verb
//! it comes from (引っ越し), Sudachi's part of speech chooses, and the parts of speech of JMdict must
//! fit Sudachi's.
//!
//! Some written forms and readings belong to 2 or more entries even so; [`Entries`] sorts them by
//! what tells their entries apart:
//!
//!   name       all but 1 entry are names (楽天, Rakuten): the common word
//!   grammar    the entries share no part of speech (腰, noun or counter): Sudachi's part of
//!              speech and conjugation
//!   meaning    only the meaning tells them apart (妻, wife or gable): a model chooses
//!
//! Where JMdict leaves 2 or more entries, the entry that the people of the Tanaka Corpus chose for
//! the same word of the parse wins, if it is one of them (the index word table). A particle or an
//! auxiliary takes the entry of that table; an auxiliary that they did not link (ます, た) has no
//! link. Another piece in kana names its entry by Sudachi's normalized form (いる: 居る), else by its
//! reading, the most frequent in kana first. A word that no entry fits is cut into its parts
//! (Sudachi's modes B and A), and each part maps alone. Each compound noun also links its parts
//! with kanji, after itself (海外旅行: 海外, 旅行).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use rusqlite::Connection;

use crate::Error;
use crate::dictcheck::{Reading, variants};
use crate::sudachi::Word;
use crate::text::{Text, chars, is_kana, is_kanji, kata_char, nfkc, r};
use crate::words::{Lexicon, Piece, e_to_u, inflect, particles};

/// A particle or an auxiliary is a homograph where the people of the index chose another entry for
/// it this often: in this share of its links, and in this many links at least.
const DISPUTED_SHARE: f64 = 0.03;
const DISPUTED_LINKS: u32 = 10;
const BAD_FORM: [&str; 6] = ["sK", "rK", "iK", "oK", "ik", "io"];
const BAD_READING: [&str; 3] = ["sk", "ok", "ik"];
const NAMES: [&str; 20] = [
    "company",
    "organization",
    "person",
    "place",
    "product",
    "work",
    "given",
    "surname",
    "unclass",
    "ship",
    "serv",
    "group",
    "ev",
    "doc",
    "char",
    "fict",
    "leg",
    "myth",
    "dei",
    "obj",
];
const CONJ: [(&str, &str); 5] = [
    ("五段", "v5"),
    ("上一段", "v1"),
    ("下一段", "v1"),
    ("カ行変格", "vk"),
    ("サ行変格", "vs-"),
];
const NONE_RANK: u32 = 1_000_000_000;

fn fit(pos0: &str) -> &'static [&'static str] {
    match pos0 {
        "名詞" => &["n", "ctr", "num", "pn", "adj-no", "vs"],
        "代名詞" => &["pn", "n"],
        "動詞" => &["v"],
        "形容詞" => &["adj-i", "adj-ix"],
        "形状詞" => &["adj-na", "adj-t", "adj-no", "n"],
        "副詞" => &["adv"],
        "助詞" => &["prt", "conj"],
        "助動詞" => &["aux", "cop"],
        "接頭辞" => &["pref"],
        "接尾辞" => &["suf", "n-suf", "ctr"],
        "連体詞" => &["adj-pn"],
        "感動詞" => &["int"],
        "接続詞" => &["conj"],
        _ => &[],
    }
}

fn rc(s: &str) -> Reading {
    chars(&r(s))
}

/// How a link was found: "1 entry", "frequency" (several, the most frequent), "index" (as the
/// people of the Tanaka Corpus chose), "homograph" (a model chooses among candidates), "part" (a
/// part of a compound), "counter after digits", "auxiliary" (none), or for no entry: "name",
/// "none".
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub word_id: Option<u32>,
    pub how: &'static str,
    pub start: usize,
    pub end: usize,
    pub text: String,
    pub reading: Option<String>,
    pub candidates: Option<Vec<u32>>,
}

/// The kind of a form and reading of 2 or more entries.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Name,
    Grammar,
    Meaning,
}

type Marked = BTreeMap<u32, bool>;
type IndexKey = (String, String, String, String);

pub struct Entries {
    by_reading: HashMap<Reading, BTreeSet<u32>>,
    katakana: HashMap<String, BTreeSet<u32>>,
    /// (written form, reading) -> {entry: whether the form or the reading is marked}
    form: HashMap<(String, Reading), Marked>,
    /// The readings of each written form in `form`, in the order they came.
    form_readings: HashMap<String, Vec<Reading>>,
    has_form: HashSet<u32>,
    pub pos: HashMap<u32, BTreeSet<String>>,
    uk: HashSet<u32>,
    name: HashSet<u32>,
    rank: HashMap<u32, u32>,
    kana_rank: HashMap<u32, HashMap<Reading, u32>>,
    homographs: HashMap<(String, Reading), Kind>,
    index: HashMap<IndexKey, (u32, f64)>,
    disputed: HashMap<IndexKey, Vec<u32>>,
}

/// The entries other than the index's choice that people chose often enough to make the word a
/// homograph: top links to the index's choice, others {entry: links} to the rest.
fn disputed(top: u32, others: &BTreeMap<u32, u32>) -> Vec<u32> {
    let total = (top + others.values().sum::<u32>()) as f64;
    others
        .iter()
        .filter(|(_, n)| **n >= DISPUTED_LINKS && **n as f64 / total >= DISPUTED_SHARE)
        .map(|(w, _)| *w)
        .collect()
}

/// The verb of a potential form in hiragana (隠せる: 隠す), or none.
fn potential_verb(df: &str) -> Option<String> {
    let d = chars(df);
    if d.len() >= 2 && d[d.len() - 1] == 'る' {
        e_to_u(d[d.len() - 2]).map(|u| d[..d.len() - 2].iter().collect::<String>() + &u.to_string())
    } else {
        None
    }
}

impl Entries {
    /// The entries of content.db, with the index word table (the lines of index_words.tsv).
    pub fn load(con: &Connection, index_words: &str) -> Result<Entries, Error> {
        let ids = |sql: &str, params: &[&str]| -> Result<HashSet<i64>, Error> {
            let mut stmt = con.prepare(sql)?;
            let rows = stmt.query_map(rusqlite::params_from_iter(params.iter()), |r| {
                r.get::<_, i64>(0)
            })?;
            Ok(rows.collect::<Result<_, _>>()?)
        };
        let bad_f = ids(
            "select wt.written_form_id from written_form_tag wt join tag t on t.id = wt.tag_id
             where t.name in (?, ?, ?, ?, ?, ?)",
            &BAD_FORM,
        )?;
        let bad_r = ids(
            "select rt.reading_id from reading_tag rt join tag t on t.id = rt.tag_id
             where t.category = 're_inf' and t.name in (?, ?, ?)",
            &BAD_READING,
        )?;
        let mut restr: HashMap<i64, HashSet<i64>> = HashMap::new();
        for row in con
            .prepare("select reading_id, written_form_id from reading_restriction")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        {
            let (r, f): (i64, i64) = row?;
            restr.entry(r).or_default().insert(f);
        }
        let mut readings: HashMap<u32, Vec<(i64, Reading, bool, bool)>> = HashMap::new();
        let mut by_reading: HashMap<Reading, BTreeSet<u32>> = HashMap::new();
        let mut katakana: HashMap<String, BTreeSet<u32>> = HashMap::new();
        for row in con
            .prepare("select id, word_id, text, no_kanji from reading")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        {
            let (rid, wid, text, nk): (i64, u32, String, i64) = row?;
            readings
                .entry(wid)
                .or_default()
                .push((rid, rc(&text), nk != 0, bad_r.contains(&rid)));
            by_reading.entry(rc(&text)).or_default().insert(wid);
            if text
                .chars()
                .all(|c| ('ァ'..='ヺ').contains(&c) || c == 'ー')
            {
                katakana.entry(text).or_default().insert(wid);
            }
        }
        let mut form: HashMap<(String, Reading), Marked> = HashMap::new();
        let mut form_readings: HashMap<String, Vec<Reading>> = HashMap::new();
        let mut has_form = HashSet::new();
        for row in con
            .prepare("select id, word_id, text from written_form")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        {
            let (fid, wid, text): (i64, u32, String) = row?;
            has_form.insert(wid);
            let t = nfkc(&text);
            for (rid, rd, nk, bad) in readings.get(&wid).into_iter().flatten() {
                if *nk
                    || restr
                        .get(rid)
                        .is_some_and(|s| !s.is_empty() && !s.contains(&fid))
                {
                    continue;
                }
                let marked = bad_f.contains(&fid) || *bad;
                let key = (t.clone(), rd.clone());
                let entry = form.entry(key).or_insert_with(|| {
                    form_readings.entry(t.clone()).or_default().push(rd.clone());
                    BTreeMap::new()
                });
                let v = entry.get(&wid).map_or(marked, |prev| *prev && marked);
                entry.insert(wid, v);
            }
        }
        let mut pos: HashMap<u32, BTreeSet<String>> = HashMap::new();
        let mut tags: HashMap<u32, BTreeMap<i64, HashSet<(String, String)>>> = HashMap::new();
        for row in con
            .prepare("select s.word_id, s.id, t.category, t.name from sense s join sense_tag st on st.sense_id = s.id join tag t on t.id = st.tag_id")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        {
            let (wid, sid, cat, name): (u32, i64, String, String) = row?;
            if cat == "pos" && name != "vt" && name != "vi" {
                pos.entry(wid).or_default().insert(name.clone());
            }
            tags.entry(wid).or_default().entry(sid).or_default().insert((cat, name));
        }
        let uk = tags
            .iter()
            .filter(|(_, ss)| {
                ss.values()
                    .any(|t| t.contains(&("misc".to_owned(), "uk".to_owned())))
            })
            .map(|(w, _)| *w)
            .collect();
        let name = tags
            .iter()
            .filter(|(_, ss)| {
                !ss.is_empty()
                    && ss.values().all(|t| {
                        t.iter()
                            .any(|(c, n)| c == "misc" && NAMES.contains(&n.as_str()))
                    })
            })
            .map(|(w, _)| *w)
            .collect();
        let mut rank: HashMap<u32, u32> = HashMap::new();
        for row in con
            .prepare("select w.word_id, min(f.rank) from written_form w join written_form_frequency f on f.written_form_id = w.id group by w.word_id")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        {
            let (w, k): (u32, u32) = row?;
            rank.insert(w, k);
        }
        let mut kana_rank: HashMap<u32, HashMap<Reading, u32>> = HashMap::new();
        for row in con
            .prepare("select r.word_id, r.text, f.rank from reading r join reading_frequency f on f.reading_id = r.id")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        {
            let (w, text, k): (u32, String, u32) = row?;
            kana_rank.entry(w).or_default().insert(rc(&text), k);
            let e = rank.entry(w).or_insert(k);
            *e = (*e).min(k);
        }
        let mut index = HashMap::new();
        let mut disputes = HashMap::new();
        for line in index_words.lines() {
            if line.starts_with('#') || line.trim().is_empty() {
                continue;
            }
            let f: Vec<&str> = line.split('\t').collect();
            if f.len() < 9 {
                return Err(Error::Data(format!("index word table: {line}")));
            }
            let key: IndexKey = (f[0].into(), f[1].into(), f[2].into(), f[3].into());
            let (w, n, total): (u32, u32, u32) = (
                f[4].parse().map_err(|_| Error::Data(line.into()))?,
                f[5].parse().map_err(|_| Error::Data(line.into()))?,
                f[7].parse().map_err(|_| Error::Data(line.into()))?,
            );
            index.insert(key.clone(), (w, n as f64 / total as f64));
            let others: BTreeMap<u32, u32> = f[8]
                .split(',')
                .filter(|x| !x.is_empty())
                .filter_map(|x| {
                    x.split_once(':')
                        .and_then(|(o, k)| Some((o.parse().ok()?, k.parse().ok()?)))
                })
                .collect();
            // a line of all the texts of an auxiliary mixes words
            if f[0] != "*" {
                let found = disputed(n, &others);
                if !found.is_empty() {
                    disputes.insert(key, found);
                }
            }
        }
        let mut e = Entries {
            by_reading,
            katakana,
            form,
            form_readings,
            has_form,
            pos,
            uk,
            name,
            rank,
            kana_rank,
            homographs: HashMap::new(),
            index,
            disputed: disputes,
        };
        e.homographs = e.find_homographs();
        Ok(e)
    }

    /// The kind of each form and reading of 2 or more entries that no mark sets apart.
    fn find_homographs(&self) -> HashMap<(String, Reading), Kind> {
        let mut out = HashMap::new();
        for (key, ws) in &self.form {
            let live: Vec<u32> = ws.iter().filter(|(_, m)| !**m).map(|(w, _)| *w).collect();
            if live.len() < 2 {
                continue;
            }
            let common: Vec<u32> = live
                .into_iter()
                .filter(|w| !self.name.contains(w))
                .collect();
            if common.len() < 2 {
                out.insert(key.clone(), Kind::Name);
                continue;
            }
            let empty = BTreeSet::new();
            let ps: Vec<&BTreeSet<String>> = common
                .iter()
                .map(|w| self.pos.get(w).unwrap_or(&empty))
                .collect();
            let shared =
                (0..ps.len()).any(|i| ((i + 1)..ps.len()).any(|j| !ps[i].is_disjoint(ps[j])));
            out.insert(
                key.clone(),
                if shared { Kind::Meaning } else { Kind::Grammar },
            );
        }
        out
    }

    pub fn rank(&self, w: u32) -> u32 {
        self.rank.get(&w).copied().unwrap_or(NONE_RANK)
    }

    /// Whether the parts of speech of the entry fit Sudachi's for m. Strict: the conjugation too
    /// (伏せる godan or ichidan), and a counter for a counter.
    fn fits(&self, wid: u32, m: &Word, strict: bool) -> bool {
        let pos = &m.pos;
        let empty = BTreeSet::new();
        let tags = self.pos.get(&wid).unwrap_or(&empty);
        let mut want = fit(&pos[0]);
        if strict && (pos[2] == "助数詞" || pos[3] == "助数詞") {
            want = &["ctr"];
        }
        if !tags
            .iter()
            .any(|t| want.iter().any(|p| t == p || t.starts_with(p)))
        {
            return false;
        }
        if strict && pos[0] == "動詞" {
            for (jp, tag) in CONJ {
                if pos[4].starts_with(jp) {
                    return tags.iter().any(|t| t.starts_with(tag));
                }
            }
        }
        true
    }

    /// {entry: marked} with written form text and a reading r with matches(r).
    fn by_form(&self, text: &str, mut matches: impl FnMut(&[char]) -> bool) -> Marked {
        let mut out = Marked::new();
        for rd in self.form_readings.get(text).into_iter().flatten() {
            if matches(rd) {
                for (w, marked) in &self.form[&(text.to_owned(), rd.clone())] {
                    let v = out.get(w).map_or(*marked, |prev| *prev && *marked);
                    out.insert(*w, v);
                }
            }
        }
        out
    }

    /// (entries, how) of a piece with kanji.
    fn kanji(
        &self,
        lx: &mut Lexicon,
        ms: &[Word],
        piece: &Piece,
    ) -> (BTreeSet<u32>, Option<&'static str>) {
        let text = piece.text.as_str();
        let reading = &piece.reading;
        let last = &ms[piece.j - 1];
        let prefix: String = ms[piece.i..piece.j - 1]
            .iter()
            .map(|x| x.surface.as_str())
            .collect();
        let has_particle = text.contains('は') || text.contains('へ');
        let mut by_text = self.by_form(text, |r| {
            r == reading.as_slice()
                || (has_particle && particles(text, HashSet::from([r.to_vec()])).contains(reading))
        });
        let mut by_lemma = Marked::new();
        let mut lemma_keys: Vec<(String, Reading)> = Vec::new();
        let tail = if piece.j - piece.i > 1 {
            let n = rc(&last.reading).len() as isize;
            let start = reading.len() as isize - n;
            let start = if start < 0 {
                (reading.len() as isize + start).max(0)
            } else {
                start
            } as usize;
            reading[start..].to_vec()
        } else {
            reading.clone()
        };
        let mut lemmas: Vec<_> = lx.lemmas(last, &tail).into_iter().collect();
        lemmas.sort();
        for (df, lem, form) in lemmas {
            let pv = potential_verb(&df);
            for (base, potential) in [
                (format!("{prefix}{df}"), false),
                (format!("{prefix}{}", pv.clone().unwrap_or_default()), true),
            ] {
                if potential && pv.is_none() {
                    continue;
                }
                let dfc = chars(&df);
                let pvc = pv.as_deref().map(chars).unwrap_or_default();
                let matches = |r: &[char]| -> bool {
                    let mut r = r.to_vec();
                    if potential {
                        let u = kata_char(pvc[pvc.len() - 1]);
                        if r.last() != Some(&u) {
                            return false;
                        }
                        r.pop();
                        r.push(kata_char(dfc[dfc.len() - 2]));
                        r.push('ル');
                    }
                    inflect(&r, &lem, &form).as_ref() == Some(reading)
                };
                let found = self.by_form(&base, matches);
                for (w, marked) in &found {
                    if !by_text.contains_key(w) {
                        let v = by_lemma.get(w).map_or(*marked, |prev| *prev && *marked);
                        by_lemma.insert(*w, v);
                    }
                }
                if !found.is_empty() {
                    for rd in self.form_readings.get(&base).into_iter().flatten() {
                        if matches(rd) {
                            lemma_keys.push((base.clone(), rd.clone()));
                        }
                    }
                }
            }
        }
        if by_text.is_empty() && by_lemma.is_empty() {
            // rendaku or ッ at the join of a compound that Sudachi cut (用心 + 深さ, ブカサ)
            by_text = self.by_form(text, |r| variants(r).contains(reading));
        }
        let both: BTreeSet<u32> = by_text.keys().chain(by_lemma.keys()).copied().collect();
        let text_key = (text.to_owned(), reading.clone());
        let meaning = std::iter::once(&text_key)
            .chain(&lemma_keys)
            .any(|k| self.homographs.get(k) == Some(&Kind::Meaning));
        if piece.j - piece.i == 1
            && both.len() > 1
            && !meaning
            && let Some(w) = self.index_entry(last)
            && both.contains(&w)
        {
            return (BTreeSet::from([w]), Some("index")); // as the people of the Tanaka Corpus chose
        }
        let (cands, keys): (Marked, Vec<(String, Reading)>) =
            if !by_text.is_empty() && !by_lemma.is_empty() {
                // a noun and its verb: Sudachi's part of speech chooses
                if last.pos[0] == "動詞" || last.pos[0] == "形容詞" {
                    (by_lemma, lemma_keys)
                } else {
                    (by_text, vec![text_key])
                }
            } else {
                let mut c = by_text;
                c.extend(by_lemma);
                (c, std::iter::once(text_key).chain(lemma_keys).collect())
            };
        let live: BTreeSet<u32> = {
            let l: BTreeSet<u32> = cands
                .iter()
                .filter(|(_, m)| !**m)
                .map(|(w, _)| *w)
                .collect();
            if l.is_empty() {
                cands.keys().copied().collect()
            } else {
                l
            }
        };
        let fitting: BTreeSet<u32> = live
            .iter()
            .copied()
            .filter(|w| self.fits(*w, last, false))
            .collect();
        let mut e = if fitting.is_empty() { live } else { fitting };
        if e.len() < 2 {
            let how = (!e.is_empty()).then_some("1 entry");
            return (e, how);
        }
        let kind = keys.iter().find_map(|k| self.homographs.get(k).copied());
        if kind == Some(Kind::Name) || kind.is_none() {
            let common: BTreeSet<u32> = e
                .iter()
                .copied()
                .filter(|w| !self.name.contains(w))
                .collect();
            if common.len() == 1 {
                return (common, Some("1 entry"));
            }
            if !common.is_empty() {
                e = common;
            }
        }
        let strict: BTreeSet<u32> = e
            .iter()
            .copied()
            .filter(|w| self.fits(*w, last, true))
            .collect();
        if strict.len() == 1 {
            return (strict, Some("1 entry"));
        }
        if !strict.is_empty() {
            e = strict;
        }
        if kind == Some(Kind::Meaning) {
            (e, Some("homograph"))
        } else {
            (e, Some("frequency"))
        }
    }

    /// The entry that the Tanaka index gives the word m, if the table has one.
    fn index_entry(&self, m: &Word) -> Option<u32> {
        self.index
            .get(&(
                m.surface.clone(),
                m.dictionary_form.clone(),
                m.pos[0].clone(),
                m.pos[1].clone(),
            ))
            .map(|h| h.0)
    }

    /// (entries, how) of a word in kana. A particle or an auxiliary takes the entry of the table of
    /// function words; an auxiliary that the table lacks has none ("auxiliary").
    fn kana(
        &self,
        lx: &Lexicon,
        m: &Word,
        _reading: &[char],
    ) -> (BTreeSet<u32>, Option<&'static str>) {
        let pos = &m.pos;
        if pos[0] == "助詞" || pos[0] == "助動詞" {
            let key: IndexKey = (
                m.surface.clone(),
                m.dictionary_form.clone(),
                pos[0].clone(),
                pos[1].clone(),
            );
            let mut hit = self.index.get(&key).copied();
            if hit.is_none() && pos[0] == "助動詞" {
                hit = self
                    .index
                    .get(&(
                        "*".to_owned(),
                        m.dictionary_form.clone(),
                        pos[0].clone(),
                        pos[1].clone(),
                    ))
                    .copied();
            }
            let unlinked = pos[0] == "助動詞" && hit.is_none_or(|h| h.1 < 0.1);
            if let Some(d) = self.disputed.get(&key) {
                // people chose between entries: a model chooses. An auxiliary that the index does
                // not link keeps no link if none of the others fits.
                let mut e: BTreeSet<u32> = d.iter().copied().collect();
                if let (false, Some(h)) = (unlinked, hit) {
                    e.insert(h.0);
                }
                return (e, Some("homograph"));
            }
            if unlinked {
                return (BTreeSet::new(), Some("auxiliary")); // the index does not link it: ます, た
            }
            if let Some(h) = hit {
                return (BTreeSet::from([h.0]), Some("index"));
            }
        }
        let mut forms: Vec<Reading> = vec![rc(&m.surface)];
        if m.dictionary_form != m.surface && !forms.contains(&rc(&m.dictionary_form)) {
            forms.push(rc(&m.dictionary_form));
        }
        let mut cands: BTreeSet<u32> = forms
            .iter()
            .flat_map(|f| self.by_reading.get(f).into_iter().flatten().copied())
            .collect();
        if let Some(w) = self.index_entry(m)
            && cands.contains(&w)
        {
            return (BTreeSet::from([w]), Some("index"));
        }
        let katakana = m
            .surface
            .chars()
            .all(|c| ('ァ'..='ヺ').contains(&c) || c == 'ー');
        if katakana && let Some(spelled) = self.katakana.get(&m.surface).filter(|s| !s.is_empty()) {
            // a loanword: an entry spelled in katakana
            cands = spelled.clone();
        }
        let nf = &m.normalized_form;
        if nf.chars().any(is_kanji) && pos[0] != "助詞" && pos[0] != "助動詞" && !katakana {
            let lem = lx
                .lookup(&m.dictionary_form)
                .iter()
                .find(|x| &x.normalized_form == nf)
                .map(|x| rc(&x.reading))
                .unwrap_or_else(|| rc(&m.reading));
            let found = self.by_form(nf, |r| r == lem.as_slice());
            let fitting: BTreeSet<u32> = found
                .keys()
                .copied()
                .filter(|w| self.fits(*w, m, false))
                .collect();
            let e = if fitting.is_empty() {
                found.keys().copied().collect()
            } else {
                fitting
            };
            if e.len() == 1 {
                return (e, Some("1 entry"));
            }
        }
        let kana_words: BTreeSet<u32> = if katakana {
            cands.clone() // loanwords have no kanji form anyway
        } else {
            cands
                .iter()
                .copied()
                .filter(|w| {
                    !self.has_form.contains(w)
                        || self.uk.contains(w)
                        || forms
                            .iter()
                            .any(|f| self.kana_rank.get(w).is_some_and(|k| k.contains_key(f)))
                })
                .collect()
        };
        let fitting: BTreeSet<u32> = cands
            .iter()
            .copied()
            .filter(|w| self.fits(*w, m, false))
            .collect();
        let both: BTreeSet<u32> = fitting.intersection(&kana_words).copied().collect();
        let e = if !both.is_empty() {
            both
        } else if !fitting.is_empty() {
            fitting
        } else {
            kana_words
        };
        if e.len() < 2 {
            let how = (!e.is_empty()).then_some("1 entry");
            return (e, how);
        }
        let best = e
            .iter()
            .copied()
            .min_by_key(|w| {
                let k = forms
                    .iter()
                    .map(|f| {
                        self.kana_rank
                            .get(w)
                            .and_then(|k| k.get(f))
                            .copied()
                            .unwrap_or(NONE_RANK)
                    })
                    .min()
                    .unwrap_or(NONE_RANK);
                (k, self.rank(*w), *w)
            })
            .expect("e has 2 or more entries");
        (BTreeSet::from([best]), Some("frequency"))
    }

    /// The links of a cut of the Text t: in order, each compound followed by its parts.
    pub fn links(&self, lx: &mut Lexicon, t: &Text, ms: &[Word], pieces: &[Piece]) -> Vec<Link> {
        let mut out = Vec::new();
        for p in pieces {
            let text = p.text.as_str();
            if !text.chars().any(|c| is_kana(c) || is_kanji(c)) {
                continue; // digits, Latin
            }
            let m = &ms[p.i];
            let tc = chars(text);
            let lead = tc.len()
                - tc.iter()
                    .skip_while(|c| "0123456789.,".contains(**c))
                    .count();
            if lead > 0 && lead < tc.len() {
                // 24時間, 1つ: the counter after the digits
                let sfx: String = tc[lead..].iter().collect();
                let found: Marked = if sfx.chars().any(is_kanji) {
                    self.by_form(&sfx, |r| {
                        p.reading.ends_with(r) || variants(r).iter().any(|v| p.reading.ends_with(v))
                    })
                } else {
                    let rs = rc(&sfx);
                    let mut found = Marked::new();
                    for k in 1..p.reading.len() {
                        let tail = &p.reading[p.reading.len() - k..];
                        if rs == tail {
                            for w in self.by_reading.get(tail).into_iter().flatten() {
                                found.insert(*w, false);
                            }
                        }
                    }
                    found
                };
                let fitting: BTreeSet<u32> = found
                    .keys()
                    .copied()
                    .filter(|w| {
                        self.fits(*w, m, false)
                            || self.pos.get(w).is_some_and(|p| p.contains("ctr"))
                    })
                    .collect();
                let e: BTreeSet<u32> = if fitting.is_empty() {
                    found.keys().copied().collect()
                } else {
                    fitting
                };
                if !e.is_empty() {
                    let (start, end) = t.span(m.begin + lead, ms[p.j - 1].end);
                    let word = e
                        .iter()
                        .copied()
                        .min_by_key(|w| {
                            (
                                !self.pos.get(w).is_some_and(|p| p.contains("ctr")),
                                self.rank(*w),
                                *w,
                            )
                        })
                        .expect("e is not empty");
                    out.push(Link {
                        word_id: Some(word),
                        how: "counter after digits",
                        start,
                        end,
                        text: sfx,
                        reading: None,
                        candidates: None,
                    });
                }
                continue;
            }
            let reading: String = p.reading.iter().collect();
            let (e, how) = if text.chars().any(is_kanji) {
                self.kanji(lx, ms, p)
            } else if p.j - p.i == 1 {
                let (e, how) = self.kana(lx, m, &p.reading);
                if how == Some("auxiliary") {
                    out.push(Link {
                        word_id: None,
                        how: "auxiliary",
                        start: p.start,
                        end: p.end,
                        text: text.into(),
                        reading: Some(reading),
                        candidates: None,
                    });
                    continue;
                }
                (e, how)
            } else {
                let e: BTreeSet<u32> = self.by_reading.get(&p.reading).cloned().unwrap_or_default();
                let how = (e.len() == 1).then_some("1 entry");
                (e, how)
            };
            if let (Some(how), false) = (how, e.is_empty()) {
                let cands: Vec<u32> = e.iter().copied().collect();
                let word = if cands.len() == 1 {
                    cands[0]
                } else {
                    *cands.iter().min_by_key(|w| (self.rank(**w), **w)).unwrap()
                };
                out.push(Link {
                    word_id: Some(word),
                    how,
                    start: p.start,
                    end: p.end,
                    text: text.into(),
                    reading: Some(reading),
                    candidates: (how == "homograph").then_some(cands),
                });
                if p.j - p.i == 1 && m.pos[0] == "名詞" {
                    out.extend(self.parts(lx, t, ms, p, true));
                }
                continue;
            }
            let parts = if p.j - p.i == 1 {
                self.parts(lx, t, ms, p, false)
            } else {
                Vec::new()
            };
            if !parts.is_empty() {
                out.extend(parts);
            } else {
                let name = Lexicon::relaxed(m) || m.pos[1] == "固有名詞";
                out.push(Link {
                    word_id: None,
                    how: if name { "name" } else { "none" },
                    start: p.start,
                    end: p.end,
                    text: text.into(),
                    reading: Some(reading),
                    candidates: None,
                });
            }
        }
        out
    }

    /// Links of the parts of a word: those that map to 1 entry, or by frequency.
    fn parts(&self, lx: &mut Lexicon, t: &Text, ms: &[Word], p: &Piece, nested: bool) -> Vec<Link> {
        let m = &ms[p.i];
        let split = lx.split(m, &p.reading);
        let mut out = Vec::new();
        for (x, r) in split {
            let sub = x.surface.clone();
            let kanji = sub.chars().any(is_kanji);
            if !kanji && (nested || !sub.chars().any(is_kana)) {
                continue; // a compound links the parts with kanji
            }
            let (start, end) = t.span(x.begin, x.end);
            let (e, how) = if kanji {
                let piece = Piece {
                    i: 0,
                    j: 1,
                    text: sub.clone(),
                    reading: r.clone(),
                    raw: String::new(),
                    by_char: false,
                    start,
                    end,
                };
                self.kanji(lx, std::slice::from_ref(&x), &piece)
            } else {
                self.kana(lx, &x, &r)
            };
            if how == Some("homograph") {
                continue; // a part is no place to ask a model
            }
            if let (Some(how), false) = (how, e.is_empty())
                && how != "auxiliary"
            {
                let word = *e.iter().min_by_key(|w| (self.rank(**w), **w)).unwrap();
                out.push(Link {
                    word_id: Some(word),
                    how: if nested { "part" } else { how },
                    start,
                    end,
                    text: sub,
                    reading: Some(r.iter().collect()),
                    candidates: None,
                });
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_is_a_homograph_where_people_chose_another_entry_often_enough() {
        assert_eq!(disputed(396, &BTreeMap::from([(1188370, 65)])), [1188370]); // なんて: 何て, 14%
        assert_eq!(disputed(437, &BTreeMap::from([(2029110, 29)])), [2029110]); // な of だ: な, 6%
        assert!(disputed(62, &BTreeMap::from([(1188270, 2)])).is_empty()); // 2 links: a slip
        assert!(disputed(13600, &BTreeMap::from([(2089020, 9)])).is_empty()); // 0.1%: a slip
    }
}
