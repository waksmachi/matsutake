//! The daily queue: the learning cards that are due, then the review cards due today, the least
//! likely to be recalled first, with the new cards of the goal spread evenly among them.

use std::collections::HashSet;
use std::sync::LazyLock;

use rusqlite::params;
use serde::{Deserialize, Serialize};

use super::known::unix_now;
use super::schedule::{Memory, Rating, Scheduler, State};
use super::{CardKey, Error, Now, User, hash};
use crate::dictionary::{Dictionary, Sentence, Word};

/// How many reviews of a card choose its sentence among those not shown in them.
const RECENT_SENTENCES: u32 = 5;

/// The cards left today.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct QueueCounts {
    /// Learning and relearning cards due before the next day.
    pub learning: u32,
    /// Review cards due before the next day.
    pub review: u32,
    /// New cards left today.
    pub new: u32,
}

/// A card to review, with what the study screen shows.
#[derive(Debug, Clone, PartialEq)]
pub struct ReviewCard {
    pub key: CardKey,
    /// `None` for a new card.
    pub state: Option<State>,
    /// The deck that introduces a new card.
    pub deck_id: Option<i64>,
    /// The entry of the card, or `None` if JMdict no longer has it.
    pub word: Option<Word>,
    /// A sentence with the spelling of the card, which covers `word_start..word_end`, or `None`
    /// if the bundles have none.
    pub sentence: Option<Sentence>,
    /// For Again, Hard, Good, and Easy: the seconds from now until the card is due again.
    pub intervals: [i64; 4],
    pub counts: QueueCounts,
}

/// A `card` row.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct CardRow {
    pub(super) word_id: u32,
    pub(super) spelling: String,
    pub(super) reading: String,
    pub(super) state: State,
    pub(super) step: u32,
    pub(super) stability: f64,
    pub(super) difficulty: f64,
    pub(super) due: i64,
    pub(super) last_review: i64,
    pub(super) reps: u32,
    pub(super) lapses: u32,
    pub(super) introduced: i64,
    pub(super) deck_id: Option<i64>,
}

impl CardRow {
    fn key(&self) -> CardKey {
        CardKey::new(self.word_id, &self.spelling, &self.reading)
    }

    fn memory(&self) -> Memory {
        Memory {
            state: self.state,
            step: self.step,
            stability: self.stability,
            difficulty: self.difficulty,
            due: self.due,
            last_review: self.last_review,
            reps: self.reps,
            lapses: self.lapses,
        }
    }
}

const CARD: &str = "
SELECT word_id, spelling, reading, state, step, stability, difficulty, due, last_review, reps,
  lapses, introduced, deck_id
FROM card WHERE word_id = ?1 AND spelling = ?2 AND reading = ?3";

/// The condition of a card of the table `card` that the user has not marked known. A known card
/// is never reviewed, and keeps its state for the day that the user unmarks it.
pub(super) const NOT_KNOWN: &str = "NOT EXISTS (
  SELECT 1 FROM mark m
  WHERE m.word_id = card.word_id AND m.spelling = card.spelling AND m.reading = card.reading)";

/// The learning and relearning cards due by `?1`, the first due first.
static LEARNING_DUE: LazyLock<String> = LazyLock::new(|| {
    format!(
        "SELECT word_id, spelling, reading, state, step, stability, difficulty, due, last_review,
           reps, lapses, introduced, deck_id
         FROM card WHERE state IN ('learning', 'relearning') AND due <= ?1 AND {NOT_KNOWN}
         ORDER BY due, word_id, spelling, reading LIMIT 1"
    )
});

/// The review cards due before `?1`.
static REVIEWS_DUE: LazyLock<String> = LazyLock::new(|| {
    format!(
        "SELECT word_id, spelling, reading, state, step, stability, difficulty, due, last_review,
           reps, lapses, introduced, deck_id
         FROM card WHERE state = 'review' AND due < ?1 AND {NOT_KNOWN}"
    )
});

/// The fuzz of a review of `key` after `reps` reviews.
fn seed(key: &CardKey, reps: u32, purpose: &[u8]) -> u64 {
    hash(&[
        &key.word_id.to_le_bytes(),
        key.spelling.as_bytes(),
        key.reading.as_bytes(),
        &reps.to_le_bytes(),
        purpose,
    ])
}

impl User {
    fn scheduler(&self, now: Now) -> Scheduler<'_> {
        Scheduler {
            fsrs: &self.fsrs,
            settings: &self.settings,
            clock: self.clock(now),
        }
    }

    pub(super) fn card_row(&self, key: &CardKey) -> Result<Option<CardRow>, Error> {
        self.row(CARD, params![key.word_id, key.spelling, key.reading])
    }

    /// The cards left today.
    pub fn queue_counts(&self, now: Now) -> Result<QueueCounts, Error> {
        let clock = self.clock(now);
        let tomorrow = clock.start(clock.day(now.time) + 1);
        let learning = self.count(
            &format!(
                "SELECT count(*) FROM card
                 WHERE state IN ('learning', 'relearning') AND due < ?1 AND {NOT_KNOWN}"
            ),
            [tomorrow],
        )?;
        let review = self.count(
            &format!(
                "SELECT count(*) FROM card WHERE state = 'review' AND due < ?1 AND {NOT_KNOWN}"
            ),
            [tomorrow],
        )?;
        Ok(QueueCounts {
            learning,
            review,
            new: self.new_left(now, review)?,
        })
    }

    /// The new cards left today, with `reviews` review cards due today.
    fn new_left(&self, now: Now, reviews: u32) -> Result<u32, Error> {
        if reviews > self.settings.review_limit {
            return Ok(0);
        }
        let clock = self.clock(now);
        let today = clock.start(clock.day(now.time));
        let introduced = self.count("SELECT count(*) FROM card WHERE introduced >= ?1", [today])?;
        let left = self.settings.new_per_day.saturating_sub(introduced);
        if left == 0 {
            return Ok(0);
        }
        self.unseen_count(left)
    }

    /// The next card of the queue, or `None` if no card is due before the next day.
    pub fn next_card(
        &self,
        dictionary: &Dictionary,
        now: Now,
    ) -> Result<Option<ReviewCard>, Error> {
        let clock = self.clock(now);
        let tomorrow = clock.start(clock.day(now.time) + 1);
        let counts = self.queue_counts(now)?;
        let next: Option<(CardKey, Option<CardRow>, Option<i64>)> =
            if let Some(card) = self.row::<CardRow>(&LEARNING_DUE, [now.time])? {
                Some((card.key(), Some(card), None))
            } else {
                let review = self.most_forgotten(now, tomorrow)?;
                let new = if counts.new > 0 {
                    self.next_new_card()?
                } else {
                    None
                };
                match (review, new) {
                    (Some(review), Some(_)) if !self.new_turn(now, &counts)? => {
                        Some((review.key(), Some(review), None))
                    }
                    (_, Some((key, deck))) => Some((key, None, Some(deck))),
                    (Some(review), None) => Some((review.key(), Some(review), None)),
                    // The learning cards due later today come early, as the day has nothing else.
                    (None, None) => self
                        .row::<CardRow>(&LEARNING_DUE, [tomorrow - 1])?
                        .map(|card| (card.key(), Some(card), None)),
                }
            };
        let Some((key, card, deck_id)) = next else {
            return Ok(None);
        };

        let scheduler = self.scheduler(now);
        let memory = card.as_ref().map(CardRow::memory);
        let reps = memory.map_or(0, |m| m.reps);
        let mut intervals = [0; 4];
        for (interval, rating) in intervals.iter_mut().zip(Rating::ALL) {
            let next =
                scheduler.next(memory.as_ref(), rating, now.time, seed(&key, reps, b"fuzz"))?;
            *interval = next.due - now.time;
        }
        let avoid: Vec<(String, i64)> = self.rows(
            "SELECT bundle, sentence_id FROM review
             WHERE word_id = ?1 AND spelling = ?2 AND reading = ?3 AND bundle IS NOT NULL
             ORDER BY id DESC LIMIT ?4",
            params![key.word_id, key.spelling, key.reading, RECENT_SENTENCES],
        )?;
        let flagged: Vec<(String, i64)> = self.rows(
            "SELECT bundle, sentence_id FROM sentence_flag WHERE word_id = ?1 AND spelling = ?2",
            params![key.word_id, key.spelling],
        )?;
        let familiar: HashSet<u32> = self
            .rows::<(u32,)>(
                "SELECT word_id FROM card UNION SELECT word_id FROM mark",
                [],
            )?
            .into_iter()
            .map(|(word_id,)| word_id)
            .collect();
        let sentence = dictionary.card_sentence(
            key.word_id,
            &key.spelling,
            &avoid,
            &flagged,
            Some(&familiar),
            seed(&key, reps, b"sentence"),
        )?;
        Ok(Some(ReviewCard {
            word: dictionary.word(key.word_id)?,
            state: card.as_ref().map(|c| c.state),
            deck_id: deck_id.or(card.and_then(|c| c.deck_id)),
            key,
            sentence,
            intervals,
            counts,
        }))
    }

    /// The chance that the user recalls a card with `stability` and `last_review` at `now`, as
    /// FSRS estimates it.
    pub(super) fn retrievability(&self, stability: f64, last_review: i64, now: Now) -> f32 {
        let decay = self
            .settings
            .fsrs_parameters
            .get(20)
            .copied()
            .unwrap_or(fsrs::FSRS6_DEFAULT_DECAY);
        let memory = fsrs::MemoryState {
            stability: stability as f32,
            difficulty: 5.0,
        };
        let days = (now.time - last_review).max(0) as f32 / 86_400.0;
        fsrs::current_retrievability(memory, days, decay)
    }

    /// The review card due before `tomorrow` that the user is least likely to recall now.
    /// Whether a new card comes next rather than a review, with `counts` left today. The new
    /// cards spread evenly among the reviews: a new card comes when the share of today's new
    /// cards done is behind the share of today's reviews done. On a tie, the review comes, so
    /// the day starts with one.
    fn new_turn(&self, now: Now, counts: &QueueCounts) -> Result<bool, Error> {
        let clock = self.clock(now);
        let today = clock.start(clock.day(now.time));
        let new_done = self.count("SELECT count(*) FROM card WHERE introduced >= ?1", [today])?;
        let reviews_done = self.count(
            "SELECT count(*) FROM review WHERE reviewed_at >= ?1 AND kind = 'review'",
            [today],
        )?;
        let new_total = u64::from(new_done + counts.new);
        let reviews_total = u64::from(reviews_done + counts.review);
        // new_done / new_total < reviews_done / reviews_total, in whole numbers.
        Ok(u64::from(new_done) * reviews_total < u64::from(reviews_done) * new_total)
    }

    fn most_forgotten(&self, now: Now, tomorrow: i64) -> Result<Option<CardRow>, Error> {
        let cards: Vec<CardRow> = self.rows(&REVIEWS_DUE, [tomorrow])?;
        let retrievability =
            |card: &CardRow| self.retrievability(card.stability, card.last_review, now);
        Ok(cards.into_iter().min_by(|a, b| {
            retrievability(a)
                .total_cmp(&retrievability(b))
                .then_with(|| a.key().cmp(&b.key()))
        }))
    }

    /// Records a review of the card `key` with `rating`. `deck_id` is the deck that introduces a
    /// new card, `sentence` the bundle and the id of the sentence shown, and `duration_ms` the
    /// time from showing the front to answering.
    pub fn answer(
        &mut self,
        key: &CardKey,
        deck_id: Option<i64>,
        rating: Rating,
        sentence: Option<(&str, i64)>,
        duration_ms: Option<u32>,
        now: Now,
    ) -> Result<(), Error> {
        let card = self.card_row(key)?;
        let memory = card.as_ref().map(CardRow::memory);
        let reps = memory.map_or(0, |m| m.reps);
        let next = self.scheduler(now).next(
            memory.as_ref(),
            rating,
            now.time,
            seed(key, reps, b"fuzz"),
        )?;
        let kind = match memory.map(|m| m.state) {
            None | Some(State::Learning) => "learn",
            Some(State::Review) => "review",
            Some(State::Relearning) => "relearn",
        };
        let before = card.as_ref().map(serde_json::to_string).transpose()?;
        let (introduced, deck_id) = match &card {
            Some(card) => (card.introduced, card.deck_id),
            None => (now.time, deck_id),
        };
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT OR REPLACE INTO card (word_id, spelling, reading, state, step, stability,
               difficulty, due, last_review, reps, lapses, introduced, deck_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12,
               (SELECT id FROM deck WHERE id = ?13))",
            params![
                key.word_id,
                key.spelling,
                key.reading,
                next.state.as_str(),
                next.step,
                next.stability,
                next.difficulty,
                next.due,
                next.last_review,
                next.reps,
                next.lapses,
                introduced,
                deck_id,
            ],
        )?;
        tx.execute(
            "INSERT INTO review (word_id, spelling, reading, reviewed_at, rating, kind,
               duration_ms, bundle, sentence_id, before)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                key.word_id,
                key.spelling,
                key.reading,
                now.time,
                rating as u32,
                kind,
                duration_ms,
                sentence.map(|(bundle, _)| bundle),
                sentence.map(|(_, id)| id),
                before,
            ],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Flags the sentence `sentence_id` of the bundle `bundle` for the card `key`, with the user's
    /// comment on the issue, such as a misparse or a grammar word: the card no longer has it as its
    /// sentence. The flags are for fixing the bundle or the grammar words.
    pub fn flag_sentence(
        &mut self,
        key: &CardKey,
        bundle: &str,
        sentence_id: i64,
        comment: Option<&str>,
    ) -> Result<(), Error> {
        self.conn.execute(
            "INSERT OR REPLACE INTO sentence_flag (bundle, sentence_id, word_id, spelling, reading,
               flagged_at, comment)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                bundle,
                sentence_id,
                key.word_id,
                key.spelling,
                key.reading,
                unix_now(),
                comment
            ],
        )?;
        Ok(())
    }

    /// Unflags a sentence that [`User::flag_sentence`] flagged for the card `key`.
    pub fn unflag_sentence(
        &mut self,
        key: &CardKey,
        bundle: &str,
        sentence_id: i64,
    ) -> Result<(), Error> {
        self.conn.execute(
            "DELETE FROM sentence_flag WHERE bundle = ?1 AND sentence_id = ?2
               AND word_id = ?3 AND spelling = ?4 AND reading = ?5",
            params![bundle, sentence_id, key.word_id, key.spelling, key.reading],
        )?;
        Ok(())
    }

    /// Undoes the last review made in the app: deletes it, and gives its card back the state
    /// before it. Gives the card, or `None` if there is no review to undo.
    pub fn undo(&mut self) -> Result<Option<CardKey>, Error> {
        #[derive(Deserialize)]
        struct Last {
            id: i64,
            word_id: u32,
            spelling: String,
            reading: String,
            before: Option<String>,
        }
        let Some(last) = self.row::<Last>(
            "SELECT id, word_id, spelling, reading, before FROM review
             WHERE kind != 'imported' ORDER BY id DESC LIMIT 1",
            [],
        )?
        else {
            return Ok(None);
        };
        let key = CardKey::new(last.word_id, &last.spelling, &last.reading);
        let before: Option<CardRow> = last
            .before
            .as_deref()
            .map(serde_json::from_str)
            .transpose()?;
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM review WHERE id = ?1", [last.id])?;
        match before {
            None => {
                tx.execute(
                    "DELETE FROM card WHERE word_id = ?1 AND spelling = ?2 AND reading = ?3",
                    params![key.word_id, key.spelling, key.reading],
                )?;
            }
            Some(card) => {
                tx.execute(
                    "UPDATE card SET state = ?4, step = ?5, stability = ?6, difficulty = ?7,
                       due = ?8, last_review = ?9, reps = ?10, lapses = ?11
                     WHERE word_id = ?1 AND spelling = ?2 AND reading = ?3",
                    params![
                        key.word_id,
                        key.spelling,
                        key.reading,
                        card.state.as_str(),
                        card.step,
                        card.stability,
                        card.difficulty,
                        card.due,
                        card.last_review,
                        card.reps,
                        card.lapses,
                    ],
                )?;
            }
        }
        tx.commit()?;
        Ok(Some(key))
    }
}
