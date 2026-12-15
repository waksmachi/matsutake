//! The status of the cards of a word, for its word page.

use serde::Deserialize;

use super::queue::CardRow;
use super::schedule::State;
use super::{CardKey, Error, Now, User};

/// A card of a word, and what the user did with it.
#[derive(Debug, Clone, PartialEq)]
pub struct CardStatus {
    pub key: CardKey,
    /// The rank of the card, if it has one.
    pub rank: Option<u32>,
    /// Whether the user marked the card known.
    pub known: bool,
    /// The state of the card, or `None` for a card the user has not studied.
    pub state: Option<State>,
    /// When the card is due, in unix time, for a card the user studies.
    pub due: Option<i64>,
    /// The days from its last review to its due date, for a card the user studies.
    pub interval_days: Option<f64>,
    /// The chance that the user recalls the card now, as FSRS estimates it.
    pub retrievability: Option<f32>,
    /// The reviews of the card, the first first.
    pub reviews: Vec<ReviewEntry>,
    /// Whether JMdict still has the card. A card whose entry, spelling, or reading left JMdict
    /// stays in `user.db`.
    pub in_dictionary: bool,
}

/// A review of a card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct ReviewEntry {
    /// Unix time, in seconds.
    pub reviewed_at: i64,
    /// 1 Again, 2 Hard, 3 Good, or 4 Easy.
    pub rating: u32,
}

/// The cards of the entry `?1`: each written form with each reading that JMdict allows it, in
/// the order of the forms and then of the readings, then each reading in kana. The search-only
/// spellings (`sK`, `sk`) have no cards.
pub(super) const CARDS_OF_WORD: &str = "
SELECT spelling, reading FROM (
  SELECT f.text AS spelling, r.text AS reading, f.position AS form, r.position AS place
  FROM content.written_form f JOIN content.reading r ON r.word_id = f.word_id
  WHERE f.word_id = ?1 AND r.no_kanji = 0
    AND NOT EXISTS (SELECT 1 FROM content.written_form_tag x JOIN content.tag t ON t.id = x.tag_id
                    WHERE x.written_form_id = f.id AND t.name = 'sK')
    AND NOT EXISTS (SELECT 1 FROM content.reading_tag x JOIN content.tag t ON t.id = x.tag_id
                    WHERE x.reading_id = r.id AND t.name = 'sk')
    AND (NOT EXISTS (SELECT 1 FROM content.reading_restriction x WHERE x.reading_id = r.id)
         OR EXISTS (SELECT 1 FROM content.reading_restriction x
                    WHERE x.reading_id = r.id AND x.written_form_id = f.id))
  UNION ALL
  SELECT r.text, r.text, 1000000, r.position FROM content.reading r
  WHERE r.word_id = ?1
    AND NOT EXISTS (SELECT 1 FROM content.reading_tag x JOIN content.tag t ON t.id = x.tag_id
                    WHERE x.reading_id = r.id AND t.name = 'sk'))
ORDER BY form, place";

impl User {
    /// The status of each card of the entry `word_id`, in the order of JMdict: each written form
    /// with its readings, then each reading in kana. The cards that the user studied or marked
    /// but that JMdict no longer has come last.
    pub fn word_cards(&self, word_id: u32, now: Now) -> Result<Vec<CardStatus>, Error> {
        let mut keys: Vec<(CardKey, bool)> = self
            .rows::<(String, String)>(CARDS_OF_WORD, [word_id])?
            .into_iter()
            .map(|(spelling, reading)| (CardKey::new(word_id, &spelling, &reading), true))
            .collect();
        // A spelling that is also a reading gives the same card twice, as a form and in kana.
        let mut seen = std::collections::HashSet::new();
        keys.retain(|(key, _)| seen.insert(key.clone()));
        let kept: Vec<(String, String)> = self.rows(
            "SELECT spelling, reading FROM card WHERE word_id = ?1
             UNION SELECT spelling, reading FROM mark WHERE word_id = ?1",
            [word_id],
        )?;
        for (spelling, reading) in kept {
            let key = CardKey::new(word_id, &spelling, &reading);
            if seen.insert(key.clone()) {
                keys.push((key, false));
            }
        }
        let mut cards = Vec::with_capacity(keys.len());
        for (key, in_dictionary) in keys {
            let card = self.card_row(&key)?;
            let rank: Option<u32> = self
                .row::<(Option<u32>,)>(
                    "SELECT rank FROM content.card_frequency
                     WHERE word_id = ?1 AND spelling = ?2 AND reading = ?3",
                    rusqlite::params![key.word_id, key.spelling, key.reading],
                )?
                .and_then(|(rank,)| rank);
            let reviews: Vec<ReviewEntry> = self.rows(
                "SELECT reviewed_at, rating FROM review
                 WHERE word_id = ?1 AND spelling = ?2 AND reading = ?3 ORDER BY reviewed_at, id",
                rusqlite::params![key.word_id, key.spelling, key.reading],
            )?;
            cards.push(CardStatus {
                known: self.is_known(&key)?,
                rank,
                state: card.as_ref().map(|c| c.state),
                due: card.as_ref().map(|c| c.due),
                interval_days: card
                    .as_ref()
                    .map(|c| (c.due - c.last_review) as f64 / 86_400.0),
                retrievability: card
                    .as_ref()
                    .map(|c: &CardRow| self.retrievability(c.stability, c.last_review, now)),
                reviews,
                in_dictionary,
                key,
            });
        }
        Ok(cards)
    }
}
