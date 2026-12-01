//! The stages of the bundler, each of which reads and writes files in a work folder, so that a
//! stage can run again.
//!
//! Files of a work folder:
//!   captions.jsonl      the captions of a show, before `join`
//!   sentences.jsonl     the input ([`crate::sentences`])
//!   join-live/          the answers of the model that joins the captions
//!   read-first/         the answers of the first model; read-second/, of the second
//!   checks.jsonl        for each sentence, why each of its readings fails the check, or null
//!   escalate.jsonl      the sentences whose readings both fail: to review by hand
//!   review.jsonl        {"id", "reading"} of the reviewed sentences (written by hand), optional
//!   names-live/, names.jsonl, cast-live/, cast.jsonl
//!                       the proper names of each sentence, and what each name is
//!   translate*/         the answers of the translator
//!   links.jsonl         the reading, furigana and words of each sentence
//!   homographs.jsonl    the prompts for the words that only their meaning can tell
//!   choose/             the answers of the model that chooses among them
//!   bundle.db, report.txt
//!
//! The reading of a sentence: a person's, else the first model's if it passes, else the second's
//! if it passes, else the reviewed reading, else the second model's (or the first's), unless the
//! failed readings are left out.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use jpdag::tatoeba_index;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::Error;
use crate::adapters::{Counts, IndexLine, count};
use crate::entries::Entries;
use crate::furigana::Furigana;
use crate::link::{LinkRow, Linked, Name, link, places};
use crate::llm::{clean_reading, folder_answers};
use crate::prompts::{self, fill};
use crate::sentences::{self as S, Sentence, furigana_text};
use crate::text::chars;
use crate::verdict::{CHECK_VERSION, verdict};
use crate::words::Lexicon;

pub const TRANSLATION_ROUNDS: [&str; 4] = [
    "translate",
    "translate-again",
    "translate-again-2",
    "translate-live",
];
pub const TRANSLATOR_NAME: &str = "GPT-6 Luna";
/// The lines of a name that the cast prompt shows.
pub const CAST_LINES: usize = 8;
pub const CAST_GENDERS: [&str; 4] = ["female", "male", "person", "other"];

/// A work folder.
#[derive(Clone, Debug)]
pub struct Work(pub PathBuf);

impl Work {
    pub fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    pub fn sentences(&self) -> Result<Vec<Sentence>, Error> {
        S::read(&self.path("sentences.jsonl"))
    }
}

/// The verdict of a reading: the reading, why it fails (None if it passes), the version of the
/// check, and the proper names of the sentence, as (start, end).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Verdict {
    pub reading: String,
    pub fail: Option<String>,
    #[serde(default)]
    pub v: Option<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub names: Vec<(usize, usize)>,
}

/// The verdicts of the readings of a sentence, by whose reading it is.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Checks {
    pub id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub person: Option<Verdict>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first: Option<Verdict>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub second: Option<Verdict>,
}

impl Checks {
    fn get_mut(&mut self, src: &str) -> &mut Option<Verdict> {
        match src {
            "person" => &mut self.person,
            "first" => &mut self.first,
            _ => &mut self.second,
        }
    }
}

pub fn checks(work: &Work) -> Result<BTreeMap<i64, Checks>, Error> {
    Ok(S::read_or_empty::<Checks>(&work.path("checks.jsonl"))?
        .into_iter()
        .map(|c| (c.id, c))
        .collect())
}

/// The readings of a model in a folder, by sentence id: the first line of each answer, cut off or
/// not (a cut-off reading fails the check, and so is read again).
pub fn model_readings(folder: &Path) -> HashMap<i64, String> {
    folder_answers(folder, true)
        .into_iter()
        .filter_map(|(k, v)| Some((k.parse().ok()?, clean_reading(&v))))
        .collect()
}

/// A reading to check.
pub struct Unchecked {
    pub text: String,
    /// The proper names of the text, as (start, end).
    pub names: Vec<(usize, usize)>,
    pub reading: String,
}

/// The verdicts of a list of readings: None for each that passes, or why it fails.
pub type Verdicts<'a> = dyn FnMut(&[Unchecked]) -> Result<Vec<Option<String>>, Error> + 'a;

/// What the check found: the sentences whose readings both fail, and a count of each kind of
/// verdict.
pub struct Checked {
    pub escalate: Vec<i64>,
    pub counts: Counts,
}

/// Checks each reading that has no verdict of this version of the check and with these names: a
/// person's, the first model's, and the second's. `verdicts` gives the verdicts of a list of
/// readings.
pub fn check(work: &Work, verdicts: &mut Verdicts) -> Result<Checked, Error> {
    let rows = work.sentences()?;
    let first = model_readings(&work.path("read-first"));
    let second = model_readings(&work.path("read-second"));
    let mut old = checks(work)?;
    let names = names(work)?;
    let (mut todo, mut keys) = (Vec::new(), Vec::new());
    for r in &rows {
        let names = names.get(&r.id).map_or(Vec::new(), |n| places(n));
        for (src, reading) in [
            ("person", r.reading.clone()),
            ("first", first.get(&r.id).cloned()),
            ("second", second.get(&r.id).cloned()),
        ] {
            let Some(reading) = reading else { continue };
            let prev = old.get_mut(&r.id).and_then(|c| c.get_mut(src).clone());
            if prev.is_some_and(|p| {
                p.reading == reading && p.v == Some(CHECK_VERSION) && p.names == names
            }) {
                continue;
            }
            todo.push(Unchecked {
                text: r.text.clone(),
                names: names.clone(),
                reading,
            });
            keys.push((r.id, src));
        }
    }
    if !todo.is_empty() {
        let found = verdicts(&todo)?;
        for (((id, src), x), fail) in keys.into_iter().zip(todo).zip(found) {
            let c = old.entry(id).or_insert_with(|| Checks {
                id,
                ..Default::default()
            });
            *c.get_mut(src) = Some(Verdict {
                reading: x.reading,
                fail,
                v: Some(CHECK_VERSION),
                names: x.names,
            });
        }
    }
    S::write(
        &work.path("checks.jsonl"),
        &old.values().cloned().collect::<Vec<_>>(),
    )?;
    let by_id: HashMap<i64, &Sentence> = rows.iter().map(|r| (r.id, r)).collect();
    let mut counts = Counts::new();
    let mut escalate = Vec::new();
    let mut escalate_rows = Vec::new();
    for (id, c) in &old {
        for (src, v) in [
            ("person", &c.person),
            ("first", &c.first),
            ("second", &c.second),
        ] {
            if let Some(v) = v {
                count(&mut counts, src, 1);
                count(
                    &mut counts,
                    &format!("{src}, fails"),
                    v.fail.is_some() as i64,
                );
            }
        }
        let first_fails = c.first.as_ref().is_some_and(|f| f.fail.is_some());
        let second_fails = c.second.as_ref().is_none_or(|s| s.fail.is_some());
        if first_fails
            && second_fails
            && c.person.is_none()
            && let Some(r) = by_id.get(id)
        {
            escalate.push(*id);
            escalate_rows.push(
                serde_json::json!({"id": id, "text": r.text, "first": c.first, "second": c.second}),
            );
        }
    }
    S::write(&work.path("escalate.jsonl"), &escalate_rows)?;
    Ok(Checked { escalate, counts })
}

/// The verdicts of a list of readings, on as many threads as there are cores, each with a
/// lexicon of its own.
pub fn verdicts_on_threads(
    lexicons: &mut [Lexicon],
    todo: &[Unchecked],
) -> Result<Vec<Option<String>>, Error> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let out: std::sync::Mutex<Vec<Option<Option<String>>>> =
        std::sync::Mutex::new(vec![None; todo.len()]);
    let failed: std::sync::Mutex<Option<Error>> = std::sync::Mutex::new(None);
    std::thread::scope(|s| {
        for lx in lexicons.iter_mut() {
            let (next, out, failed) = (&next, &out, &failed);
            s.spawn(move || {
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(x) = todo.get(i) else {
                        break;
                    };
                    let kd = lx.kd.clone();
                    match verdict(&kd, lx, &x.text, &x.names, &x.reading) {
                        Ok(v) => out.lock().unwrap()[i] = Some(v),
                        Err(e) => {
                            *failed.lock().unwrap() = Some(e);
                            break;
                        }
                    }
                }
            });
        }
    });
    if let Some(e) = failed.into_inner().unwrap() {
        return Err(e);
    }
    Ok(out
        .into_inner()
        .unwrap()
        .into_iter()
        .map(|v| v.flatten())
        .collect())
}

/// The ids of the sentences with no person's reading whose first reading fails or is missing.
pub fn rejected(work: &Work) -> Result<Vec<i64>, Error> {
    let checks = checks(work)?;
    Ok(work
        .sentences()?
        .iter()
        .filter(|r| r.reading.is_none())
        .filter(|r| {
            checks
                .get(&r.id)
                .and_then(|c| c.first.as_ref())
                .is_none_or(|f| f.fail.is_some())
        })
        .map(|r| r.id)
        .collect())
}

/// (reading, source) of a sentence.
pub fn final_reading(
    row: &Sentence,
    ch: Option<&Checks>,
    review: &HashMap<i64, String>,
) -> (Option<String>, &'static str) {
    if let Some(r) = &row.reading {
        return (Some(r.clone()), "person");
    }
    let (f, s) = (
        ch.and_then(|c| c.first.as_ref()),
        ch.and_then(|c| c.second.as_ref()),
    );
    if let Some(f) = f.filter(|f| f.fail.is_none()) {
        return (Some(f.reading.clone()), "first model");
    }
    if let Some(s) = s.filter(|s| s.fail.is_none()) {
        return (Some(s.reading.clone()), "second model");
    }
    if let Some(r) = review.get(&row.id) {
        return (Some(r.clone()), "review");
    }
    if let Some(s) = s.filter(|s| !s.reading.is_empty()) {
        return (Some(s.reading.clone()), "second model, failed");
    }
    if let Some(f) = f.filter(|f| !f.reading.is_empty()) {
        return (Some(f.reading.clone()), "first model, failed");
    }
    (None, "none")
}

/// The proper names of each sentence of names.jsonl.
pub fn names(work: &Work) -> Result<HashMap<i64, Vec<Name>>, Error> {
    #[derive(Deserialize)]
    struct Row {
        id: i64,
        names: Vec<Name>,
    }
    Ok(S::read_or_empty::<Row>(&work.path("names.jsonl"))?
        .into_iter()
        .map(|r| (r.id, r.names))
        .collect())
}

/// A sentence with its links, as links.jsonl writes it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LinkedRow {
    #[serde(flatten)]
    pub linked: Linked,
    pub source: String,
}

/// The dictionaries of the link stage.
pub struct Linker<'a> {
    pub lexicons: &'a mut [Lexicon],
    pub entries: &'a Entries,
    pub furigana: &'a Furigana,
    pub content: &'a Connection,
}

/// What the link stage found.
pub struct LinkReport {
    pub sources: Counts,
    pub no_cut: usize,
    pub homographs: usize,
    pub index_added: usize,
    pub index_left_out: usize,
}

/// The words of each sentence (links.jsonl), and the prompts of the homographs (homographs.jsonl).
/// The links of the index of Tatoeba serve for the entries that the bundler never links.
/// `keep_failed`: whether a sentence whose readings all fail keeps the
/// reading it has; else it is left out.
pub fn link_stage(work: &Work, l: Linker, keep_failed: bool) -> Result<LinkReport, Error> {
    let rows = work.sentences()?;
    let checks = checks(work)?;
    let review: HashMap<i64, String> = S::read_or_empty::<Value>(&work.path("review.jsonl"))?
        .into_iter()
        .filter_map(|v| Some((v["id"].as_i64()?, v["reading"].as_str()?.to_owned())))
        .collect();
    let names = names(work)?;
    let mut todo = Vec::new();
    for r in &rows {
        let (reading, src) = final_reading(r, checks.get(&r.id), &review);
        if !keep_failed && (src.ends_with(", failed") || src == "none") {
            continue;
        }
        todo.push((r, reading, src));
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    let out: std::sync::Mutex<Vec<Option<Linked>>> = std::sync::Mutex::new(vec![None; todo.len()]);
    let failed: std::sync::Mutex<Option<Error>> = std::sync::Mutex::new(None);
    std::thread::scope(|s| {
        for lx in l.lexicons.iter_mut() {
            let (next, out, failed, todo, names, en, fg) =
                (&next, &out, &failed, &todo, &names, l.entries, l.furigana);
            s.spawn(move || {
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some((r, reading, _)) = todo.get(i) else {
                        break;
                    };
                    let ns = names.get(&r.id).map(Vec::as_slice).unwrap_or(&[]);
                    match link(
                        lx,
                        en,
                        fg,
                        r.id,
                        &r.text,
                        reading.as_deref(),
                        ns,
                        r.furigana.as_deref(),
                    ) {
                        Ok(v) => out.lock().unwrap()[i] = Some(v),
                        Err(e) => {
                            *failed.lock().unwrap() = Some(e);
                            break;
                        }
                    }
                }
            });
        }
    });
    if let Some(e) = failed.into_inner().unwrap() {
        return Err(e);
    }
    let mut out: Vec<LinkedRow> = out
        .into_inner()
        .unwrap()
        .into_iter()
        .zip(&todo)
        .filter_map(|(x, (_, _, src))| {
            Some(LinkedRow {
                linked: x?,
                source: (*src).to_owned(),
            })
        })
        .collect();
    let texts: HashMap<i64, &str> = rows.iter().map(|r| (r.id, r.text.as_str())).collect();
    let index = index_links(work, l.content, &texts)?;
    let (index_added, index_left_out) = add_index_links(&mut out, &texts, &index);
    S::write(&work.path("links.jsonl"), &out)?;
    // the words that only their meaning can tell: a prompt for each
    let by_id: HashMap<i64, &Sentence> = rows.iter().map(|r| (r.id, r)).collect();
    let mut senses = Senses {
        con: l.content,
        entries: l.entries,
        cache: HashMap::new(),
    };
    let mut homs = Vec::new();
    for x in &out {
        for LinkRow(_, how, s, e, _, rd, cands, _) in &x.linked.links {
            if how != "homograph" {
                continue;
            }
            let (Some(s), Some(e), Some(cands)) = (s, e, cands) else {
                continue;
            };
            let sentence = chars(&by_id[&x.linked.id].text);
            let word: String = sentence[*s..*e].iter().collect();
            let marked = format!(
                "{}【{word}】{}",
                sentence[..*s].iter().collect::<String>(),
                sentence[*e..].iter().collect::<String>()
            );
            let mut lines = Vec::new();
            for (i, c) in cands.iter().enumerate() {
                let (forms, ss, pos) = senses.of(*c)?;
                lines.push(format!("{}. {forms} ({}): {ss}", i + 1, pos.join(", ")));
            }
            let prompt = fill(
                prompts::HOMOGRAPH,
                &[
                    ("marked", &marked),
                    ("reading", x.linked.reading.as_deref().unwrap_or("")),
                    ("word", &word),
                    ("word_reading", rd.as_deref().unwrap_or("None")),
                    ("candidates", &lines.join("\n")),
                ],
            );
            homs.push(serde_json::json!({"id": homograph_key(x.linked.id, *s, *e), "candidates": cands, "prompt": prompt}));
        }
    }
    S::write(&work.path("homographs.jsonl"), &homs)?;
    let mut sources = Counts::new();
    for x in &out {
        count(&mut sources, &x.source, 1);
    }
    Ok(LinkReport {
        sources,
        no_cut: out.iter().filter(|x| !x.linked.cut).count(),
        homographs: homs.len(),
        index_added,
        index_left_out,
    })
}

struct Senses<'a> {
    con: &'a Connection,
    entries: &'a Entries,
    cache: HashMap<u32, (String, String, Vec<String>)>,
}

impl Senses<'_> {
    /// The first 3 written forms of an entry, every gloss of its first 4 senses (the last gloss of a
    /// sense can be the one that fits: to think that, of なんて), and its parts of speech.
    fn of(&mut self, w: u32) -> Result<(String, String, Vec<String>), Error> {
        if let Some(v) = self.cache.get(&w) {
            return Ok(v.clone());
        }
        let mut senses: BTreeMap<i64, Vec<String>> = BTreeMap::new();
        let mut stmt = self.con.prepare_cached(
            "select s.position, g.text from gloss g join sense s on s.id = g.sense_id
             where s.word_id = ? order by s.position, g.position",
        )?;
        for row in stmt.query_map([w], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? {
            let (p, g) = row?;
            senses.entry(p).or_default().push(g);
        }
        let mut stmt = self
            .con
            .prepare_cached("select text from written_form where word_id = ? order by position")?;
        let forms: Vec<String> = stmt
            .query_map([w], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        let v = (
            forms.iter().take(3).cloned().collect::<Vec<_>>().join("/"),
            senses
                .values()
                .take(4)
                .map(|g| g.join("; "))
                .collect::<Vec<_>>()
                .join(" | "),
            self.entries
                .pos
                .get(&w)
                .map(|p| p.iter().cloned().collect())
                .unwrap_or_default(),
        );
        self.cache.insert(w, v.clone());
        Ok(v)
    }
}

/// The key of the homograph at start..end of a sentence: by its characters, which other links of
/// the sentence do not move.
pub fn homograph_key(sentence_id: i64, start: usize, end: usize) -> String {
    format!("{sentence_id}:{start}-{end}")
}

pub fn homograph_prompts(work: &Work) -> Result<BTreeMap<String, String>, Error> {
    Ok(S::read_or_empty::<Value>(&work.path("homographs.jsonl"))?
        .into_iter()
        .filter_map(|h| {
            Some((
                h["id"].as_str()?.to_owned(),
                h["prompt"].as_str()?.to_owned(),
            ))
        })
        .collect())
}

/// The links of the people of an index, by sentence, as (entry, start, end, checked).
type IndexLinks = HashMap<i64, Vec<(u32, usize, usize, bool)>>;

/// The links of the index of Tatoeba of the work folder (index.jsonl), where the sentence has the
/// characters of the word; a work of another source has none.
fn index_links(
    work: &Work,
    content: &Connection,
    texts: &HashMap<i64, &str>,
) -> Result<IndexLinks, Error> {
    let lines: Vec<IndexLine> = S::read_or_empty(&work.path("index.jsonl"))?;
    if lines.is_empty() {
        return Ok(IndexLinks::new());
    }
    let entries = tatoeba_index::Entries::load(content)?;
    let mut out = IndexLinks::new();
    for line in &lines {
        let Some(text) = texts.get(&line.id) else {
            continue;
        };
        let mut links = Vec::new();
        let mut from = 0;
        for word in line.words.split_whitespace() {
            let Some(word) = tatoeba_index::parse_word(word) else {
                continue;
            };
            if let Some(entry) = entries.resolve(&word)
                && let Some((start, end)) = word.find_in(text, from)
            {
                from = end;
                links.push((entry, start, end, word.checked));
            }
        }
        links.sort_by_key(|l| l.0);
        out.insert(line.id, links);
    }
    Ok(out)
}

/// Adds to the links of each sentence the links of the index for the entries that no link of the
/// bundler names: the words that Sudachi's dictionary cannot make one word (では, ために, 一緒に). A
/// link that partly overlaps a word of the bundler, or overlaps a name, is left out; one that holds
/// words of the bundler, or lies in one, stays. Gives the number added and the number left out.
fn add_index_links(
    out: &mut [LinkedRow],
    texts: &HashMap<i64, &str>,
    index: &IndexLinks,
) -> (usize, usize) {
    let linked: std::collections::HashSet<u32> = out
        .iter()
        .flat_map(|o| o.linked.links.iter().filter_map(|x| x.0))
        .collect();
    let (mut added, mut left) = (0, 0);
    for o in out.iter_mut() {
        let Some(links) = index.get(&o.linked.id) else {
            continue;
        };
        let tc = chars(texts[&o.linked.id]);
        let words: Vec<(usize, usize)> = o
            .linked
            .links
            .iter()
            .filter(|x| x.1 != "name")
            .filter_map(|x| Some((x.2?, x.3?)))
            .collect();
        let names: Vec<(usize, usize)> = o
            .linked
            .links
            .iter()
            .filter(|x| x.1 == "name")
            .filter_map(|x| Some((x.2?, x.3?)))
            .collect();
        let mut new = Vec::new();
        for &(w, s, e, checked) in links {
            if linked.contains(&w) {
                continue;
            }
            let crosses = words.iter().any(|&(s2, e2)| {
                s < e2 && s2 < e && !(s <= s2 && e2 <= e) && !(s2 <= s && e <= e2)
            });
            if crosses || names.iter().any(|&(s2, e2)| s < e2 && s2 < e) {
                left += 1;
                continue;
            }
            new.push(LinkRow(
                Some(w),
                "tatoeba index".into(),
                Some(s),
                Some(e),
                tc[s..e].iter().collect(),
                None,
                None,
                checked,
            ));
        }
        if !new.is_empty() {
            added += new.len();
            o.linked.links.extend(new);
            o.linked
                .links
                .sort_by_key(|x| (x.2.unwrap_or(0), std::cmp::Reverse(x.3.unwrap_or(0))));
        }
    }
    (added, left)
}

/// The prompts that ask for the names of each sentence, with the sentences around it in the same
/// episode as context; a source without episodes gives none.
pub fn name_prompts(rows: &[Sentence], before: usize, after: usize) -> BTreeMap<String, String> {
    let line = |r: &Sentence| {
        format!(
            "{}{}",
            r.speaker
                .as_ref()
                .map(|s| format!("（{s}）"))
                .unwrap_or_default(),
            r.text
        )
    };
    let mut out = BTreeMap::new();
    for (n, r) in rows.iter().enumerate() {
        let near = |rs: &[Sentence]| -> String {
            let v: Vec<String> = rs
                .iter()
                .filter(|x| r.episode.is_some() && x.episode == r.episode)
                .map(line)
                .collect();
            if v.is_empty() {
                "(none)".to_owned()
            } else {
                v.join("\n")
            }
        };
        let b = near(&rows[n.saturating_sub(before)..n]);
        let a = near(&rows[(n + 1).min(rows.len())..(n + 1 + after).min(rows.len())]);
        out.insert(
            r.id.to_string(),
            fill(
                prompts::NAMES,
                &[("before", &b), ("line", &r.text), ("after", &a)],
            ),
        );
    }
    out
}

/// The names that an answer marks in text, as [start, end, name], or None when the answer, without
/// its marks, is not the text.
pub fn name_spans(text: &str, answer: &str) -> Option<Vec<Name>> {
    let s = answer.trim().lines().next().unwrap_or("");
    let (mut spans, mut plain, mut start): (Vec<Name>, Vec<char>, Option<usize>) =
        (Vec::new(), Vec::new(), None);
    for c in s.chars() {
        if c == '［' {
            start = Some(plain.len());
        } else if c == '］'
            && let Some(st) = start
        {
            spans.push((st, plain.len(), plain[st..].iter().collect()));
            start = None;
        } else {
            plain.push(c);
        }
    }
    (plain.iter().collect::<String>() == text).then_some(spans)
}

/// The cast prompt of each proper name of `names` ({id: names}): its first lines, with the name
/// marked and the speaker where known.
pub fn cast_prompts(
    rows: &HashMap<i64, &Sentence>,
    names: &BTreeMap<i64, Vec<Name>>,
) -> BTreeMap<String, String> {
    let mut lines: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (i, ns) in names {
        for (start, end, name) in ns {
            let l = lines.entry(name.clone()).or_default();
            if l.len() < CAST_LINES {
                let r = rows[i];
                let t = chars(&r.text);
                let line = format!(
                    "{}［{name}］{}",
                    t[..*start].iter().collect::<String>(),
                    t[*end..].iter().collect::<String>()
                );
                l.push(format!(
                    "- {}: {line}",
                    r.speaker.as_deref().unwrap_or("(not said)")
                ));
            }
        }
    }
    lines
        .into_iter()
        .map(|(name, ls)| {
            let p = fill(prompts::CAST, &[("name", &name), ("lines", &ls.join("\n"))]);
            (name, p)
        })
        .collect()
}

/// The gender of a cast answer, or None if it is not one of [`CAST_GENDERS`].
pub fn cast_gender(answer: Option<&str>) -> Option<String> {
    let word = answer.unwrap_or("").trim().trim_matches('.').to_lowercase();
    CAST_GENDERS.contains(&word.as_str()).then_some(word)
}

/// The key of a name, as a file name: any name can be one.
pub fn cast_key(name: &str) -> String {
    sha1_smol::Sha1::from(name.as_bytes()).digest().to_string()[..12].to_owned()
}

/// The translation prompt of the sentence text, with its proper names between ［ and ］ and the rule
/// that says what they are, and the genders of those that the cast gives as female or male. With no
/// names, the prompt is the sentence alone.
pub fn translation_prompt(text: &str, names: &[Name], genders: &HashMap<String, String>) -> String {
    let mut sorted: Vec<&Name> = names.iter().collect();
    sorted.sort();
    let mut marked = chars(text);
    for (start, end, _) in sorted.into_iter().rev() {
        marked.insert(*end, '］');
        marked.insert(*start, '［');
    }
    let mut known: Vec<String> = Vec::new();
    for (_, _, name) in names {
        if let Some(g) = genders.get(name).filter(|g| *g == "female" || *g == "male") {
            let k = format!("{name} {g}");
            if !known.contains(&k) {
                known.push(k);
            }
        }
    }
    let genders = if known.is_empty() {
        String::new()
    } else {
        format!("Genders: {}\n", known.join(", "))
    };
    fill(
        prompts::TRANSLATION,
        &[
            ("sentence", &marked.iter().collect::<String>()),
            (
                "names",
                if names.is_empty() {
                    ""
                } else {
                    prompts::NAMES_RULE
                },
            ),
            ("genders", &genders),
        ],
    )
}

/// The genders of the names of cast.jsonl.
pub fn genders(work: &Work) -> Result<HashMap<String, String>, Error> {
    Ok(S::read_or_empty::<Value>(&work.path("cast.jsonl"))?
        .into_iter()
        .filter_map(|v| {
            Some((
                v["name"].as_str()?.to_owned(),
                v["gender"].as_str()?.to_owned(),
            ))
        })
        .collect())
}

/// The translation prompt of each sentence.
pub fn translation_prompts(work: &Work) -> Result<BTreeMap<String, String>, Error> {
    let names = names(work)?;
    let genders = genders(work)?;
    Ok(work
        .sentences()?
        .iter()
        .map(|r| {
            (
                r.id.to_string(),
                translation_prompt(
                    &r.text,
                    names.get(&r.id).map(Vec::as_slice).unwrap_or(&[]),
                    &genders,
                ),
            )
        })
        .collect())
}

/// The model's English translation of each sentence, from the rounds of the translate stage, the
/// first round first, without square brackets.
pub fn model_translations(work: &Work) -> BTreeMap<i64, String> {
    let mut out = BTreeMap::new();
    for folder in TRANSLATION_ROUNDS {
        for (k, v) in folder_answers(&work.path(folder), false) {
            if let Ok(id) = k.parse() {
                out.entry(id).or_insert_with(|| {
                    v.split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ")
                        .replace(['[', ']'], "")
                });
            }
        }
    }
    out
}

/// What a bundle says of itself.
#[derive(Clone, Debug)]
pub struct BundleInfo {
    pub id: String,
    pub title: String,
    pub version: String,
    pub licence: String,
    pub attribution: String,
    pub url: Option<String>,
    pub sentence_url: Option<String>,
    pub role: String,
}

/// A sentence as a bundle has it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Finished {
    pub id: i64,
    pub text: String,
    pub furigana: Option<String>,
    pub author: Option<String>,
    pub translations: Vec<S::Translation>,
    /// The words, as (entry, start, end, checked), in order.
    pub words: Vec<(u32, Option<usize>, Option<usize>, bool)>,
    /// The proper names, as (start, end).
    pub names: Vec<(usize, usize)>,
}

/// The sentences of the work folder that have links, as a bundle has them: with the translations
/// of the model and the entries that it chose.
pub fn finish(work: &Work, c: &mut Counts) -> Result<Vec<Finished>, Error> {
    let links: HashMap<i64, LinkedRow> = S::read::<LinkedRow>(&work.path("links.jsonl"))?
        .into_iter()
        .map(|x| (x.linked.id, x))
        .collect();
    let chosen = folder_answers(&work.path("choose"), true);
    let machine = model_translations(work);
    let mut out = Vec::new();
    for r in work.sentences()? {
        let Some(x) = links.get(&r.id) else { continue };
        count(c, "sentences", 1);
        count(c, &format!("reading: {}", x.source), 1);
        let mut furigana = x.linked.furigana.clone();
        if furigana
            .as_deref()
            .is_some_and(|f| furigana_text(f).as_deref() != Some(r.text.as_str()))
        {
            count(c, "furigana that do not spell the sentence (dropped)", 1);
            furigana = None;
        }
        count(c, "with furigana", furigana.is_some() as i64);
        count(c, "no cut", !x.linked.cut as i64);
        let mut translations = r.translations;
        if let Some(t) = machine.get(&r.id) {
            // the literal one first: the app shows the first
            translations.insert(
                0,
                S::Translation {
                    language: "eng".into(),
                    text: t.clone(),
                    author: Some(TRANSLATOR_NAME.into()),
                },
            );
            count(c, "machine translations", 1);
        }
        count(c, "translations", translations.len() as i64);
        let (mut words, mut names) = (Vec::new(), Vec::new());
        for LinkRow(w, how, s, e, _, _, cands, checked) in &x.linked.links {
            let (mut w, mut how) = (*w, how.as_str());
            if how == "homograph" {
                let cands = cands.as_deref().unwrap_or(&[]);
                let key = homograph_key(r.id, s.unwrap_or(0), e.unwrap_or(0));
                let ans = chosen.get(&key).map(|a| a.trim()).unwrap_or("");
                (w, how) = match ans.parse::<usize>() {
                    Ok(n) if (1..=cands.len()).contains(&n) => {
                        (Some(cands[n - 1]), "homograph, chosen")
                    }
                    Ok(0) if ans == "0" => (None, "homograph, none fits"),
                    _ => (w, "homograph, not chosen: most frequent"),
                };
            }
            count(c, &format!("words: {how}"), 1);
            if how == "name" {
                if let (Some(s), Some(e)) = (s, e) {
                    names.push((*s, *e));
                    count(c, "names", 1);
                }
            } else if let Some(w) = w {
                words.push((w, *s, *e, *checked));
                count(c, "links", 1);
            }
        }
        count(c, "sentences with no link", words.is_empty() as i64);
        out.push(Finished {
            id: r.id,
            text: r.text,
            furigana,
            author: r.author,
            translations,
            words,
            names,
        });
    }
    Ok(out)
}

/// Writes a bundle of the sentences at `path`, whole or not at all.
pub fn write_bundle(path: &Path, info: &BundleInfo, rows: &[Finished]) -> Result<(), Error> {
    let tmp = path.with_extension("db.tmp");
    let _ = std::fs::remove_file(&tmp);
    let mut con = Connection::open(&tmp)?;
    con.execute_batch(jpdag::schema::CREATE_BUNDLE_TABLES)?;
    let tx = con.transaction()?;
    tx.execute(
        "INSERT INTO bundle VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        rusqlite::params![
            info.id,
            info.title,
            info.version,
            info.licence,
            info.attribution,
            info.url,
            info.sentence_url,
            info.role
        ],
    )?;
    let n = |x: &Option<usize>| x.map(|x| x as i64);
    for r in rows {
        tx.execute(
            "INSERT INTO sentence VALUES (?, ?, ?, ?)",
            rusqlite::params![r.id, r.text, r.furigana, r.author],
        )?;
        for (i, t) in r.translations.iter().enumerate() {
            tx.execute(
                "INSERT INTO translation VALUES (?, ?, ?, ?, ?)",
                rusqlite::params![r.id, i as i64 + 1, t.language, t.text, t.author],
            )?;
        }
        for (i, (w, s, e, checked)) in r.words.iter().enumerate() {
            tx.execute(
                "INSERT INTO sentence_word VALUES (?, ?, ?, NULL, ?, ?, ?)",
                rusqlite::params![w, r.id, i as i64 + 1, n(s), n(e), *checked as i64],
            )?;
        }
        for (s, e) in &r.names {
            tx.execute(
                "INSERT OR IGNORE INTO sentence_name VALUES (?, ?, ?)",
                rusqlite::params![r.id, *s as i64, *e as i64],
            )?;
        }
    }
    tx.commit()?;
    con.execute_batch(&format!(
        "PRAGMA user_version = {}; PRAGMA application_id = {}; ANALYZE; VACUUM;",
        jpdag::schema::BUNDLE_SCHEMA_VERSION,
        jpdag::schema::BUNDLE_APPLICATION_ID
    ))?;
    drop(con);
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// The bundle (bundle.db) and its report (report.txt).
pub fn build(work: &Work, info: &BundleInfo) -> Result<String, Error> {
    let mut c = Counts::new();
    write_bundle(&work.path("bundle.db"), info, &finish(work, &mut c)?)?;
    let mut keys: Vec<&String> = c.keys().collect();
    keys.sort_by_key(|k| (!k.starts_with("sentences"), (*k).clone()));
    let mut lines = vec![
        format!("{}, version {}", info.title, info.version),
        String::new(),
    ];
    for k in keys {
        lines.push(format!("{k:50} {:>9}", c[k]));
    }
    let report = lines.join("\n") + "\n";
    std::fs::write(work.path("report.txt"), &report)?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_names_of_a_sentence_are_marked_with_the_rule_of_names() {
        let p = translation_prompt(
            "はなこ！　準備はいい？",
            &[(0, 3, "はなこ".into())],
            &HashMap::new(),
        );
        assert!(p.contains("Japanese: ［はなこ］！　準備はいい？\n"));
        assert!(p.contains("are proper names"));
    }

    #[test]
    fn the_genders_of_the_names_come_under_the_sentence() {
        let genders = HashMap::from([
            ("はなこ".to_owned(), "female".to_owned()),
            ("ロンドン".to_owned(), "other".to_owned()),
        ]);
        let p = translation_prompt(
            "はなことロンドン",
            &[(0, 3, "はなこ".into()), (4, 8, "ロンドン".into())],
            &genders,
        );
        assert!(p.contains("Japanese: ［はなこ］と［ロンドン］\nGenders: はなこ female\nEnglish:"));
    }

    #[test]
    fn a_sentence_with_no_names_has_the_prompt_of_the_sentence_alone() {
        let p = translation_prompt("猫が好き。", &[], &HashMap::new());
        assert!(!p.contains("proper names"));
        assert!(p.contains("alternatives.\n- Output only"));
    }

    #[test]
    fn a_name_is_asked_about_once_with_its_lines_and_their_speakers() {
        let a = Sentence {
            id: 1,
            text: "はなこ！　準備はいい？".into(),
            speaker: Some("太郎".into()),
            ..Default::default()
        };
        let b = Sentence {
            id: 2,
            text: "はなこちゃん".into(),
            ..Default::default()
        };
        let rows = HashMap::from([(1, &a), (2, &b)]);
        let names = BTreeMap::from([
            (1, vec![(0, 3, "はなこ".to_owned())]),
            (2, vec![(0, 3, "はなこ".to_owned())]),
        ]);
        let prompts = cast_prompts(&rows, &names);
        assert_eq!(prompts.keys().collect::<Vec<_>>(), ["はなこ"]);
        assert!(
            prompts["はなこ"]
                .contains("- 太郎: ［はなこ］！　準備はいい？\n- (not said): ［はなこ］ちゃん")
        );
        assert_eq!(cast_gender(Some(" Female.")).as_deref(), Some("female"));
        assert_eq!(cast_gender(Some("a girl")), None);
    }

    #[test]
    fn the_index_links_the_entries_the_bundler_never_links() {
        let text = "では、山田さんに会う。";
        let t = chars(text);
        let link = |w: Option<u32>, how: &str, s: usize, e: usize| {
            LinkRow(
                w,
                how.into(),
                Some(s),
                Some(e),
                t[s..e].iter().collect(),
                None,
                None,
                false,
            )
        };
        let mut out = vec![LinkedRow {
            linked: Linked {
                id: 1,
                reading: None,
                cut: true,
                furigana: None,
                links: vec![
                    link(Some(2028980), "index", 0, 1),
                    link(Some(2028920), "index", 1, 2),
                    link(None, "name", 3, 5),
                    link(Some(1), "1 entry", 8, 10),
                ],
            },
            source: "first model".into(),
        }];
        let index = HashMap::from([(
            1,
            vec![
                (1008450, 0, 2, true), // では over で + は: added
                (2, 9, 11, false),     // crosses 会う: left out
                (3, 3, 5, false),      // the name: left out
                (1, 8, 10, false),     // the bundler links it: left alone
            ],
        )]);
        assert_eq!(
            add_index_links(&mut out, &HashMap::from([(1, text)]), &index),
            (1, 2)
        );
        assert!(out[0].linked.links.contains(&LinkRow(
            Some(1008450),
            "tatoeba index".into(),
            Some(0),
            Some(2),
            "では".into(),
            None,
            None,
            true
        )));
        assert_eq!(out[0].linked.links.len(), 5);
    }

    #[test]
    fn a_reading_is_checked_again_when_the_names_of_its_sentence_change() {
        let dir = tempfile::tempdir().unwrap();
        let work = Work(dir.path().to_owned());
        S::write(
            &work.path("sentences.jsonl"),
            &[serde_json::json!({"id": 1, "text": "一口さん。", "reading": "イモアライサン。"})],
        )
        .unwrap();
        let checked = || {
            let mut names = Vec::new();
            check(&work, &mut |todo| {
                names.extend(todo.iter().map(|x| x.names.clone()));
                Ok(vec![None; todo.len()])
            })
            .unwrap();
            names
        };
        assert_eq!(checked(), [vec![]]);
        assert!(checked().is_empty());
        S::write(
            &work.path("names.jsonl"),
            &[serde_json::json!({"id": 1, "names": [[0, 2, "一口"]]})],
        )
        .unwrap();
        assert_eq!(checked(), [vec![(0, 2)]]);
        assert!(checked().is_empty());
    }
}
