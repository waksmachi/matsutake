//! Builds the sentence bundle of Tatoeba: the Japanese sentences of the Japanese index of Tatoeba,
//! with their furigana, their English translations, and the JMdict words that the index links them
//! to. The index comes from the Tanaka Corpus. `Docs/bundle-design.md` describes the bundle.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result, bail};
use jpdag::dictionary::{furigana_parts, word_rank};
use jpdag::schema::{BUNDLE_APPLICATION_ID, BUNDLE_SCHEMA_VERSION, CREATE_BUNDLE_TABLES};
use rusqlite::{Connection, OpenFlags, params};

#[path = "../tatoeba_index.rs"]
mod tatoeba_index;

use tatoeba_index::{Entries, Rule, author, lines, parse_word};

const USAGE: &str = "usage: tatoeba --content content.db --tatoeba sources/tatoeba-YYYY-MM-DD \
--out DIR";

const BUNDLE_ID: &str = "tatoeba";
const TITLE: &str = "Tatoeba: the sentences of the Japanese index";
const LICENCE: &str = "CC BY 2.0 FR";
const ATTRIBUTION: &str = "Sentences, translations, and furigana from Tatoeba \
(https://tatoeba.org), by their authors, under the Creative Commons Attribution 2.0 France \
licence. The Japanese index comes from the Tanaka Corpus of Yasuhito Tanaka, which the WWWJDIC \
project of Jim Breen corrected and indexed.";
const URL: &str = "https://tatoeba.org";
const SENTENCE_URL: &str = "https://tatoeba.org/sentences/show/{id}";

/// The entries of `content.db`, and the number of senses of each.
fn load_entries(path: &Path) -> Result<(Entries, HashMap<u32, u32>)> {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .with_context(|| format!("opening {}", path.display()))?;
    let mut entries = Entries::default();
    let mut forms = conn.prepare("SELECT word_id, text FROM written_form ORDER BY position")?;
    for row in forms.query_map([], |r| Ok((r.get::<_, u32>(0)?, r.get::<_, String>(1)?)))? {
        let (id, text) = row?;
        entries.by_form.entry(text.clone()).or_default().push(id);
        entries.forms.entry(id).or_default().push(text);
    }
    let mut readings = conn.prepare("SELECT word_id, text FROM reading ORDER BY position")?;
    for row in readings.query_map([], |r| Ok((r.get::<_, u32>(0)?, r.get::<_, String>(1)?)))? {
        let (id, text) = row?;
        entries.by_reading.entry(text.clone()).or_default().push(id);
        entries.readings.entry(id).or_default().push(text);
    }
    let mut words = conn.prepare(&format!("SELECT id, {} FROM word", word_rank("word.id")))?;
    for row in words.query_map([], |r| {
        Ok((r.get::<_, u32>(0)?, r.get::<_, Option<i64>>(1)?))
    })? {
        let (id, rank) = row?;
        entries.ids.insert(id);
        if let Some(rank) = rank {
            entries.rank.insert(id, rank);
        }
    }
    let mut kana = conn.prepare(
        "SELECT r.word_id, r.text, f.rank FROM reading r
         JOIN reading_frequency f ON f.reading_id = r.id",
    )?;
    for row in kana.query_map([], |r| {
        Ok((
            r.get::<_, u32>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, i64>(2)?,
        ))
    })? {
        let (id, text, rank) = row?;
        entries.kana_rank.insert((id, text), rank);
    }
    let mut senses = HashMap::new();
    let mut rows = conn.prepare("SELECT word_id, count(*) FROM sense GROUP BY word_id")?;
    for row in rows.query_map([], |r| Ok((r.get::<_, u32>(0)?, r.get::<_, u32>(1)?)))? {
        let (id, count) = row?;
        senses.insert(id, count);
    }
    Ok((entries, senses))
}

struct Args {
    content: PathBuf,
    tatoeba: PathBuf,
    out: PathBuf,
}

fn parse_args() -> Result<Args> {
    let mut args = std::env::args_os().skip(1);
    let (mut content, mut tatoeba, mut out) = (None, None, None);
    while let Some(flag) = args.next() {
        let slot = match flag.to_str() {
            Some("--content") => &mut content,
            Some("--tatoeba") => &mut tatoeba,
            Some("--out") => &mut out,
            _ => bail!("unknown argument {flag:?}\n{USAGE}"),
        };
        *slot = Some(PathBuf::from(
            args.next()
                .with_context(|| format!("{flag:?} needs a value"))?,
        ));
    }
    let need = |value: Option<PathBuf>, flag: &str| {
        value.with_context(|| format!("{flag} is missing\n{USAGE}"))
    };
    Ok(Args {
        content: need(content, "--content")?,
        tatoeba: need(tatoeba, "--tatoeba")?,
        out: need(out, "--out")?,
    })
}

/// The counts of the report of a build.
#[derive(Default)]
struct Counts {
    index_lines: usize,
    deleted: usize,
    sentences: usize,
    no_word: usize,
    words: usize,
    unparsed: usize,
    rules: HashMap<&'static str, usize>,
    unresolved: usize,
    senses_dropped: usize,
    forms_not_found: usize,
    checked: usize,
    furigana: usize,
    furigana_by_people: usize,
    furigana_mismatch: usize,
    untranslated: usize,
    translations: usize,
}

fn run(args: &Args) -> Result<()> {
    let version = args
        .tatoeba
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(|n| n.strip_prefix("tatoeba-"))
        .context("--tatoeba must be a folder named tatoeba-YYYY-MM-DD, as fetch-tatoeba.sh makes")?
        .to_owned();
    let (entries, senses) = load_entries(&args.content)?;
    let dir = &args.tatoeba;

    let mut japanese: HashMap<i64, (String, Option<String>)> = HashMap::new();
    lines(&dir.join("jpn_sentences_detailed.tsv"), |f| {
        if f.len() >= 4 {
            japanese.insert(f[0].parse()?, (f[2].to_owned(), author(f[3])));
        }
        Ok(())
    })?;
    let mut index: Vec<(i64, String)> = Vec::new();
    lines(&dir.join("jpn_indices.csv"), |f| {
        if f.len() >= 3 {
            index.push((f[0].parse()?, f[2].to_owned()));
        }
        Ok(())
    })?;
    index.sort_by_key(|(id, _)| *id);
    index.dedup_by_key(|(id, _)| *id);
    let indexed: HashSet<i64> = index.iter().map(|(id, _)| *id).collect();

    // The English translations of each sentence of the index, the oldest first: most often the
    // English of the Tanaka Corpus.
    let mut links: HashMap<i64, Vec<i64>> = HashMap::new();
    lines(&dir.join("jpn-eng_links.tsv"), |f| {
        if f.len() >= 2 {
            let (jpn, eng): (i64, i64) = (f[0].parse()?, f[1].parse()?);
            if indexed.contains(&jpn) {
                links.entry(jpn).or_default().push(eng);
            }
        }
        Ok(())
    })?;
    let wanted: HashSet<i64> = links.values().flatten().copied().collect();
    let mut english: HashMap<i64, (String, Option<String>)> = HashMap::new();
    lines(&dir.join("eng_sentences_detailed.tsv"), |f| {
        if f.len() >= 4 {
            let id: i64 = f[0].parse()?;
            if wanted.contains(&id) {
                english.insert(id, (f[2].to_owned(), author(f[3])));
            }
        }
        Ok(())
    })?;
    let translations: HashMap<i64, Vec<&(String, Option<String>)>> = links
        .into_iter()
        .map(|(jpn, mut engs)| {
            engs.sort();
            engs.dedup();
            (
                jpn,
                engs.iter()
                    .filter_map(|eng| english.get(eng))
                    .collect::<Vec<_>>(),
            )
        })
        .filter(|(_, found)| !found.is_empty())
        .collect();

    let out_dir = &args.out;
    fs::create_dir_all(out_dir).with_context(|| format!("creating {}", out_dir.display()))?;
    let path = out_dir.join("tatoeba.db");
    let partial = out_dir.join("tatoeba.db.tmp");
    let _ = fs::remove_file(&partial);
    let mut conn = Connection::open(&partial)?;
    conn.execute_batch(CREATE_BUNDLE_TABLES)?;
    let tx = conn.transaction()?;
    tx.execute(
        "INSERT INTO bundle VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'core')",
        params![
            BUNDLE_ID,
            TITLE,
            version,
            LICENCE,
            ATTRIBUTION,
            URL,
            SENTENCE_URL
        ],
    )?;

    let mut counts = Counts {
        index_lines: index.len(),
        ..Counts::default()
    };
    // The furigana of each sentence, if they spell the sentence, and whether a person wrote them.
    let mut furigana: HashMap<i64, (String, bool)> = HashMap::new();
    lines(&dir.join("jpn_transcriptions.tsv"), |f| {
        if f.len() < 5 || f[2] != "Hrkt" {
            return Ok(());
        }
        let id: i64 = f[0].parse()?;
        let Some((text, _)) = japanese.get(&id) else {
            return Ok(());
        };
        let spells = furigana_parts(f[4]).is_some_and(|parts| {
            parts.iter().map(|p| p.text.as_str()).collect::<String>() == *text
        });
        if spells {
            furigana.insert(id, (f[4].to_owned(), author(f[3]).is_some()));
        } else {
            // The furigana are in another format, or the sentence changed after them.
            counts.furigana_mismatch += 1;
        }
        Ok(())
    })?;

    {
        let mut sentence = tx.prepare("INSERT INTO sentence VALUES (?1, ?2, ?3, ?4)")?;
        let mut translation =
            tx.prepare("INSERT INTO translation VALUES (?1, ?2, 'eng', ?3, ?4)")?;
        let mut sentence_word =
            tx.prepare("INSERT INTO sentence_word VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)")?;
        for (id, line) in &index {
            let Some((text, owner)) = japanese.get(id) else {
                counts.deleted += 1;
                continue;
            };
            // A sentence is an example for a learner only with its English.
            let Some(english) = translations.get(id) else {
                counts.untranslated += 1;
                continue;
            };
            let mut rows = Vec::new();
            let mut cursor = 0;
            for raw in line.split_whitespace() {
                counts.words += 1;
                let Some(word) = parse_word(raw) else {
                    counts.unparsed += 1;
                    continue;
                };
                let Some((word_id, rule)) = entries.resolve(&word) else {
                    counts.unresolved += 1;
                    continue;
                };
                *counts
                    .rules
                    .entry(match rule {
                        Rule::Direct => "direct",
                        Rule::FirstForm => "first form",
                        Rule::MostFrequent => "most frequent",
                    })
                    .or_default() += 1;
                let sense = word.sense.filter(|&s| {
                    let fits = s >= 1 && s <= senses.get(&word_id).copied().unwrap_or(0);
                    if !fits {
                        counts.senses_dropped += 1;
                    }
                    fits
                });
                let span = word.find_in(text, cursor);
                match span {
                    Some((_, end)) => cursor = end,
                    None => counts.forms_not_found += 1,
                }
                counts.checked += usize::from(word.checked);
                rows.push((word_id, sense, span, word.checked));
            }
            if rows.is_empty() {
                counts.no_word += 1;
                continue;
            }
            let (furigana, by_person) = match furigana.get(id) {
                Some((text, by_person)) => (Some(text.as_str()), *by_person),
                None => (None, false),
            };
            counts.furigana += usize::from(furigana.is_some());
            counts.furigana_by_people += usize::from(by_person);
            sentence.execute(params![id, text, furigana, owner])?;
            for (position, (text, owner)) in (1..).zip(english) {
                translation.execute(params![id, position, text, owner])?;
                counts.translations += 1;
            }
            for (position, (word_id, sense, span, checked)) in rows.into_iter().enumerate() {
                sentence_word.execute(params![
                    word_id,
                    id,
                    position as i64 + 1,
                    sense,
                    span.map(|s| s.0 as i64),
                    span.map(|s| s.1 as i64),
                    checked,
                ])?;
            }
            counts.sentences += 1;
        }
    }

    tx.commit()?;
    conn.pragma_update(None, "user_version", BUNDLE_SCHEMA_VERSION)?;
    conn.pragma_update(None, "application_id", BUNDLE_APPLICATION_ID)?;
    conn.execute_batch("ANALYZE; VACUUM;")?;
    drop(conn);
    fs::rename(&partial, &path).with_context(|| format!("writing {}", path.display()))?;

    let report = report(&version, &counts);
    let report_path = out_dir.join("tatoeba-report.txt");
    fs::write(&report_path, &report)
        .with_context(|| format!("writing {}", report_path.display()))?;
    print!("{report}");
    eprintln!("wrote {} and {}", path.display(), report_path.display());
    Ok(())
}

fn report(version: &str, c: &Counts) -> String {
    let percent = |part: usize, whole: usize| 100.0 * part as f64 / whole.max(1) as f64;
    let resolved: usize = c.rules.values().sum();
    let mut out = String::new();
    let _ = writeln!(out, "Tatoeba bundle, export of {version}\n");
    let _ = writeln!(
        out,
        "Lines of the Japanese index        {:>9}",
        c.index_lines
    );
    let _ = writeln!(out, "  for deleted sentences            {:>9}", c.deleted);
    let _ = writeln!(
        out,
        "  with no English translation      {:>9}",
        c.untranslated
    );
    let _ = writeln!(out, "  with no word that resolves       {:>9}", c.no_word);
    let _ = writeln!(out, "Sentences in the bundle            {:>9}", c.sentences);
    let _ = writeln!(
        out,
        "  English translations             {:>9}",
        c.translations
    );
    let _ = writeln!(
        out,
        "  with furigana                    {:>9} ({:.1}%), {} by a person",
        c.furigana,
        percent(c.furigana, c.sentences),
        c.furigana_by_people
    );
    let _ = writeln!(
        out,
        "Furigana that do not spell their sentence {:>3}",
        c.furigana_mismatch
    );
    let _ = writeln!(out, "Words of the index                 {:>9}", c.words);
    let _ = writeln!(out, "  in another format                {:>9}", c.unparsed);
    let _ = writeln!(
        out,
        "  with no entry, or several        {:>9} ({:.2}%)",
        c.unresolved,
        percent(c.unresolved, c.words)
    );
    let _ = writeln!(out, "  linked to an entry               {:>9}", resolved);
    for rule in ["direct", "first form", "most frequent"] {
        let n = c.rules.get(rule).copied().unwrap_or(0);
        let _ = writeln!(
            out,
            "    by {rule:<28}{n:>9} ({:.2}%)",
            percent(n, resolved)
        );
    }
    let _ = writeln!(out, "  marked as good examples (~)      {:>9}", c.checked);
    let _ = writeln!(
        out,
        "  sense numbers past the last sense {:>8}",
        c.senses_dropped
    );
    let _ = writeln!(
        out,
        "  forms not found in the sentence  {:>9}",
        c.forms_not_found
    );
    out
}

fn main() -> ExitCode {
    match parse_args().and_then(|args| run(&args)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("tatoeba: {error:#}");
            ExitCode::FAILURE
        }
    }
}
