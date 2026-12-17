//! Sentence bundles: databases of example sentences beside `content.db`, as `Docs/bundle-design.md`
//! gives them. Each bundle has a connection of its own, so there is no limit to their number, as
//! `ATTACH` has; a query runs once in each bundle, and the results merge.

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::path::Path;

use rusqlite::{Connection, ErrorCode};
use serde::Deserialize;

use super::{
    Dictionary, Error, FuriganaPart, WordSummary, open_read_only, row, rows, sql_count, word_rank,
};
use crate::kana::is_kana;
use crate::schema::{BUNDLE_APPLICATION_ID, BUNDLE_SCHEMA_VERSION};

/// How many times the cost of the card's own word the unseen words of a sentence can cost, for
/// [`Dictionary::card_sentence`] to choose it.
pub const SENTENCE_BUDGET: f64 = 2.0;

/// The rank that an unseen word with no rank costs as, in [`Dictionary::card_sentence`]: past the
/// last rank, which is about 160,000.
const UNRANKED: u32 = 200_000;

/// How many of the shortest sentences of a word each bundle gives to choose the sentence of a
/// card from.
const CARD_SENTENCES: usize = 400;

/// A sentence of a card, with its bundle and its cost, as [`Dictionary::card_sentence`] ranks it.
struct Ranked<'a> {
    bundle: &'a Attached,
    row: SentenceRow,
    cost: f64,
}

/// The `bundle` row of an attached bundle.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct BundleInfo {
    pub id: String,
    pub title: String,
    pub version: String,
    pub licence: String,
    pub attribution: String,
    pub url: Option<String>,
    /// The page of a sentence, with `{id}` for its id.
    pub sentence_url: Option<String>,
    pub role: BundleRole,
}

/// What a bundle is for, in the choice of the sentence of a card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BundleRole {
    /// Sentences of as many words as it can, such as Tatoeba.
    Core,
    /// Sentences that the user chose to study with, such as those of a show: a card takes one of
    /// them before the sentences of a core bundle.
    Supplementary,
}

/// A word of the sentences of a bundle, as they write it, and how many times it comes so.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct BundleWord {
    pub word_id: u32,
    /// The characters of the sentences that the word covers, or `None` where the bundle did not
    /// find them.
    pub text: Option<String>,
    pub count: u32,
}

/// A bundle that the dictionary attached, and its connection.
pub(super) struct Attached {
    pub(super) conn: Connection,
    info: BundleInfo,
}

/// An example sentence of a word.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sentence {
    /// The id of the bundle of the sentence.
    pub bundle: String,
    /// The id of the sentence in its bundle.
    pub id: i64,
    pub text: String,
    /// The sentence in parts, with furigana on the parts with kanji. A sentence with no furigana
    /// is 1 part with no kana.
    pub furigana: Vec<FuriganaPart>,
    pub translations: Vec<Translation>,
    pub author: Option<String>,
    pub url: Option<String>,
    /// Whether a person marked the sentence as a good example of the word.
    pub checked: bool,
    /// The characters of `text` that the word covers, if the bundle found them.
    pub word_start: Option<u32>,
    pub word_end: Option<u32>,
    /// The words of the sentence whose characters the bundle found, in the order of the text, the
    /// word of the query among them. A word that overlaps the word before it is left out.
    pub words: Vec<SentenceWord>,
    /// The proper names of the sentence, as the characters of `text` that each covers, in the
    /// order of the text.
    pub names: Vec<NameSpan>,
}

/// The characters `start..end` of a sentence that a proper name covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct NameSpan {
    pub start: u32,
    pub end: u32,
}

/// A word of a sentence: the characters `start..end` of the text, and the word they are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SentenceWord {
    pub start: u32,
    pub end: u32,
    pub word: WordSummary,
}

#[derive(Deserialize)]
struct WordRow {
    word_id: u32,
    start: u32,
    end: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Translation {
    pub language: String,
    pub text: String,
    pub author: Option<String>,
}

#[derive(Clone, Deserialize)]
struct SentenceRow {
    id: i64,
    text: String,
    furigana: Option<String>,
    author: Option<String>,
    checked: bool,
    start: Option<u32>,
    end: Option<u32>,
}

/// The characters of `text` that have the spelling of a card, as (start, end). The word of the
/// sentence must start with the spelling up to its last character that is not kana: 行った has
/// 行く, by 行. A spelling in kana must start the same, but for its last kana, and the word must be
/// in kana: とり is not in 鳥, nor in トリ. A sentence with no characters for its word gives the
/// first place of that start in the text.
fn spelling_span(
    text: &str,
    start: Option<u32>,
    end: Option<u32>,
    spelling: &str,
) -> Option<(u32, u32)> {
    let stem = match spelling.char_indices().rfind(|&(_, c)| !is_kana(c)) {
        Some((i, c)) => &spelling[..i + c.len_utf8()],
        None => match spelling.char_indices().last() {
            Some((i, _)) if i > 0 => &spelling[..i],
            _ => spelling,
        },
    };
    let in_kana = stem.chars().all(is_kana);
    let chars: Vec<char> = text.chars().collect();
    if let (Some(start), Some(end)) = (start, end)
        && start < end
        && end as usize <= chars.len()
    {
        let word: String = chars[start as usize..end as usize].iter().collect();
        let matches = word.starts_with(stem) && (!in_kana || word.chars().all(is_kana));
        return matches.then_some((start, end));
    }
    let at = text.find(stem)?;
    let start = text[..at].chars().count() as u32;
    Some((start, start + stem.chars().count() as u32))
}

/// Whether the characters `text` of a sentence can be the spelling `spelling` of a card, as
/// [`Dictionary::card_sentence`] matches them: a conjugated verb matches its dictionary form.
pub(crate) fn spelling_matches(text: &str, spelling: &str) -> bool {
    let length = text.chars().count() as u32;
    spelling_span(text, Some(0), Some(length), spelling).is_some()
}

/// The parts of a sentence with furigana, as a bundle writes it: `[場所|ば|しょ]とかある？`. A
/// bracket gives a run of kanji, then the reading of each kanji, or 1 reading for all of them; the
/// text outside the brackets has no furigana. Gives `None` for text in another format.
pub fn furigana_parts(furigana: &str) -> Option<Vec<FuriganaPart>> {
    let mut parts = Vec::new();
    let mut rest = furigana;
    while !rest.is_empty() {
        let Some(open) = rest.find('[') else {
            parts.push(FuriganaPart {
                text: rest.to_owned(),
                kana: None,
            });
            break;
        };
        if open > 0 {
            parts.push(FuriganaPart {
                text: rest[..open].to_owned(),
                kana: None,
            });
        }
        let close = open + rest[open..].find(']')?;
        let mut fields = rest[open + 1..close].split('|');
        let base = fields.next()?;
        let readings: Vec<&str> = fields.collect();
        let chars: Vec<char> = base.chars().collect();
        if readings.is_empty() || chars.is_empty() {
            return None;
        }
        let kana = |r: &str| (!r.is_empty()).then(|| r.to_owned());
        if readings.len() == chars.len() {
            for (c, reading) in chars.iter().zip(&readings) {
                parts.push(FuriganaPart {
                    text: c.to_string(),
                    kana: kana(reading),
                });
            }
        } else {
            parts.push(FuriganaPart {
                text: base.to_owned(),
                kana: kana(&readings.concat()),
            });
        }
        rest = &rest[close + 1..];
    }
    Some(parts)
}

/// The `bundle` row of the bundle of `conn`, after the checks of its kind and version.
fn bundle_info(conn: &Connection, path: &Path) -> Result<BundleInfo, Error> {
    let not_a_bundle = || Error::NotABundle(path.display().to_string());
    let pragma = |name: &str| -> Result<i32, Error> {
        match conn.pragma_query_value(None, name, |row| row.get(0)) {
            Err(e) if e.sqlite_error_code() == Some(ErrorCode::NotADatabase) => Err(not_a_bundle()),
            value => Ok(value?),
        }
    };
    if pragma("application_id")? != BUNDLE_APPLICATION_ID {
        return Err(not_a_bundle());
    }
    let found = pragma("user_version")?;
    if found != BUNDLE_SCHEMA_VERSION {
        return Err(Error::BundleSchemaVersion {
            found,
            expected: BUNDLE_SCHEMA_VERSION,
        });
    }
    let infos: Vec<BundleInfo> = rows(
        conn,
        "SELECT id, title, version, licence, attribution, url, sentence_url, role
         FROM bundle LIMIT 2",
        [],
    )?;
    let [info] = <[BundleInfo; 1]>::try_from(infos).map_err(|_| not_a_bundle())?;
    Ok(info)
}

impl Dictionary {
    /// Attaches the sentence bundle at `path`, read-only, and gives its `bundle` row. A file that
    /// is not a bundle, a bundle of another schema version, or a second bundle with the same id
    /// gives an error, and stays detached.
    pub fn attach_bundle(&mut self, path: &Path) -> Result<BundleInfo, Error> {
        let conn = open_read_only(path)?;
        let info = bundle_info(&conn, path)?;
        if self.bundles.iter().any(|b| b.info.id == info.id) {
            return Err(Error::DuplicateBundle(info.id));
        }
        self.bundles.push(Attached {
            conn,
            info: info.clone(),
        });
        Ok(info)
    }

    /// The `bundle` row of the sentence bundle at `path`, which stays detached. A file that is not a
    /// bundle, or a bundle of another schema version, gives an error.
    pub fn read_bundle(path: &Path) -> Result<BundleInfo, Error> {
        bundle_info(&open_read_only(path)?, path)
    }

    /// Detaches the bundle with the id `id`, so its sentences leave the dictionary.
    pub fn detach_bundle(&mut self, id: &str) -> Result<(), Error> {
        let Some(index) = self.bundles.iter().position(|b| b.info.id == id) else {
            return Err(Error::NoBundle(id.to_owned()));
        };
        self.bundles.remove(index);
        Ok(())
    }

    /// The bundles that the dictionary attached, in the order of attachment.
    pub fn bundles(&self) -> Vec<BundleInfo> {
        self.bundles.iter().map(|b| b.info.clone()).collect()
    }

    /// The number of sentences of the bundle with the id `id`, if it is attached.
    pub fn bundle_size(&self, id: &str) -> Result<Option<u32>, Error> {
        match self.bundles.iter().find(|b| b.info.id == id) {
            Some(b) => row(&b.conn, "SELECT count(*) FROM sentence", []),
            None => Ok(None),
        }
    }

    /// What the words of the bundle with the id `id` were made from, if it is attached: its
    /// version, and its numbers of sentences and of words. It changes whenever its words do, as a
    /// content pack that the app builds again on the same day keeps its version.
    pub fn bundle_fingerprint(&self, id: &str) -> Result<Option<String>, Error> {
        let Some(bundle) = self.bundles.iter().find(|b| b.info.id == id) else {
            return Ok(None);
        };
        let counts: Option<(u32, u32, Option<i64>)> = row(
            &bundle.conn,
            "SELECT (SELECT count(*) FROM sentence), (SELECT count(*) FROM sentence_word),
                    (SELECT max(id) FROM sentence)",
            [],
        )?;
        let (sentences, words, last) = counts.unwrap_or_default();
        Ok(Some(format!(
            "{} {sentences} {words} {}",
            bundle.info.version,
            last.unwrap_or(0)
        )))
    }

    /// The words of the sentences of the bundle with the id `id`, if it is attached: each word
    /// with the characters that it covers, and the number of times that it comes so.
    pub fn bundle_words(&self, id: &str) -> Result<Option<Vec<BundleWord>>, Error> {
        let Some(bundle) = self.bundles.iter().find(|b| b.info.id == id) else {
            return Ok(None);
        };
        let words = rows(
            &bundle.conn,
            "SELECT w.word_id,
               CASE WHEN w.start IS NOT NULL AND w.end > w.start
                    THEN substr(s.text, w.start + 1, w.end - w.start) END AS text,
               count(*) AS count
             FROM sentence_word w JOIN sentence s ON s.id = w.sentence_id
             GROUP BY w.word_id, text",
            [],
        )?;
        Ok(Some(words))
    }

    /// The number of example sentences of the word `word_id` in all the bundles: the number of
    /// sentences that [`Dictionary::sentences`] gives over all its pages.
    pub fn sentence_count(&self, word_id: u32) -> Result<u32, Error> {
        let mut count = 0;
        for bundle in &self.bundles {
            let found: Option<u32> = row(
                &bundle.conn,
                "SELECT count(DISTINCT sentence_id) FROM sentence_word WHERE word_id = ?1",
                [word_id],
            )?;
            count += found.unwrap_or(0);
        }
        Ok(count)
    }

    /// The example sentences of the word `word_id` in all the bundles, `limit` at most after the
    /// first `offset`, the shorter first. A sentence that has the word twice comes once. Each bundle gives its first `offset + limit`,
    /// so the pages of the merged order do not overlap.
    pub fn sentences(
        &self,
        word_id: u32,
        offset: usize,
        limit: usize,
    ) -> Result<Vec<Sentence>, Error> {
        let mut found = Vec::new();
        for (order, bundle) in self.bundles.iter().enumerate() {
            let rows: Vec<SentenceRow> = rows(
                &bundle.conn,
                "SELECT s.id, s.text, s.furigana, s.author, w.checked, w.start, w.end
                     FROM sentence_word w JOIN sentence s ON s.id = w.sentence_id
                     WHERE w.word_id = ?1 AND NOT EXISTS (
                       SELECT 1 FROM sentence_word o
                       WHERE o.word_id = w.word_id AND o.sentence_id = w.sentence_id
                         AND o.position < w.position)
                     ORDER BY length(s.text), s.id
                     LIMIT ?2",
                (word_id, sql_count(offset.saturating_add(limit))),
            )?;
            for row in rows {
                found.push((order, bundle, row));
            }
        }
        found.sort_by_key(|(order, _, row)| (row.text.chars().count(), *order, row.id));
        let found: Vec<_> = found.into_iter().skip(offset).take(limit).collect();
        let mut sentences = Vec::with_capacity(found.len());
        // A word can come in several sentences: its summary is made once.
        let mut summaries: HashMap<u32, Option<WordSummary>> = HashMap::new();
        for (_, bundle, row) in found {
            sentences.push(self.build(bundle, row, &mut summaries)?);
        }
        Ok(sentences)
    }

    /// A sentence of the word `word_id` that has the spelling `spelling` of a card, or `None` if
    /// the bundles have none. The sentence covers the spelling at `word_start..word_end`.
    ///
    /// The choice is among the sentences whose cost is within the budget: [`SENTENCE_BUDGET`]
    /// times the cost of the card's word. A rare word has a bigger budget than a common one, as it
    /// has fewer sentences. Within the budget, the choice is among the first of these that has a
    /// sentence: those not in `avoid`, as (bundle, sentence id), of a supplementary bundle; those
    /// not in `avoid`; those of a supplementary bundle; all of them. So a sentence shown lately
    /// comes again before one that costs more than the budget. If no sentence is within the
    /// budget, the choice is among the cheapest. `seed` makes the choice.
    ///
    /// The cost of a sentence is that of its other words that the user has not seen: `familiar`
    /// holds the entries that the user has a card of or marked known. A word costs
    /// [`word_cost`] of its rank, so 1 rare word costs more than 1 common one, and each unseen
    /// word adds to it. With no `familiar`, every sentence costs nothing.
    ///
    /// The sentences of `exclude`, as (bundle, sentence id), are never the choice: the user flagged
    /// them for the card (`User::flag_sentence`). With no other sentence, the card has none.
    pub fn card_sentence(
        &self,
        word_id: u32,
        spelling: &str,
        avoid: &[(String, i64)],
        exclude: &[(String, i64)],
        familiar: Option<&HashSet<u32>>,
        seed: u64,
    ) -> Result<Option<Sentence>, Error> {
        let mut ranked = self.ranked_card_sentences(word_id, spelling, familiar, seed)?;
        ranked.retain(|r| {
            !exclude
                .iter()
                .any(|(id, s)| *id == r.bundle.info.id && *s == r.row.id)
        });
        let Some(cheapest) = ranked.first().map(|r| r.cost) else {
            return Ok(None);
        };
        let budget = SENTENCE_BUDGET * self.word_cost_of(word_id)?;
        let fresh = |r: &Ranked| {
            !avoid
                .iter()
                .any(|(id, s)| *id == r.bundle.info.id && *s == r.row.id)
        };
        let supplementary = |r: &Ranked| r.bundle.info.role == BundleRole::Supplementary;
        let tiers: [&dyn Fn(&Ranked) -> bool; 4] = [
            &|r| fresh(r) && supplementary(r),
            &fresh,
            &supplementary,
            &|_| true,
        ];
        let within: Vec<usize> = (0..ranked.len())
            .filter(|&i| ranked[i].cost <= budget)
            .collect();
        let choices: Vec<usize> = tiers
            .iter()
            .map(|keep| {
                within
                    .iter()
                    .copied()
                    .filter(|&i| keep(&ranked[i]))
                    .collect::<Vec<_>>()
            })
            .find(|choices| !choices.is_empty())
            .unwrap_or_else(|| {
                (0..ranked.len())
                    .take_while(|&i| ranked[i].cost == cheapest)
                    .collect()
            });
        let chosen = choices[(seed % choices.len() as u64) as usize];
        let Ranked { bundle, row, .. } = ranked
            .into_iter()
            .nth(chosen)
            .expect("the choice is among the ranked sentences");
        Ok(Some(self.build(bundle, row, &mut HashMap::new())?))
    }

    /// The sentences of a card, as [`Dictionary::card_sentence`] ranks them, each as its sentence
    /// id and its cost.
    #[cfg(test)]
    pub(crate) fn card_sentence_costs(
        &self,
        word_id: u32,
        spelling: &str,
        familiar: Option<&HashSet<u32>>,
        seed: u64,
    ) -> Result<Vec<(i64, f64)>, Error> {
        Ok(self
            .ranked_card_sentences(word_id, spelling, familiar, seed)?
            .into_iter()
            .map(|r| (r.row.id, r.cost))
            .collect())
    }

    /// The cost of the word `word_id`, from its rank.
    fn word_cost_of(&self, word_id: u32) -> Result<f64, Error> {
        let rank: Option<(Option<u32>,)> =
            self.row(&format!("SELECT {}", word_rank("?1")), [word_id])?;
        Ok(word_cost(rank.and_then(|(rank,)| rank)))
    }

    /// The sentences of a card, each with its bundle, its cost, and the span of the spelling as
    /// its word, the cheaper first, then in an order that `seed` gives.
    fn ranked_card_sentences(
        &self,
        word_id: u32,
        spelling: &str,
        familiar: Option<&HashSet<u32>>,
        seed: u64,
    ) -> Result<Vec<Ranked<'_>>, Error> {
        let mut ranked: Vec<(Ranked, u64)> = Vec::new();
        let mut costs = HashMap::new();
        for bundle in &self.bundles {
            let rows: Vec<SentenceRow> = rows(
                &bundle.conn,
                "SELECT s.id, s.text, s.furigana, s.author, w.checked, w.start, w.end
                     FROM sentence_word w JOIN sentence s ON s.id = w.sentence_id
                     WHERE w.word_id = ?1
                     ORDER BY length(s.text), s.id, w.position
                     LIMIT ?2",
                (word_id, sql_count(CARD_SENTENCES)),
            )?;
            for row in rows {
                let duplicate = ranked
                    .iter()
                    .any(|(r, _)| std::ptr::eq(r.bundle, bundle) && r.row.id == row.id);
                if duplicate {
                    continue;
                }
                let Some((start, end)) = spelling_span(&row.text, row.start, row.end, spelling)
                else {
                    continue;
                };
                let cost = match familiar {
                    Some(familiar) => self.cost(bundle, row.id, word_id, familiar, &mut costs)?,
                    None => 0.0,
                };
                let order = mix(seed ^ mix(row.id as u64));
                let row = SentenceRow {
                    start: Some(start),
                    end: Some(end),
                    ..row
                };
                ranked.push((Ranked { bundle, row, cost }, order));
            }
        }
        ranked.sort_by(|(a, a_order), (b, b_order)| {
            a.cost.total_cmp(&b.cost).then(a_order.cmp(b_order))
        });
        Ok(ranked.into_iter().map(|(r, _)| r).collect())
    }

    /// The cost of the sentence `id` of `bundle` for a card of the word `word_id`, as
    /// [`Dictionary::card_sentence`] gives it. `costs` keeps the costs of the words seen so far.
    fn cost(
        &self,
        bundle: &Attached,
        id: i64,
        word_id: u32,
        familiar: &HashSet<u32>,
        costs: &mut HashMap<u32, f64>,
    ) -> Result<f64, Error> {
        let words: Vec<(u32,)> = rows(
            &bundle.conn,
            "SELECT DISTINCT word_id FROM sentence_word WHERE sentence_id = ?1 AND word_id != ?2",
            (id, word_id),
        )?;
        let mut sum = 0.0;
        for (word,) in words {
            if !familiar.contains(&word) {
                sum += match costs.entry(word) {
                    Entry::Occupied(entry) => *entry.get(),
                    Entry::Vacant(entry) => *entry.insert(self.word_cost_of(word)?),
                };
            }
        }
        Ok(sum)
    }

    /// The sentence of `row` in `bundle`, with its furigana, its translations, and its words.
    fn build(
        &self,
        bundle: &Attached,
        row: SentenceRow,
        summaries: &mut HashMap<u32, Option<WordSummary>>,
    ) -> Result<Sentence, Error> {
        let furigana = row
            .furigana
            .as_deref()
            .and_then(furigana_parts)
            // Furigana that do not spell the sentence are of an older text.
            .filter(|parts| parts.iter().map(|p| p.text.as_str()).collect::<String>() == row.text)
            .unwrap_or_else(|| {
                vec![FuriganaPart {
                    text: row.text.clone(),
                    kana: None,
                }]
            });
        let translations = rows(
            &bundle.conn,
            "SELECT language, text, author FROM translation WHERE sentence_id = ?1
                 ORDER BY position",
            [row.id],
        )?;
        let links: Vec<WordRow> = rows(
            &bundle.conn,
            "SELECT word_id, start, end FROM sentence_word
                 WHERE sentence_id = ?1 AND start IS NOT NULL AND end IS NOT NULL
                 ORDER BY start, position",
            [row.id],
        )?;
        let chars: Vec<char> = row.text.chars().collect();
        let names: Vec<NameSpan> = rows(
            &bundle.conn,
            "SELECT start, end FROM sentence_name WHERE sentence_id = ?1 ORDER BY start",
            [row.id],
        )?
        .into_iter()
        .filter(|n: &NameSpan| n.start < n.end && n.end as usize <= chars.len())
        .collect();
        let mut words = Vec::new();
        let mut covered = 0;
        for w in links {
            if w.start < covered || w.end <= w.start || w.end as usize > chars.len() {
                continue;
            }
            let summary = match summaries.entry(w.word_id) {
                Entry::Occupied(entry) => entry.into_mut(),
                Entry::Vacant(entry) => {
                    let form: String = chars[w.start as usize..w.end as usize].iter().collect();
                    entry.insert(self.summary(w.word_id, &form)?)
                }
            };
            if let Some(summary) = summary {
                words.push(SentenceWord {
                    start: w.start,
                    end: w.end,
                    word: summary.clone(),
                });
                covered = w.end;
            }
        }
        Ok(Sentence {
            bundle: bundle.info.id.clone(),
            id: row.id,
            text: row.text,
            furigana,
            translations,
            author: row.author,
            url: bundle
                .info
                .sentence_url
                .as_ref()
                .map(|url| url.replace("{id}", &row.id.to_string())),
            checked: row.checked,
            word_start: row.start,
            word_end: row.end,
            words,
            names,
        })
    }
}

/// The cost of a word of rank `rank` in a sentence, for [`Dictionary::card_sentence`]:
/// log2(rank + 1). Rank 100 costs about 6.7, and rank 20,000 about 14.3. A word with no rank
/// costs as rank [`UNRANKED`].
pub fn word_cost(rank: Option<u32>) -> f64 {
    f64::from(rank.unwrap_or(UNRANKED)).ln_1p() / std::f64::consts::LN_2
}

/// Mixes the bits of `x` (splitmix64), for an order of sentences that a seed gives.
fn mix(x: u64) -> u64 {
    let mut z = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}
