//! Stage 11: rank the cards, each a spelling and a reading of 1 word, as `Docs/learning-design.md`
//! says. Jiten ranks written forms, and gives each reading of a form the rank of the form, so the
//! readings of Tatoeba's checked furigana split the frequency of a form between its readings: 日本
//! is にほん far more often than にっぽん. With too few of them, the first reading of JMdict takes
//! most of it.

use std::collections::{HashMap, HashSet};

use crate::jmdict::Category;
use crate::words::{EntryRows, ReadingRow};

/// The fewest readings in Tatoeba's checked furigana of the readings of a form that split its
/// frequency. With fewer, the counts are left out.
pub const TATOEBA_MIN: u32 = 3;

/// The share of the first reading of a form with no counts: 一度 is いちど, not ひとたび. The
/// other readings split the rest.
pub const FIRST_SHARE: f64 = 0.95;

/// The rows of stage 11, and what the build report says about them.
#[derive(Debug, Default)]
pub struct CardFrequency {
    /// `card_frequency` rows, each as (word_id, spelling, reading, rank), in the order of the
    /// rank.
    pub rows: Vec<(u32, String, String, u32)>,
    /// Number of written forms with a rank and 2 or more readings.
    pub shared_forms: usize,
    /// Of those, the forms whose readings Tatoeba's checked furigana read [`TATOEBA_MIN`] times
    /// or more, so that those counts split their frequency. The others give most of it to their
    /// first reading.
    pub forms_split_by_tatoeba: usize,
}

impl CardFrequency {
    /// The rank of each word with a rank: the best rank of its cards.
    pub fn word_ranks(&self) -> HashMap<u32, u32> {
        let mut ranks = HashMap::new();
        for &(word_id, _, _, rank) in &self.rows {
            ranks.entry(word_id).or_insert(rank);
        }
        ranks
    }
}

/// Ranks the cards of `entries`. `form_ranks` are Jiten's ranks of the written forms, as
/// (written_form_id, rank), and `kana_ranks` its ranks of the readings in kana that count for
/// their words, as (reading_id, rank). `tatoeba` counts the readings in Tatoeba's checked
/// furigana, by reading id.
///
/// 1. The frequency of a written form is 1 / its rank (Zipf's law).
/// 2. For a form with k readings, a reading has the share (count + prior) / (total + 1), where
///    count is the number of times that Tatoeba read the word so, and total the sum for the k
///    readings. The prior of the first reading, in JMdict's order, is [`FIRST_SHARE`], and the
///    others split the rest. With a total under [`TATOEBA_MIN`], the counts are 0, so the shares
///    are the priors. A reading with no count keeps a small share.
/// 3. The frequency of a card is the frequency of its form times the share of its reading. A
///    kana spelling has the frequency of its kana rank.
/// 4. The rank of a card is its place in the order of frequency. Cards of the same frequency
///    share the rank of the first of them.
///
/// The search-only spellings (`sK`, `sk`) have no cards.
pub fn rank(
    entries: &EntryRows,
    form_ranks: &[(u32, u32)],
    kana_ranks: &[(u32, u32)],
    tatoeba: &HashMap<u32, u32>,
) -> CardFrequency {
    let search_only = |category: Category, name: &str| -> HashSet<u32> {
        entries
            .tags
            .iter()
            .filter(|t| t.category == category && t.name == name)
            .map(|t| t.id)
            .collect()
    };
    let (form_tag, reading_tag) = (
        search_only(Category::KeInf, "sK"),
        search_only(Category::ReInf, "sk"),
    );
    let hidden_forms: HashSet<u32> = entries
        .written_form_tags
        .iter()
        .filter(|(_, tag)| form_tag.contains(tag))
        .map(|&(id, _)| id)
        .collect();
    let hidden_readings: HashSet<u32> = entries
        .reading_tags
        .iter()
        .filter(|(_, tag)| reading_tag.contains(tag))
        .map(|&(id, _)| id)
        .collect();

    let mut restrictions: HashMap<u32, HashSet<u32>> = HashMap::new();
    for &(reading_id, form_id) in &entries.reading_restrictions {
        restrictions.entry(reading_id).or_default().insert(form_id);
    }
    let mut readings_of: HashMap<u32, Vec<&ReadingRow>> = HashMap::new();
    for reading in &entries.readings {
        if !hidden_readings.contains(&reading.id) {
            readings_of
                .entry(reading.word_id)
                .or_default()
                .push(reading);
        }
    }
    for readings in readings_of.values_mut() {
        readings.sort_by_key(|r| r.position);
    }

    let mut result = CardFrequency::default();
    let mut frequencies: HashMap<(u32, &str, &str), f64> = HashMap::new();
    let mut keep = |key, frequency: f64| {
        let best = frequencies.entry(key).or_insert(frequency);
        *best = best.max(frequency);
    };
    let forms: HashMap<u32, &crate::words::WrittenFormRow> =
        entries.written_forms.iter().map(|f| (f.id, f)).collect();
    for &(form_id, rank) in form_ranks {
        let Some(form) = forms
            .get(&form_id)
            .filter(|_| !hidden_forms.contains(&form_id))
        else {
            continue;
        };
        let readings: Vec<&ReadingRow> = readings_of
            .get(&form.word_id)
            .into_iter()
            .flatten()
            .copied()
            .filter(|r| !r.no_kanji)
            .filter(|r| {
                restrictions
                    .get(&r.id)
                    .is_none_or(|forms| forms.contains(&form_id))
            })
            .collect();
        if readings.is_empty() {
            continue;
        }
        let counted: u32 = readings
            .iter()
            .map(|r| tatoeba.get(&r.id).copied().unwrap_or(0))
            .sum();
        let by_tatoeba = counted >= TATOEBA_MIN;
        let count = |r: &ReadingRow| match tatoeba.get(&r.id) {
            Some(&count) if by_tatoeba => f64::from(count),
            _ => 0.0,
        };
        let total: f64 = readings.iter().map(|r| count(r)).sum();
        if readings.len() > 1 {
            result.shared_forms += 1;
            result.forms_split_by_tatoeba += usize::from(by_tatoeba);
        }
        let others = (readings.len() - 1) as f64;
        for (place, reading) in readings.into_iter().enumerate() {
            let prior = match place {
                _ if others == 0.0 => 1.0,
                0 => FIRST_SHARE,
                _ => (1.0 - FIRST_SHARE) / others,
            };
            let share = (count(reading) + prior) / (total + 1.0);
            keep(
                (form.word_id, form.text.as_str(), reading.text.as_str()),
                share / f64::from(rank),
            );
        }
    }
    let readings: HashMap<u32, &ReadingRow> = entries.readings.iter().map(|r| (r.id, r)).collect();
    for &(reading_id, rank) in kana_ranks {
        if let Some(reading) = readings
            .get(&reading_id)
            .filter(|_| !hidden_readings.contains(&reading_id))
        {
            keep(
                (
                    reading.word_id,
                    reading.text.as_str(),
                    reading.text.as_str(),
                ),
                1.0 / f64::from(rank),
            );
        }
    }

    let mut cards: Vec<((u32, &str, &str), f64)> = frequencies.into_iter().collect();
    cards.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    let mut rank = 0;
    let mut previous = None;
    for (place, ((word_id, spelling, reading), frequency)) in (1..).zip(cards) {
        if previous != Some(frequency) {
            rank = place;
            previous = Some(frequency);
        }
        result
            .rows
            .push((word_id, spelling.to_owned(), reading.to_owned(), rank));
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::words::{TagRow, WrittenFormRow};

    /// The rows of words, each as (word_id, written forms, readings). A reading that starts with
    /// `!` is `no_kanji`.
    fn entries(words: &[(u32, &[&str], &[&str])]) -> EntryRows {
        let mut rows = EntryRows::default();
        for &(word_id, forms, readings) in words {
            rows.words.push(word_id);
            for (i, &form) in forms.iter().enumerate() {
                rows.written_forms.push(WrittenFormRow {
                    id: rows.written_forms.len() as u32 + 1,
                    word_id,
                    position: i as u32 + 1,
                    text: form.into(),
                });
            }
            for (i, &reading) in readings.iter().enumerate() {
                let text = reading.trim_start_matches('!');
                rows.readings.push(ReadingRow {
                    id: rows.readings.len() as u32 + 1,
                    word_id,
                    position: i as u32 + 1,
                    text: text.into(),
                    no_kanji: text != reading,
                });
            }
        }
        rows
    }

    fn ranks(frequency: &CardFrequency) -> Vec<(&str, &str, u32)> {
        frequency
            .rows
            .iter()
            .map(|(_, s, r, rank)| (s.as_str(), r.as_str(), *rank))
            .collect()
    }

    #[test]
    fn tatoeba_splits_the_frequency_of_a_form_between_its_readings() {
        // 日本 (form 1) is rank 636, and Tatoeba reads it にほん 174 times and にっぽん 57 times.
        // 二 (form 2) is rank 1000, so it comes between にほん and にっぽん.
        let words = entries(&[
            (1, &["日本"], &["にほん", "にっぽん"]),
            (2, &["二"], &["に"]),
        ]);
        let tatoeba = HashMap::from([(1, 174), (2, 57)]);
        let frequency = rank(&words, &[(1, 636), (2, 1000)], &[], &tatoeba);
        assert_eq!(
            ranks(&frequency),
            [
                ("日本", "にほん", 1),
                ("二", "に", 2),
                ("日本", "にっぽん", 3)
            ]
        );
        assert_eq!(frequency.shared_forms, 1);
        assert_eq!(frequency.forms_split_by_tatoeba, 1);
    }

    #[test]
    fn tatoeba_can_rank_a_later_reading_first() {
        let words = entries(&[(1, &["其の他"], &["そのほか", "そのた"])]);
        let tatoeba = HashMap::from([(2, 26)]);
        let frequency = rank(&words, &[(1, 6114)], &[], &tatoeba);
        assert_eq!(
            ranks(&frequency),
            [("其の他", "そのた", 1), ("其の他", "そのほか", 2)]
        );
    }

    #[test]
    fn with_too_few_counts_the_first_reading_takes_most() {
        // 2 readings of ひとたび are fewer than TATOEBA_MIN, so they are left out.
        let words = entries(&[
            (1, &["一度"], &["いちど", "ひとたび"]),
            (2, &["二"], &["に"]),
        ]);
        let tatoeba = HashMap::from([(2, 2)]);
        // ひとたび has 1/19 of the share of いちど, so it comes after 二, which is 10 times rarer
        // than 一度.
        let frequency = rank(&words, &[(1, 800), (2, 8000)], &[], &tatoeba);
        assert_eq!(
            ranks(&frequency),
            [
                ("一度", "いちど", 1),
                ("二", "に", 2),
                ("一度", "ひとたび", 3)
            ]
        );
        assert_eq!(frequency.forms_split_by_tatoeba, 0);
    }

    #[test]
    fn a_form_has_the_readings_that_jmdict_allows() {
        // トリ is no reading of 鳥, and いちにん is limited to 一人.
        let mut words = entries(&[
            (1, &["鳥"], &["とり", "!トリ"]),
            (2, &["一人", "独り"], &["ひとり", "いちにん"]),
        ]);
        words.reading_restrictions.push((4, 2));
        let frequency = rank(
            &words,
            &[(1, 3007), (3, 9500)],
            &[(2, 9000)],
            &HashMap::new(),
        );
        assert_eq!(
            ranks(&frequency),
            [
                ("鳥", "とり", 1),
                ("トリ", "トリ", 2),
                ("独り", "ひとり", 3)
            ]
        );
    }

    #[test]
    fn search_only_spellings_have_no_cards() {
        let mut words = entries(&[(1, &["鳥", "禽"], &["とり", "てう"])]);
        for (id, category, name) in [(1, Category::KeInf, "sK"), (2, Category::ReInf, "sk")] {
            words.tags.push(TagRow {
                id,
                category,
                name: name.into(),
                description: None,
            });
        }
        words.written_form_tags.push((2, 1));
        words.reading_tags.push((2, 2));
        let frequency = rank(&words, &[(1, 100), (2, 50)], &[(2, 10)], &HashMap::new());
        assert_eq!(ranks(&frequency), [("鳥", "とり", 1)]);
    }

    #[test]
    fn a_kana_spelling_has_its_kana_rank_and_a_word_its_best_rank() {
        let words = entries(&[(1, &["綺麗"], &["きれい"])]);
        let frequency = rank(&words, &[(1, 7364)], &[(1, 675)], &HashMap::new());
        assert_eq!(
            ranks(&frequency),
            [("きれい", "きれい", 1), ("綺麗", "きれい", 2)]
        );
        assert_eq!(frequency.word_ranks(), HashMap::from([(1, 1)]));
    }
}
