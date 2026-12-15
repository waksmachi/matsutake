//! Decks and the goal. A deck is an ordered set of cards. The goal is the deck that new cards come
//! from, or none, when no new card comes.

use std::collections::HashMap;

use rusqlite::{OptionalExtension, params};
use serde::Deserialize;

use super::status::CARDS_OF_WORD;
use super::{CardKey, Error, Now, User};
use crate::dictionary::{BundleRole, BundleWord, Dictionary, spelling_matches};

/// The built-in decks, as (source_id, name): the frequency deck, every ranked card in the order of
/// its rank, with no end. The grammar words are left out.
const BUILTIN: [(&str, &str); 1] = [(FREQUENCY, "Frequency")];

/// The `source_id` of the frequency deck.
pub const FREQUENCY: &str = "frequency";

/// Where a deck comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DeckSource {
    /// Generated from the ranks of the cards in `content.db`.
    Builtin,
    /// Shipped in a bundle.
    Bundle,
    /// Made in the app.
    App,
    /// Imported from a file.
    Import,
    /// The words of the sentences of a content pack, the most frequent in it first, which
    /// [`User::sync_pack_decks`] makes.
    Pack,
}

/// The order of the new cards of a deck.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CardOrder {
    /// The order of the deck.
    Natural,
    /// The order of the ranks of the cards. Cards with no rank come last, in the order of the
    /// deck.
    Frequency,
}

impl CardOrder {
    fn as_str(self) -> &'static str {
        match self {
            CardOrder::Natural => "natural",
            CardOrder::Frequency => "frequency",
        }
    }
}

/// A deck, and whether it is the goal.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Deck {
    pub id: i64,
    pub name: String,
    pub source: DeckSource,
    pub source_id: Option<String>,
    pub version: Option<String>,
    pub card_order: CardOrder,
    /// Whether the deck is the goal.
    pub is_goal: bool,
    /// The number of cards of the deck.
    pub size: u32,
}

/// Adds the built-in decks that `user.db` does not have. A new `user.db` has the first as its goal.
pub(super) fn add_builtin_decks(conn: &rusqlite::Connection) -> Result<(), Error> {
    let first_open: bool =
        conn.query_row("SELECT NOT EXISTS (SELECT 1 FROM deck)", [], |r| r.get(0))?;
    for (source_id, name) in BUILTIN {
        conn.execute(
            "INSERT OR IGNORE INTO deck (name, source, source_id, card_order)
             VALUES (?1, 'builtin', ?2, 'natural')",
            [name, source_id],
        )?;
    }
    if first_open {
        conn.execute(
            "INSERT INTO goal (id, deck_id)
             SELECT 1, id FROM deck WHERE source = 'builtin' AND source_id = ?1",
            [BUILTIN[0].0],
        )?;
    }
    Ok(())
}

/// Where a card of a deck is in learning.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardProgress {
    /// The user has not studied it.
    New,
    /// In its first steps, or relearning.
    Learning,
    /// A review card with an interval under 21 days.
    Young,
    /// A review card with an interval of 21 days or more, or a card the user marked known: no
    /// progress claims that the user knows a word.
    Mature,
}

/// The interval from which a review card is mature, in seconds: 21 days.
const MATURE: i64 = 21 * 86_400;

/// A card of a deck, for the grid of the deck.
#[derive(Debug, Clone, PartialEq)]
pub struct DeckCard {
    pub key: CardKey,
    pub rank: Option<u32>,
    pub progress: CardProgress,
    /// The chance that the user recalls the card now, for a card the user studies.
    pub retrievability: Option<f32>,
}

/// The cards of a deck by their progress, and the reviews due today.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DeckStats {
    pub new: u32,
    pub learning: u32,
    pub young: u32,
    pub mature: u32,
    /// The cards of the deck due before the next day.
    pub due_today: u32,
    /// The mean chance that the user recalls the cards of the deck that they study, or `None` if
    /// they study none.
    pub retrievability: Option<f32>,
    /// For the deck of a content pack: the times that the words of its sentences come, by the
    /// progress of their cards.
    pub occurrences: Option<Occurrences>,
}

/// The times that the words of a content pack's sentences come, by the progress of their cards:
/// a word that comes 5 times counts 5 times.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Occurrences {
    pub new: u32,
    pub learning: u32,
    pub young: u32,
    pub mature: u32,
}

impl Occurrences {
    /// The share of the occurrences whose cards the user studies or knows, or `None` if there are
    /// none.
    pub fn coverage(&self) -> Option<f32> {
        let seen = self.learning + self.young + self.mature;
        let all = seen + self.new;
        (all > 0).then(|| seen as f32 / all as f32)
    }
}

#[derive(Deserialize)]
struct ItemRow {
    word_id: u32,
    spelling: String,
    reading: String,
    rank: Option<u32>,
    state: Option<String>,
    due: Option<i64>,
    last_review: Option<i64>,
    stability: Option<f64>,
    known: bool,
    weight: Option<u32>,
}

#[derive(Deserialize)]
struct DeckRow {
    id: i64,
    source: DeckSource,
    card_order: CardOrder,
    /// For the frequency deck, a milestone: only the cards ranked up to it.
    #[serde(default)]
    top: Option<u32>,
}

impl DeckRow {
    /// The SQL of the cards of the deck, with the columns `word_id`, `spelling`, `reading`,
    /// `position`, `rank`, and `weight`. An item that resolves to no card, or to a card that `content.db`
    /// no longer has, is left out, and so are the grammar words: no deck has them, nor their stats.
    fn items(&self) -> String {
        if let Some(top) = self.top {
            return format!(
                "SELECT f.word_id, f.spelling, f.reading, f.rank, f.rank AS position,
                   NULL AS weight
                 FROM content.card_frequency f WHERE f.rank <= {top} AND {}",
                not_grammar("f")
            );
        }
        if self.source == DeckSource::Builtin {
            // Each card has its own rank, so the rank is the position, and the index of the ranks
            // finds the next new card without reading the others.
            return format!(
                "SELECT f.word_id, f.spelling, f.reading, f.rank, f.rank AS position,
                   NULL AS weight
                 FROM content.card_frequency f
                 WHERE {}",
                not_grammar("f")
            );
        }
        format!(
            "SELECT i.word_id, i.spelling, i.reading, f.rank, i.position, i.weight
             FROM deck_item i
             LEFT JOIN content.card_frequency f
               ON f.word_id = i.word_id AND f.spelling = i.spelling AND f.reading = i.reading
             WHERE i.deck_id = {} AND i.word_id IS NOT NULL
               AND EXISTS (SELECT 1 FROM content.reading r
                           WHERE r.word_id = i.word_id AND r.text = i.reading)
               AND {}",
            self.id,
            not_grammar("i")
        )
    }

    /// The SQL of the number of cards of [`DeckRow::items`]. The frequency deck's is the number of
    /// ranked cards less the grammar words among them, which reads no card.
    fn size(&self) -> String {
        if self.source == DeckSource::Builtin {
            return "SELECT (SELECT count(*) FROM content.card_frequency)
                 - (SELECT count(*) FROM mark m
                    WHERE m.source = 'grammar'
                      AND EXISTS (SELECT 1 FROM content.card_frequency f
                                  WHERE f.word_id = m.word_id AND f.spelling = m.spelling
                                    AND f.reading = m.reading))"
                .to_owned();
        }
        format!("SELECT count(*) FROM ({})", self.items())
    }

    /// The SQL of the order of the cards of [`DeckRow::items`], whose rows the query calls `i`.
    fn order(&self) -> &'static str {
        match self.card_order {
            CardOrder::Natural => "i.position",
            CardOrder::Frequency => "i.rank IS NULL, i.rank, i.position",
        }
    }
}

/// The condition that the card of the row `alias` is no grammar word (`Docs/learning-design.md`,
/// section 6.2).
fn not_grammar(alias: &str) -> String {
    format!(
        "NOT EXISTS (SELECT 1 FROM mark m
                     WHERE m.source = 'grammar' AND m.word_id = {alias}.word_id
                       AND m.spelling = {alias}.spelling AND m.reading = {alias}.reading)"
    )
}

/// The condition of a card `i` that the user has never seen and never marked.
const UNSEEN: &str = "
NOT EXISTS (SELECT 1 FROM card c
            WHERE c.word_id = i.word_id AND c.spelling = i.spelling AND c.reading = i.reading)
AND NOT EXISTS (SELECT 1 FROM mark m
                WHERE m.word_id = i.word_id AND m.spelling = i.spelling AND m.reading = i.reading)";

impl User {
    /// The decks: the goal first, then the others by name.
    pub fn decks(&self) -> Result<Vec<Deck>, Error> {
        let rows: Vec<DeckRow> = self.rows(
            "SELECT d.id, d.source, d.card_order FROM deck d
             LEFT JOIN goal g ON g.deck_id = d.id
             ORDER BY g.deck_id IS NULL, d.name, d.id",
            [],
        )?;
        let mut decks = Vec::with_capacity(rows.len());
        for row in rows {
            let size = self.count(&row.size(), [])?;
            let deck: Option<Deck> = self.row(
                "SELECT d.id, d.name, d.source, d.source_id, d.version, d.card_order,
                   g.deck_id IS NOT NULL AS is_goal, ?2 AS size
                 FROM deck d LEFT JOIN goal g ON g.deck_id = d.id WHERE d.id = ?1",
                params![row.id, size],
            )?;
            decks.extend(deck);
        }
        Ok(decks)
    }

    /// Makes `deck` the goal, which new cards come from, or leaves the user with none.
    pub fn set_goal(&mut self, deck: Option<i64>) -> Result<(), Error> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM goal", [])?;
        if let Some(deck) = deck {
            let exists: bool = tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM deck WHERE id = ?1)",
                [deck],
                |r| r.get(0),
            )?;
            if !exists {
                return Err(Error::NoDeck(deck));
            }
            tx.execute("INSERT INTO goal (id, deck_id) VALUES (1, ?1)", [deck])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Sets the order of the new cards of `deck`.
    pub fn set_card_order(&mut self, deck: i64, order: CardOrder) -> Result<(), Error> {
        let changed = self.conn.execute(
            "UPDATE deck SET card_order = ?2 WHERE id = ?1",
            params![deck, order.as_str()],
        )?;
        if changed == 0 {
            return Err(Error::NoDeck(deck));
        }
        Ok(())
    }

    /// The goal, if the user has one.
    fn goal(&self) -> Result<Option<DeckRow>, Error> {
        self.row(
            "SELECT d.id, d.source, d.card_order
             FROM goal g JOIN deck d ON d.id = g.deck_id",
            [],
        )
    }

    /// The next new card: the first card of the goal, in the order of the deck, that the user has
    /// never seen and never marked, and the deck.
    pub(super) fn next_new_card(&self) -> Result<Option<(CardKey, i64)>, Error> {
        let Some(deck) = self.goal()? else {
            return Ok(None);
        };
        let sql = format!(
            "SELECT word_id, spelling, reading FROM ({}) i WHERE {UNSEEN}
             ORDER BY {} LIMIT 1",
            deck.items(),
            deck.order()
        );
        let key = self
            .conn
            .prepare_cached(&sql)?
            .query_row([], |r| {
                Ok(CardKey::new(
                    r.get(0)?,
                    &r.get::<_, String>(1)?,
                    &r.get::<_, String>(2)?,
                ))
            })
            .optional()?;
        Ok(key.map(|key| (key, deck.id)))
    }

    /// The number of cards of the goal that the user has never seen and never marked, up to
    /// `most`: the frequency deck has nearly every card, which a count would read.
    pub(super) fn unseen_count(&self, most: u32) -> Result<u32, Error> {
        let Some(deck) = self.goal()? else {
            return Ok(0);
        };
        self.count(
            &format!(
                "SELECT count(*) FROM (SELECT 1 FROM ({}) i WHERE {UNSEEN} LIMIT ?1)",
                deck.items()
            ),
            [most],
        )
    }
}

impl User {
    fn deck_row(&self, deck: i64) -> Result<DeckRow, Error> {
        self.row(
            "SELECT id, source, card_order FROM deck WHERE id = ?1",
            [deck],
        )?
        .ok_or(Error::NoDeck(deck))
    }

    /// The deck `deck`, if the user made it.
    fn own_deck(&self, deck: i64) -> Result<DeckRow, Error> {
        let row = self.deck_row(deck)?;
        if row.source != DeckSource::App {
            return Err(Error::NotOwnDeck(deck));
        }
        Ok(row)
    }

    /// Makes an empty deck named `name`, which is not the goal, and gives its id.
    pub fn create_deck(&mut self, name: &str) -> Result<i64, Error> {
        self.conn.execute(
            "INSERT INTO deck (name, source, card_order) VALUES (?1, 'app', 'natural')",
            [name],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Renames a deck that the user made.
    pub fn rename_deck(&mut self, deck: i64, name: &str) -> Result<(), Error> {
        self.own_deck(deck)?;
        self.conn.execute(
            "UPDATE deck SET name = ?2 WHERE id = ?1",
            params![deck, name],
        )?;
        Ok(())
    }

    /// Deletes a deck that the user made, and the goal if it was. Its cards keep their reviews.
    pub fn delete_deck(&mut self, deck: i64) -> Result<(), Error> {
        self.own_deck(deck)?;
        self.conn
            .execute("DELETE FROM deck WHERE id = ?1", [deck])?;
        Ok(())
    }

    /// Adds the card `key` at the end of a deck that the user made. Gives `false` if the deck has
    /// it already.
    pub fn add_to_deck(&mut self, deck: i64, key: &CardKey) -> Result<bool, Error> {
        self.own_deck(deck)?;
        let has = self.count(
            "SELECT count(*) FROM deck_item
             WHERE deck_id = ?1 AND word_id = ?2 AND spelling = ?3 AND reading = ?4",
            params![deck, key.word_id, key.spelling, key.reading],
        )? > 0;
        if has {
            return Ok(false);
        }
        let text = if key.spelling == key.reading {
            key.spelling.clone()
        } else {
            format!("{}＝{}", key.spelling, key.reading)
        };
        self.conn.execute(
            "INSERT INTO deck_item (deck_id, position, word_id, spelling, reading, text)
             VALUES (?1, (SELECT coalesce(max(position), 0) + 1 FROM deck_item WHERE deck_id = ?1),
               ?2, ?3, ?4, ?5)",
            params![deck, key.word_id, key.spelling, key.reading, text],
        )?;
        Ok(true)
    }

    /// Removes the card `key` from a deck that the user made. The card keeps its reviews.
    pub fn remove_from_deck(&mut self, deck: i64, key: &CardKey) -> Result<(), Error> {
        self.own_deck(deck)?;
        self.conn.execute(
            "DELETE FROM deck_item
             WHERE deck_id = ?1 AND word_id = ?2 AND spelling = ?3 AND reading = ?4",
            params![deck, key.word_id, key.spelling, key.reading],
        )?;
        Ok(())
    }

    /// The cards of a deck, in the order that it introduces them, with their progress.
    pub fn deck_cards(&self, deck: i64, now: Now) -> Result<Vec<DeckCard>, Error> {
        Ok(self
            .weighted_cards(deck, now)?
            .into_iter()
            .map(|(card, _)| card)
            .collect())
    }

    /// The cards of a deck, as [`User::deck_cards`] gives them, each with its weight in a pack.
    fn weighted_cards(&self, deck: i64, now: Now) -> Result<Vec<(DeckCard, Option<u32>)>, Error> {
        self.cards_of(&self.deck_row(deck)?, now)
    }

    /// The cards of `row`, as [`User::weighted_cards`] gives them.
    fn cards_of(&self, row: &DeckRow, now: Now) -> Result<Vec<(DeckCard, Option<u32>)>, Error> {
        let items: Vec<ItemRow> = self.rows(
            &format!(
                "SELECT i.word_id, i.spelling, i.reading, i.rank, i.weight, c.state, c.due,
                   c.last_review, c.stability,
                   EXISTS (SELECT 1 FROM mark m WHERE m.word_id = i.word_id
                           AND m.spelling = i.spelling AND m.reading = i.reading) AS known
                 FROM ({}) i
                 LEFT JOIN card c ON c.word_id = i.word_id AND c.spelling = i.spelling
                   AND c.reading = i.reading
                 ORDER BY {}",
                row.items(),
                row.order()
            ),
            [],
        )?;
        Ok(items
            .into_iter()
            .map(|item| {
                let progress = match (
                    item.known,
                    item.state.as_deref(),
                    item.due,
                    item.last_review,
                ) {
                    (true, _, _, _) => CardProgress::Mature,
                    (false, None, _, _) => CardProgress::New,
                    (false, Some("review"), Some(due), Some(last)) if due - last >= MATURE => {
                        CardProgress::Mature
                    }
                    (false, Some("review"), _, _) => CardProgress::Young,
                    (false, Some(_), _, _) => CardProgress::Learning,
                };
                // A card the user marked has no chance of recall: they never reviewed it.
                let studied = !item.known && progress != CardProgress::New;
                let retrievability = match (studied, item.stability, item.last_review) {
                    (true, Some(stability), Some(last)) => {
                        Some(self.retrievability(stability, last, now))
                    }
                    _ => None,
                };
                let card = DeckCard {
                    key: CardKey::new(item.word_id, &item.spelling, &item.reading),
                    rank: item.rank,
                    progress,
                    retrievability,
                };
                (card, item.weight)
            })
            .collect())
    }

    /// The cards of a deck by their progress, the reviews due today, and the mean chance of
    /// recall of the cards that the user studies.
    pub fn deck_stats(&self, deck: i64, now: Now) -> Result<DeckStats, Error> {
        self.stats_of(&self.deck_row(deck)?, now)
    }

    /// The stats of `row`, as [`User::deck_stats`] gives them.
    fn stats_of(&self, row: &DeckRow, now: Now) -> Result<DeckStats, Error> {
        let cards = self.cards_of(row, now)?;
        let clock = self.clock(now);
        let tomorrow = clock.start(clock.day(now.time) + 1);
        let mut stats = DeckStats::default();
        let mut sum = 0.0;
        let mut studied = 0;
        // The weights of the cards, by their progress.
        let mut occurrences = Occurrences::default();
        for (card, card_weight) in &cards {
            if let Some(w) = card_weight {
                let part = match card.progress {
                    CardProgress::New => &mut occurrences.new,
                    CardProgress::Learning => &mut occurrences.learning,
                    CardProgress::Young => &mut occurrences.young,
                    CardProgress::Mature => &mut occurrences.mature,
                };
                *part = part.saturating_add(*w);
            }
            match card.progress {
                CardProgress::New => stats.new += 1,
                CardProgress::Learning => stats.learning += 1,
                CardProgress::Young => stats.young += 1,
                CardProgress::Mature => stats.mature += 1,
            }
            if let Some(r) = card.retrievability {
                sum += r;
                studied += 1;
            }
        }
        stats.due_today = self.count(
            &format!(
                "SELECT count(*) FROM ({}) i
                 JOIN card ON card.word_id = i.word_id AND card.spelling = i.spelling
                   AND card.reading = i.reading
                 WHERE card.due < ?1 AND {}",
                row.items(),
                super::queue::NOT_KNOWN
            ),
            [tomorrow],
        )?;
        stats.retrievability = (studied > 0).then(|| sum / studied as f32);
        stats.occurrences = occurrences.coverage().is_some().then_some(occurrences);
        Ok(stats)
    }
}

/// The milestones of the frequency deck: the most common cards, by rank. The last is every ranked
/// card.
const MILESTONES: [u32; 6] = [1_000, 2_000, 5_000, 10_000, 20_000, 50_000];

/// The user's progress in the frequency deck, which has no end: the milestone they are on, the
/// first that has a card they have not seen, and its cards by their progress.
#[derive(Debug, Clone, PartialEq)]
pub struct FrequencyProgress {
    /// The number of the most common cards of the milestone.
    pub top: u32,
    /// Whether the milestone is every ranked card.
    pub all: bool,
    /// The cards ranked up to `top`, less the grammar words among them.
    pub stats: DeckStats,
}

/// The milestone of a user whose first card not seen has the rank `first`, of `ranked` cards: the
/// first milestone that has it, or every card.
fn milestone(first: Option<u32>, ranked: u32) -> u32 {
    let first = first.unwrap_or(u32::MAX);
    MILESTONES
        .into_iter()
        .find(|&top| top >= first && top < ranked)
        .unwrap_or(ranked)
}

impl User {
    /// The user's progress in the frequency deck.
    pub fn frequency_progress(&self, now: Now) -> Result<FrequencyProgress, Error> {
        let row: DeckRow = self
            .row(
                "SELECT id, source, card_order FROM deck
                 WHERE source = 'builtin' AND source_id = ?1",
                [FREQUENCY],
            )?
            .ok_or(Error::NoDeck(0))?;
        let ranked = self.count("SELECT count(*) FROM content.card_frequency", [])?;
        // The rank of the first card that the user has not seen: the deck goes in the order of
        // the ranks.
        let first: Option<(Option<u32>,)> = self.row(
            &format!("SELECT min(i.rank) FROM ({}) i WHERE {UNSEEN}", row.items()),
            [],
        )?;
        let top = milestone(first.and_then(|(rank,)| rank), ranked);
        let stats = self.stats_of(
            &DeckRow {
                top: Some(top),
                ..row
            },
            now,
        )?;
        Ok(FrequencyProgress {
            top,
            all: top == ranked,
            stats,
        })
    }
}

/// A card of a word, for the deck of a pack.
#[derive(Deserialize)]
struct WordCard {
    spelling: String,
    reading: String,
}

impl User {
    /// Makes the deck of the words of each supplementary bundle that `dictionary` attached, or
    /// makes it again if the bundle changed since: the cards of the words of its sentences, the
    /// most frequent in them first. A core bundle, such as Tatoeba, has sentences of every word,
    /// so its words are no goal. A deck that is the goal stays the goal, and takes the title of
    /// the bundle.
    pub fn sync_pack_decks(&mut self, dictionary: &Dictionary) -> Result<(), Error> {
        for info in dictionary.bundles() {
            if info.role != BundleRole::Supplementary {
                continue;
            }
            let Some(fingerprint) = dictionary.bundle_fingerprint(&info.id)? else {
                continue;
            };
            let found: Option<(i64, Option<String>)> = self
                .conn
                .query_row(
                    "SELECT id, version FROM deck WHERE source = 'pack' AND source_id = ?1",
                    [&info.id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            if let Some((id, version)) = &found
                && version.as_deref() == Some(fingerprint.as_str())
            {
                self.conn.execute(
                    "UPDATE deck SET name = ?2 WHERE id = ?1 AND name != ?2",
                    params![id, info.title],
                )?;
                continue;
            }
            let words = dictionary.bundle_words(&info.id)?.unwrap_or_default();
            let items = self.pack_items(&words)?;
            let tx = self.conn.transaction()?;
            let id = match found {
                Some((id, _)) => {
                    tx.execute(
                        "UPDATE deck SET name = ?2, version = ?3 WHERE id = ?1",
                        params![id, info.title, fingerprint],
                    )?;
                    tx.execute("DELETE FROM deck_item WHERE deck_id = ?1", [id])?;
                    id
                }
                None => {
                    tx.execute(
                        "INSERT INTO deck (name, source, source_id, version, card_order)
                         VALUES (?1, 'pack', ?2, ?3, 'natural')",
                        params![info.title, info.id, fingerprint],
                    )?;
                    tx.last_insert_rowid()
                }
            };
            {
                let mut insert = tx.prepare(
                    "INSERT INTO deck_item (deck_id, position, word_id, spelling, reading, text,
                       weight)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                )?;
                for (position, (key, weight)) in (1..).zip(&items) {
                    let text = if key.spelling == key.reading {
                        key.spelling.clone()
                    } else {
                        format!("{}＝{}", key.spelling, key.reading)
                    };
                    insert.execute(params![
                        id,
                        position,
                        key.word_id,
                        key.spelling,
                        key.reading,
                        text,
                        weight
                    ])?;
                }
            }
            tx.commit()?;
        }
        Ok(())
    }

    /// Deletes the deck of the words of the bundle `bundle`, once its content pack is deleted,
    /// and the goal if it was. Its cards keep their reviews.
    pub fn forget_pack_deck(&mut self, bundle: &str) -> Result<(), Error> {
        self.conn.execute(
            "DELETE FROM deck WHERE source = 'pack' AND source_id = ?1",
            [bundle],
        )?;
        Ok(())
    }

    /// The cards of the words of a bundle, each with the times that it comes, the most frequent
    /// first, then by rank. A word comes as the card whose spelling the text of the sentence has,
    /// the best ranked if several do, or as its best ranked card if none does or the bundle did
    /// not find its text. A word that `content.db` does not have is left out.
    fn pack_items(&self, words: &[BundleWord]) -> Result<Vec<(CardKey, u32)>, Error> {
        let mut by_word: HashMap<u32, Vec<&BundleWord>> = HashMap::new();
        for word in words {
            by_word.entry(word.word_id).or_default().push(word);
        }
        let mut counts: HashMap<CardKey, (u32, Option<u32>)> = HashMap::new();
        for (word_id, texts) in by_word {
            let mut cards: Vec<(CardKey, Option<u32>)> = Vec::new();
            for card in self.rows::<WordCard>(CARDS_OF_WORD, [word_id])? {
                let key = CardKey::new(word_id, &card.spelling, &card.reading);
                if cards.iter().any(|(k, _)| *k == key) {
                    continue;
                }
                let rank = self
                    .row::<(Option<u32>,)>(
                        "SELECT rank FROM content.card_frequency
                         WHERE word_id = ?1 AND spelling = ?2 AND reading = ?3",
                        params![key.word_id, key.spelling, key.reading],
                    )?
                    .and_then(|(rank,)| rank);
                cards.push((key, rank));
            }
            // The best ranked first; those with no rank last, in the order of JMdict.
            cards.sort_by_key(|(_, rank)| (rank.is_none(), *rank));
            let Some(first) = cards.first() else {
                continue;
            };
            for word in texts {
                let (key, rank) = word
                    .text
                    .as_deref()
                    .and_then(|text| {
                        cards
                            .iter()
                            .find(|(key, _)| spelling_matches(text, &key.spelling))
                    })
                    .unwrap_or(first);
                counts.entry(key.clone()).or_insert((0, *rank)).0 += word.count;
            }
        }
        let mut items: Vec<(CardKey, u32, Option<u32>)> = counts
            .into_iter()
            .map(|(key, (count, rank))| (key, count, rank))
            .collect();
        items.sort_by(|(a, a_count, a_rank), (b, b_count, b_rank)| {
            b_count
                .cmp(a_count)
                .then((a_rank.is_none(), a_rank).cmp(&(b_rank.is_none(), b_rank)))
                .then(a.word_id.cmp(&b.word_id))
                .then(a.spelling.cmp(&b.spelling))
                .then(a.reading.cmp(&b.reading))
        });
        Ok(items
            .into_iter()
            .map(|(key, count, _)| (key, count))
            .collect())
    }
}

#[cfg(test)]
mod milestone_tests {
    use super::milestone;

    #[test]
    fn the_milestone_is_the_first_that_has_a_card_not_seen() {
        let ranked = 160_529;
        assert_eq!(milestone(Some(1), ranked), 1_000);
        assert_eq!(milestone(Some(1_000), ranked), 1_000);
        assert_eq!(milestone(Some(1_001), ranked), 2_000);
        assert_eq!(milestone(Some(4_321), ranked), 5_000);
        assert_eq!(milestone(Some(50_001), ranked), ranked);
        // Every card seen.
        assert_eq!(milestone(None, ranked), ranked);
        // Fewer cards than a milestone.
        assert_eq!(milestone(Some(3), 7), 7);
    }
}
