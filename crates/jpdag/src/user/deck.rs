//! Decks and focus. A deck is an ordered set of cards. The focus is the decks that new cards come
//! from, in priority order.

use rusqlite::{OptionalExtension, params};
use serde::Deserialize;

use super::{CardKey, Error, Now, User};

/// The built-in decks: the first cards by rank, as (source_id, name, number of cards). The grammar
/// words are left out, and the next cards take their place.
const BUILTIN: [(&str, &str, u32); 2] = [
    ("jiten-dr-2k", "Jiten dramas 2k", 2000),
    ("jiten-dr-5k", "Jiten dramas 5k", 5000),
];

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

/// A deck, and its place in the focus.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Deck {
    pub id: i64,
    pub name: String,
    pub source: DeckSource,
    pub source_id: Option<String>,
    pub version: Option<String>,
    pub card_order: CardOrder,
    /// The place of the deck in the focus, from 1, or `None` for a deck out of focus.
    pub priority: Option<u32>,
    /// The number of cards of the deck.
    pub size: u32,
}

/// Adds the built-in decks that `user.db` does not have. A new `user.db` focuses on the first.
pub(super) fn add_builtin_decks(conn: &rusqlite::Connection) -> Result<(), Error> {
    let first_open: bool =
        conn.query_row("SELECT NOT EXISTS (SELECT 1 FROM deck)", [], |r| r.get(0))?;
    for (source_id, name, _) in BUILTIN {
        conn.execute(
            "INSERT OR IGNORE INTO deck (name, source, source_id, card_order)
             VALUES (?1, 'builtin', ?2, 'natural')",
            [name, source_id],
        )?;
    }
    if first_open {
        conn.execute(
            "INSERT INTO focus (deck_id, priority)
             SELECT id, 1 FROM deck WHERE source = 'builtin' AND source_id = ?1",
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
    /// A review card with an interval of 21 days or more.
    Mature,
    /// Marked known.
    Known,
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
    pub known: u32,
    /// The cards of the deck due before the next day.
    pub due_today: u32,
    /// The mean chance that the user recalls the cards of the deck that they study, or `None` if
    /// they study none.
    pub retrievability: Option<f32>,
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
}

#[derive(Deserialize)]
struct DeckRow {
    id: i64,
    source: DeckSource,
    source_id: Option<String>,
    card_order: CardOrder,
}

impl DeckRow {
    /// The SQL of the cards of the deck, with the columns `word_id`, `spelling`, `reading`,
    /// `position`, and `rank`. An item that resolves to no card, or to a card that `content.db`
    /// no longer has, is left out.
    fn items(&self) -> String {
        if self.source == DeckSource::Builtin {
            let size = builtin_size(self.source_id.as_deref());
            return format!(
                "SELECT word_id, spelling, reading, rank,
                   row_number() OVER (ORDER BY rank, word_id, spelling, reading) AS position
                 FROM (SELECT f.word_id, f.spelling, f.reading, f.rank
                       FROM content.card_frequency f
                       WHERE NOT EXISTS (SELECT 1 FROM mark m
                                         WHERE m.source = 'grammar' AND m.word_id = f.word_id
                                           AND m.spelling = f.spelling AND m.reading = f.reading)
                       ORDER BY rank, word_id, spelling, reading LIMIT {size})"
            );
        }
        format!(
            "SELECT i.word_id, i.spelling, i.reading, f.rank, i.position
             FROM deck_item i
             LEFT JOIN content.card_frequency f
               ON f.word_id = i.word_id AND f.spelling = i.spelling AND f.reading = i.reading
             WHERE i.deck_id = {} AND i.word_id IS NOT NULL
               AND EXISTS (SELECT 1 FROM content.reading r
                           WHERE r.word_id = i.word_id AND r.text = i.reading)",
            self.id
        )
    }

    /// The SQL of the order of the cards of [`DeckRow::items`], whose rows the query calls `i`.
    fn order(&self) -> &'static str {
        match self.card_order {
            CardOrder::Natural => "i.position",
            CardOrder::Frequency => "i.rank IS NULL, i.rank, i.position",
        }
    }
}

fn builtin_size(source_id: Option<&str>) -> u32 {
    BUILTIN
        .iter()
        .find(|(id, _, _)| Some(*id) == source_id)
        .map_or(0, |&(_, _, size)| size)
}

/// The condition of a card `i` that the user has never seen and never marked.
const UNSEEN: &str = "
NOT EXISTS (SELECT 1 FROM card c
            WHERE c.word_id = i.word_id AND c.spelling = i.spelling AND c.reading = i.reading)
AND NOT EXISTS (SELECT 1 FROM mark m
                WHERE m.word_id = i.word_id AND m.spelling = i.spelling AND m.reading = i.reading)";

impl User {
    /// The decks: those in focus first, in priority order, then the others by name.
    pub fn decks(&self) -> Result<Vec<Deck>, Error> {
        let rows: Vec<DeckRow> = self.rows(
            "SELECT d.id, d.source, d.source_id, d.card_order FROM deck d
             LEFT JOIN focus f ON f.deck_id = d.id
             ORDER BY f.priority IS NULL, f.priority, d.name, d.id",
            [],
        )?;
        let mut decks = Vec::with_capacity(rows.len());
        for row in rows {
            let size = self.count(&format!("SELECT count(*) FROM ({})", row.items()), [])?;
            let deck: Option<Deck> = self.row(
                "SELECT d.id, d.name, d.source, d.source_id, d.version, d.card_order,
                   f.priority, ?2 AS size
                 FROM deck d LEFT JOIN focus f ON f.deck_id = d.id WHERE d.id = ?1",
                params![row.id, size],
            )?;
            decks.extend(deck);
        }
        Ok(decks)
    }

    /// Focuses on `decks`, in priority order: new cards come from the first, then the second, and
    /// so on. The other decks leave the focus.
    pub fn set_focus(&mut self, decks: &[i64]) -> Result<(), Error> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM focus", [])?;
        for (priority, &deck) in (1..).zip(decks) {
            let exists: bool = tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM deck WHERE id = ?1)",
                [deck],
                |r| r.get(0),
            )?;
            if !exists {
                return Err(Error::NoDeck(deck));
            }
            tx.execute(
                "INSERT OR IGNORE INTO focus (deck_id, priority) VALUES (?1, ?2)",
                [deck, priority],
            )?;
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

    /// The decks in focus, in priority order.
    fn focus(&self) -> Result<Vec<DeckRow>, Error> {
        self.rows(
            "SELECT d.id, d.source, d.source_id, d.card_order
             FROM focus f JOIN deck d ON d.id = f.deck_id ORDER BY f.priority",
            [],
        )
    }

    /// The next new card: the first card of the first deck in focus, in the order of the deck,
    /// that the user has never seen and never marked, and the deck.
    pub(super) fn next_new_card(&self) -> Result<Option<(CardKey, i64)>, Error> {
        for deck in self.focus()? {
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
            if let Some(key) = key {
                return Ok(Some((key, deck.id)));
            }
        }
        Ok(None)
    }

    /// The number of cards of the decks in focus that the user has never seen and never marked.
    /// A card in 2 decks counts once.
    pub(super) fn unseen_count(&self) -> Result<u32, Error> {
        let decks = self.focus()?;
        if decks.is_empty() {
            return Ok(0);
        }
        let union = decks
            .iter()
            .map(|d| format!("SELECT word_id, spelling, reading FROM ({})", d.items()))
            .collect::<Vec<_>>()
            .join(" UNION ");
        self.count(
            &format!("SELECT count(*) FROM ({union}) i WHERE {UNSEEN}"),
            [],
        )
    }
}

impl User {
    fn deck_row(&self, deck: i64) -> Result<DeckRow, Error> {
        self.row(
            "SELECT id, source, source_id, card_order FROM deck WHERE id = ?1",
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

    /// Makes an empty deck named `name`, out of focus, and gives its id.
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

    /// Deletes a deck that the user made. Its cards keep their reviews.
    pub fn delete_deck(&mut self, deck: i64) -> Result<(), Error> {
        self.own_deck(deck)?;
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM deck WHERE id = ?1", [deck])?;
        // The decks after it in focus move up.
        let decks: Vec<i64> = {
            let mut statement = tx.prepare("SELECT deck_id FROM focus ORDER BY priority")?;
            let rows = statement.query_map([], |r| r.get(0))?;
            rows.collect::<Result<_, _>>()?
        };
        tx.execute("DELETE FROM focus", [])?;
        for (priority, deck) in (1..).zip(decks) {
            tx.execute(
                "INSERT INTO focus (deck_id, priority) VALUES (?1, ?2)",
                [deck, priority],
            )?;
        }
        tx.commit()?;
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
        let row = self.deck_row(deck)?;
        let items: Vec<ItemRow> = self.rows(
            &format!(
                "SELECT i.word_id, i.spelling, i.reading, i.rank, c.state, c.due, c.last_review,
                   c.stability,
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
                    (true, _, _, _) => CardProgress::Known,
                    (false, None, _, _) => CardProgress::New,
                    (false, Some("review"), Some(due), Some(last)) if due - last >= MATURE => {
                        CardProgress::Mature
                    }
                    (false, Some("review"), _, _) => CardProgress::Young,
                    (false, Some(_), _, _) => CardProgress::Learning,
                };
                let studied = !matches!(progress, CardProgress::New | CardProgress::Known);
                let retrievability = match (studied, item.stability, item.last_review) {
                    (true, Some(stability), Some(last)) => {
                        Some(self.retrievability(stability, last, now))
                    }
                    _ => None,
                };
                DeckCard {
                    key: CardKey::new(item.word_id, &item.spelling, &item.reading),
                    rank: item.rank,
                    progress,
                    retrievability,
                }
            })
            .collect())
    }

    /// The cards of a deck by their progress, the reviews due today, and the mean chance of
    /// recall of the cards that the user studies.
    pub fn deck_stats(&self, deck: i64, now: Now) -> Result<DeckStats, Error> {
        let cards = self.deck_cards(deck, now)?;
        let clock = self.clock(now);
        let tomorrow = clock.start(clock.day(now.time) + 1);
        let mut stats = DeckStats::default();
        let mut sum = 0.0;
        let mut studied = 0;
        for card in &cards {
            match card.progress {
                CardProgress::New => stats.new += 1,
                CardProgress::Learning => stats.learning += 1,
                CardProgress::Young => stats.young += 1,
                CardProgress::Mature => stats.mature += 1,
                CardProgress::Known => stats.known += 1,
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
                self.deck_row(deck)?.items(),
                super::queue::NOT_KNOWN
            ),
            [tomorrow],
        )?;
        stats.retrievability = (studied > 0).then(|| sum / studied as f32);
        Ok(stats)
    }
}
