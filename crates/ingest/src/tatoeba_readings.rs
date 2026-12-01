//! Stage 11 reads how the sentences of Tatoeba read their words: the furigana that a person
//! checked, over the words that the Japanese index links to JMdict. The automatic furigana are
//! left out: they read 日本 as にっぽん and 一人 as いちにん far more often than people do.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::Path;

use anyhow::{Context, Result};
use jpdag::dictionary::furigana_parts;
use jpdag::kana::to_hiragana;
use jpdag::tatoeba_index::{Entries, parse_word};

use crate::words::EntryRows;

/// How many times the checked furigana read each reading, by reading id, and what the build
/// report says about them.
#[derive(Debug, Default)]
pub struct TatoebaReadings {
    pub counts: HashMap<u32, u32>,
    /// Sentences of the index whose furigana a person checked.
    pub sentences: usize,
    /// Words of those sentences whose furigana give a reading of their entry.
    pub words: usize,
}

/// The entries of `entries`, to resolve the words of the index. The rank of a word is its best
/// rank of Jiten: of 1 of its written forms (`form_ranks`), or in kana where the kana rank counts
/// (`counting_kana_ranks`). `kana_ranks` are all the kana ranks, as (reading_id, rank).
pub fn index_entries(
    entries: &EntryRows,
    form_ranks: &[(u32, u32)],
    kana_ranks: &[(u32, u32)],
    counting_kana_ranks: &[(u32, u32)],
) -> Entries {
    let mut index = Entries::default();
    let mut forms: Vec<_> = entries.written_forms.iter().collect();
    forms.sort_by_key(|f| (f.word_id, f.position));
    let mut word_of_form = HashMap::new();
    for form in forms {
        word_of_form.insert(form.id, form.word_id);
        index
            .by_form
            .entry(form.text.clone())
            .or_default()
            .push(form.word_id);
        index
            .forms
            .entry(form.word_id)
            .or_default()
            .push(form.text.clone());
    }
    let mut readings: Vec<_> = entries.readings.iter().collect();
    readings.sort_by_key(|r| (r.word_id, r.position));
    let mut reading_of = HashMap::new();
    for reading in readings {
        reading_of.insert(reading.id, (reading.word_id, reading.text.clone()));
        index
            .by_reading
            .entry(reading.text.clone())
            .or_default()
            .push(reading.word_id);
        index
            .readings
            .entry(reading.word_id)
            .or_default()
            .push(reading.text.clone());
    }
    index.ids = entries.words.iter().copied().collect();
    let mut keep = |word_id: u32, rank: u32| {
        let best = index.rank.entry(word_id).or_insert(i64::from(rank));
        *best = (*best).min(i64::from(rank));
    };
    for &(form_id, rank) in form_ranks {
        if let Some(&word_id) = word_of_form.get(&form_id) {
            keep(word_id, rank);
        }
    }
    for &(reading_id, rank) in counting_kana_ranks {
        if let Some(&(word_id, _)) = reading_of.get(&reading_id) {
            keep(word_id, rank);
        }
    }
    for &(reading_id, rank) in kana_ranks {
        if let Some((word_id, text)) = reading_of.get(&reading_id) {
            index
                .kana_rank
                .insert((*word_id, text.clone()), i64::from(rank));
        }
    }
    index
}

/// Counts the readings of the words of the index in the sentences of the export in `dir` whose
/// furigana a person checked.
pub fn read(dir: &Path, entries: &EntryRows, index: &Entries) -> Result<TatoebaReadings> {
    let mut texts: HashMap<i64, String> = HashMap::new();
    lines(&dir.join("jpn_sentences_detailed.tsv"), |f| {
        if f.len() >= 3 {
            texts.insert(f[0].parse()?, f[2].to_owned());
        }
        Ok(())
    })?;
    // The checked furigana of each sentence, if they spell the sentence.
    let mut furigana: HashMap<i64, String> = HashMap::new();
    lines(&dir.join("jpn_transcriptions.tsv"), |f| {
        if f.len() < 5 || f[2] != "Hrkt" || author(f[3]).is_none() {
            return Ok(());
        }
        let id: i64 = f[0].parse()?;
        let spells = texts.get(&id).is_some_and(|text| {
            furigana_parts(f[4]).is_some_and(|parts| {
                parts.iter().map(|p| p.text.as_str()).collect::<String>() == *text
            })
        });
        if spells {
            furigana.insert(id, f[4].to_owned());
        }
        Ok(())
    })?;

    let mut ids_of: HashMap<u32, Vec<(u32, &str)>> = HashMap::new();
    for reading in &entries.readings {
        ids_of
            .entry(reading.word_id)
            .or_default()
            .push((reading.id, &reading.text));
    }
    let mut result = TatoebaReadings::default();
    let mut seen = HashSet::new();
    lines(&dir.join("jpn_indices.csv"), |f| {
        if f.len() < 3 {
            return Ok(());
        }
        let id: i64 = f[0].parse()?;
        let (Some(text), Some(furigana)) = (texts.get(&id), furigana.get(&id)) else {
            return Ok(());
        };
        // An export can give a sentence 2 lines of the index: the first counts.
        if !seen.insert(id) {
            return Ok(());
        }
        result.sentences += 1;
        let readings = span_readings(furigana);
        let mut cursor = 0;
        for raw in f[2].split_whitespace() {
            let Some(word) = parse_word(raw) else {
                continue;
            };
            let Some(word_id) = index.resolve(&word) else {
                continue;
            };
            let Some((start, end)) = word.find_in(text, cursor) else {
                continue;
            };
            cursor = end;
            let Some(read) = reading_at(&readings, start, end) else {
                continue;
            };
            let surface: String = text.chars().skip(start).take(end - start).collect();
            let candidates = ids_of.get(&word_id).map_or(&[][..], Vec::as_slice);
            if let Some(reading_id) = match_reading(candidates, &surface, &read) {
                *result.counts.entry(reading_id).or_default() += 1;
                result.words += 1;
            }
        }
        Ok(())
    })?;
    Ok(result)
}

/// Reads the lines of a TSV file of Tatoeba, and gives the fields of each.
fn lines(path: &Path, mut each: impl FnMut(Vec<&str>) -> Result<()>) -> Result<()> {
    let file = fs::File::open(path).with_context(|| format!("opening {}", path.display()))?;
    for (number, line) in BufReader::new(file).lines().enumerate() {
        let line = line.with_context(|| format!("line {} of {}", number + 1, path.display()))?;
        each(line.split('\t').collect())
            .with_context(|| format!("line {} of {}", number + 1, path.display()))?;
    }
    Ok(())
}

fn author(name: &str) -> Option<String> {
    (!name.is_empty() && name != "\\N").then(|| name.to_owned())
}

/// The parts of a sentence with furigana, each as (start, end, kana) in characters. A part with
/// no furigana reads as its text.
fn span_readings(furigana: &str) -> Vec<(usize, usize, String)> {
    let mut parts = Vec::new();
    let mut position = 0;
    for part in furigana_parts(furigana).unwrap_or_default() {
        match part.kana {
            Some(kana) => {
                let length = part.text.chars().count();
                parts.push((position, position + length, kana));
                position += length;
            }
            // Text with no furigana reads as itself, 1 character at a time, so a word can end in
            // it: 行った ends in the middle of った。.
            None => {
                for c in part.text.chars() {
                    parts.push((position, position + 1, c.to_string()));
                    position += 1;
                }
            }
        }
    }
    parts
}

/// The reading of the characters `start..end`, or `None` if a part with furigana crosses an edge:
/// its kana cannot be split between the word and the text beside it.
fn reading_at(parts: &[(usize, usize, String)], start: usize, end: usize) -> Option<String> {
    let mut reading = String::new();
    for (from, to, kana) in parts {
        if *from >= start && *to <= end {
            reading.push_str(kana);
        } else if *from < end && *to > start {
            return None;
        }
    }
    (!reading.is_empty()).then_some(reading)
}

/// The reading of an entry, among `readings` as (id, text), that the word `surface` read as
/// `read` is. The same text wins, then the same text in hiragana. A word that the sentence
/// inflects (行った of 行く) has the reading that it starts with, but for its last kana; of 2 such
/// readings, the longer wins, and a tie gives none.
fn match_reading(readings: &[(u32, &str)], surface: &str, read: &str) -> Option<u32> {
    if let Some(&(id, _)) = readings.iter().find(|(_, text)| *text == read) {
        return Some(id);
    }
    let read = to_hiragana(read);
    if let Some(&(id, _)) = readings.iter().find(|(_, text)| to_hiragana(text) == read) {
        return Some(id);
    }
    if surface.chars().count() < 2 {
        return None;
    }
    let mut stems: Vec<(usize, u32)> = readings
        .iter()
        .filter_map(|&(id, text)| {
            let text = to_hiragana(text);
            let (last, _) = text.char_indices().last()?;
            let stem = &text[..last];
            (!stem.is_empty() && read.starts_with(stem)).then(|| (stem.chars().count(), id))
        })
        .collect();
    stems.sort_by_key(|&(length, _)| std::cmp::Reverse(length));
    match stems.as_slice() {
        [(length, id), rest @ ..] if rest.first().is_none_or(|(next, _)| next < length) => {
            Some(*id)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::words::{ReadingRow, WrittenFormRow};

    #[test]
    fn a_word_reads_its_parts() {
        let parts = span_readings("[明日|あした]は[行|い]った。");
        assert_eq!(reading_at(&parts, 0, 2).as_deref(), Some("あした"));
        assert_eq!(reading_at(&parts, 3, 6).as_deref(), Some("いった"));
        // A run of kanji with 1 reading cannot be split.
        assert_eq!(reading_at(&parts, 0, 1), None);
    }

    #[test]
    fn a_reading_matches_its_entry() {
        let readings = [(1, "いく"), (2, "ゆく")];
        assert_eq!(match_reading(&readings, "行く", "いく"), Some(1));
        assert_eq!(match_reading(&readings, "行った", "いった"), Some(1));
        assert_eq!(match_reading(&readings, "行った", "おこなった"), None);
        // The same text wins over the same text in hiragana: トリ is not とり.
        let bird = [(1, "とり"), (2, "トリ")];
        assert_eq!(match_reading(&bird, "トリ", "トリ"), Some(2));
        assert_eq!(match_reading(&bird, "鳥", "とり"), Some(1));
    }

    #[test]
    fn counts_the_checked_furigana_alone() {
        let dir =
            std::env::temp_dir().join(format!("ingest-tatoeba-readings-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let write = |name: &str, text: &str| fs::write(dir.join(name), text).unwrap();
        write(
            "jpn_sentences_detailed.tsv",
            "1\tjpn\t日本に行く。\ta\t\\N\t\\N\n2\tjpn\t日本だ。\ta\t\\N\t\\N\n",
        );
        write(
            "jpn_transcriptions.tsv",
            "1\tjpn\tHrkt\tsmall_snow\t[日本|に|ほん]に[行|い]く。\n\
             2\tjpn\tHrkt\t\\N\t[日本|にっ|ぽん]だ。\n",
        );
        write("jpn_indices.csv", "1\t-1\t日本 行く\n2\t-1\t日本\n");
        let form = |id, word_id, text: &str| WrittenFormRow {
            id,
            word_id,
            position: 1,
            text: text.into(),
        };
        let reading = |id, word_id, position, text: &str| ReadingRow {
            id,
            word_id,
            position,
            text: text.into(),
            no_kanji: false,
        };
        let rows = EntryRows {
            words: vec![10, 20],
            written_forms: vec![form(1, 10, "日本"), form(2, 20, "行く")],
            readings: vec![
                reading(1, 10, 1, "にほん"),
                reading(2, 10, 2, "にっぽん"),
                reading(3, 20, 1, "いく"),
            ],
            ..EntryRows::default()
        };
        let index = index_entries(&rows, &[], &[], &[]);
        let found = read(&dir, &rows, &index).unwrap();
        fs::remove_dir_all(&dir).unwrap();
        // Sentence 2 has the automatic furigana, so にっぽん has no count.
        assert_eq!(found.counts, HashMap::from([(1, 1), (3, 1)]));
        assert_eq!((found.sentences, found.words), (1, 2));
    }
}
