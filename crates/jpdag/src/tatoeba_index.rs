//! The Japanese index of Tatoeba: its words, and the JMdict entries that they name. The bundler
//! links the words that it cannot find itself with it, and stage 11 of `ingest` counts the readings
//! of the words in the furigana that people checked.

use std::collections::{HashMap, HashSet};

use rusqlite::Connection;

use crate::dictionary::word_rank;
use crate::kana::{is_kana, to_hiragana};

/// A word of a line of the index: `headword(reading)[sense]{form}~`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexWord {
    pub headword: String,
    /// A reading, or an entry id after `#`.
    pub reading: Option<String>,
    pub sense: Option<u32>,
    /// The word as the sentence writes it, if it is not the headword.
    pub form: Option<String>,
    pub checked: bool,
}

/// Reads a word of the index, or `None` for a word in another format.
pub fn parse_word(word: &str) -> Option<IndexWord> {
    let (rest, checked) = match word.strip_suffix('~') {
        Some(rest) => (rest, true),
        None => (word, false),
    };
    let (rest, form) = match rest.strip_suffix('}') {
        Some(rest) => {
            let (rest, form) = rest.rsplit_once('{')?;
            (rest, Some(form.to_owned()))
        }
        None => (rest, None),
    };
    let (rest, sense) = match rest.strip_suffix(']') {
        Some(rest) => {
            let (rest, sense) = rest.rsplit_once('[')?;
            (rest, Some(sense.parse().ok()?))
        }
        None => (rest, None),
    };
    let (headword, reading) = match rest.strip_suffix(')') {
        Some(rest) => {
            let (headword, reading) = rest.split_once('(')?;
            (headword, Some(reading.to_owned()))
        }
        None => (rest, None),
    };
    if headword.is_empty() || headword.contains(['(', '[', '{', '~']) {
        return None;
    }
    Some(IndexWord {
        headword: headword.to_owned(),
        reading,
        sense,
        form,
        checked,
    })
}

/// The JMdict entries of `content.db`, to find the entry of a word of the index.
#[derive(Default)]
pub struct Entries {
    pub ids: HashSet<u32>,
    pub by_form: HashMap<String, Vec<u32>>,
    pub by_reading: HashMap<String, Vec<u32>>,
    pub forms: HashMap<u32, Vec<String>>,
    pub readings: HashMap<u32, Vec<String>>,
    /// The frequency rank of each word, and of each reading in kana.
    pub rank: HashMap<u32, i64>,
    pub kana_rank: HashMap<(u32, String), i64>,
}

impl Entries {
    /// The entries of the `content.db` of `conn`.
    pub fn load(conn: &Connection) -> rusqlite::Result<Entries> {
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
        for row in kana.query_map([], |r| Ok(((r.get(0)?, r.get(1)?), r.get(2)?)))? {
            let (reading, rank) = row?;
            entries.kana_rank.insert(reading, rank);
        }
        Ok(entries)
    }

    /// The entry of a word of the index, or `None` when no entry or several entries fit.
    ///
    /// The index names a word by its headword, with a reading or an entry id when the headword
    /// alone is not enough. A kana headword names a word that JMdict writes in kana, if there is
    /// one: は is the particle, not 葉. When several entries fit, the one whose first written form
    /// (or first reading, for a word in kana) is the headword wins, and then the most frequent.
    pub fn resolve(&self, word: &IndexWord) -> Option<u32> {
        let head = &word.headword;
        if let Some(id) = word.reading.as_deref().and_then(|r| r.strip_prefix('#')) {
            let id: u32 = id.parse().ok()?;
            return self.ids.contains(&id).then_some(id);
        }
        let kana_head = head.chars().all(is_kana);
        let mut candidates: Vec<u32> = if kana_head && !self.by_form.contains_key(head) {
            let all = self.by_reading.get(head).cloned().unwrap_or_default();
            let kana_only: Vec<u32> = all
                .iter()
                .copied()
                .filter(|id| !self.forms.contains_key(id))
                .collect();
            if kana_only.is_empty() { all } else { kana_only }
        } else {
            self.by_form
                .get(head)
                .or_else(|| self.by_reading.get(head))
                .cloned()
                .unwrap_or_default()
        };
        candidates.sort_unstable();
        candidates.dedup();
        let reading = word.reading.as_deref().map(to_hiragana);
        if let Some(reading) = &reading {
            candidates.retain(|id| self.reads(*id, reading));
        }
        match candidates.len() {
            0 => return None,
            1 => return Some(candidates[0]),
            _ => {}
        }
        let mut first: Vec<u32> = candidates
            .iter()
            .copied()
            .filter(|id| match self.forms.get(id) {
                Some(forms) => forms.first() == Some(head),
                None => self.readings.get(id).and_then(|r| r.first()) == Some(head),
            })
            .collect();
        if let Some(reading) = &reading {
            let first_read: Vec<u32> = first
                .iter()
                .copied()
                .filter(|id| {
                    self.readings
                        .get(id)
                        .and_then(|r| r.first())
                        .is_some_and(|r| to_hiragana(r) == *reading)
                })
                .collect();
            if !first_read.is_empty() {
                first = first_read;
            }
        }
        if first.len() == 1 {
            return Some(first[0]);
        }
        let pool = if first.is_empty() {
            &candidates
        } else {
            &first
        };
        // A kana headword is ranked by the better of its word and of that reading in kana, which
        // the rank of the word leaves out when other words share it: の is the particle (rank 1 in
        // kana), and くらい is 位 (word rank 338), not 暗い.
        let key = |id: &u32| {
            let rank = self.rank.get(id).copied().unwrap_or(i64::MAX);
            if kana_head {
                let kana = self.kana_rank.get(&(*id, head.clone())).copied();
                rank.min(kana.unwrap_or(i64::MAX))
            } else {
                rank
            }
        };
        let mut ranked = pool.clone();
        ranked.sort_by_key(key);
        (key(&ranked[0]) < key(&ranked[1]) && key(&ranked[0]) != i64::MAX).then_some(ranked[0])
    }

    /// Whether the entry `id` has a reading that is `hiragana` in hiragana.
    pub fn reads(&self, id: u32, hiragana: &str) -> bool {
        self.readings
            .get(&id)
            .is_some_and(|readings| readings.iter().any(|r| to_hiragana(r) == hiragana))
    }
}

impl IndexWord {
    /// The characters of the word in `text`, at or after the character `from`, or else anywhere:
    /// its start and end. The form of the index can hold the words after the word, as 私{私の}
    /// does: the span ends with the word.
    pub fn find_in(&self, text: &str, from: usize) -> Option<(usize, usize)> {
        let form = self.form.as_deref().unwrap_or(&self.headword);
        let (start, _) = find(text, form, from)?;
        Some((start, start + self.length_in(form)))
    }

    /// The number of characters of `form` that are the word. A form that starts with the headword
    /// (or the reading) and goes on has the words after it, if the headword ends in a character
    /// that is not kana, as 有名{有名な} and 勉強{勉強する}, since such a word does not inflect. A
    /// headword in kana keeps its form, as だ{だった}, but for a last の, as どうかした{どうかしたの}.
    fn length_in(&self, form: &str) -> usize {
        let reading = self.reading.as_deref().filter(|r| !r.starts_with('#'));
        for base in std::iter::once(self.headword.as_str()).chain(reading) {
            let Some(rest) = form.strip_prefix(base) else {
                continue;
            };
            let ends_in_kanji = base.chars().last().is_some_and(|c| !is_kana(c));
            if !rest.is_empty() && (ends_in_kanji || rest == "の") {
                return base.chars().count();
            }
        }
        form.chars().count()
    }
}

/// Finds `form` in `text` at or after the character `from`, or else anywhere: its start and end in
/// characters.
pub fn find(text: &str, form: &str, from: usize) -> Option<(usize, usize)> {
    let chars: Vec<char> = text.chars().collect();
    let form: Vec<char> = form.chars().collect();
    if form.is_empty() || form.len() > chars.len() {
        return None;
    }
    let at = |start: usize| chars[start..].starts_with(&form);
    let last = chars.len() - form.len();
    (from.min(last + 1)..=last)
        .chain(0..from.min(last + 1))
        .find(|&start| at(start))
        .map(|start| (start, start + form.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_words_give_their_parts() {
        assert_eq!(
            parse_word("為る(する)[02]{した}~").unwrap(),
            IndexWord {
                headword: "為る".into(),
                reading: Some("する".into()),
                sense: Some(2),
                form: Some("した".into()),
                checked: true,
            }
        );
        let particle = parse_word("が(#2028930)").unwrap();
        assert_eq!(particle.reading.as_deref(), Some("#2028930"));
        assert_eq!(parse_word("昼寝").unwrap().form, None);
        assert_eq!(parse_word("{した}"), None);
    }

    #[test]
    fn a_span_ends_with_its_word() {
        let span = |word: &str, text: &str| parse_word(word).unwrap().find_in(text, 0);
        // の, な, and する are words of their own.
        assert_eq!(
            span("私(わたし)[01]{私の}~", "誰かが私の名前"),
            Some((3, 4))
        );
        assert_eq!(span("有名{有名な}", "有名な人"), Some((0, 2)));
        assert_eq!(span("勉強[01]{勉強する}", "勉強する"), Some((0, 2)));
        assert_eq!(span("私(わたし){わたしの}", "わたしの本"), Some((0, 3)));
        // A word in kana can inflect: だった is だ.
        assert_eq!(span("だ{だった}", "雨だった"), Some((1, 4)));
        assert_eq!(
            span("どうかした{どうかしたの}~", "どうかしたの"),
            Some((0, 5))
        );
        assert_eq!(span("呼ぶ{呼んでいる}", "呼んでいる"), Some((0, 5)));
    }

    #[test]
    fn forms_are_found_after_the_word_before() {
        assert_eq!(find("猫と猫", "猫", 1), Some((2, 3)));
        assert_eq!(find("猫と犬", "猫", 2), Some((0, 1)));
        assert_eq!(find("猫と犬", "鳥", 0), None);
    }

    fn entries() -> Entries {
        let mut e = Entries::default();
        let mut add = |id: u32, forms: &[&str], readings: &[&str], rank: Option<i64>| {
            e.ids.insert(id);
            for f in forms {
                e.by_form.entry((*f).into()).or_default().push(id);
                e.forms.entry(id).or_default().push((*f).into());
            }
            for r in readings {
                e.by_reading.entry((*r).into()).or_default().push(id);
                e.readings.entry(id).or_default().push((*r).into());
            }
            if let Some(rank) = rank {
                e.rank.insert(id, rank);
            }
        };
        add(1, &[], &["は"], Some(2));
        add(2, &["葉"], &["は"], Some(9000));
        add(3, &["乃", "之"], &["の"], Some(12868));
        add(4, &["野"], &["の"], Some(8032));
        add(5, &["為る"], &["する"], Some(10));
        add(6, &["為る"], &["なる"], Some(400));
        e.kana_rank.insert((3, "の".into()), 1);
        e
    }

    fn resolve(e: &Entries, word: &str) -> Option<u32> {
        e.resolve(&parse_word(word).unwrap())
    }

    #[test]
    fn a_kana_headword_names_a_word_in_kana() {
        assert_eq!(resolve(&entries(), "は"), Some(1));
    }

    #[test]
    fn a_kana_headword_can_use_its_rank_in_kana() {
        // の is the particle, rank 1 in kana, though 野 has the better word rank.
        assert_eq!(resolve(&entries(), "の"), Some(3));
    }

    #[test]
    fn a_reading_or_an_id_picks_the_entry() {
        let e = entries();
        assert_eq!(resolve(&e, "為る(する)"), Some(5));
        assert_eq!(resolve(&e, "為る(なる)"), Some(6));
        assert_eq!(resolve(&e, "が(#2)"), Some(2));
        assert_eq!(resolve(&e, "が(#99)"), None);
    }
}
