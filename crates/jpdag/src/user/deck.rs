//! Decks and focus. A deck is an ordered set of cards. The focus is the decks that new cards come
//! from, in priority order.

use rusqlite::{OptionalExtension, params};
use serde::Deserialize;

use super::{CardKey, Error, User};

/// The built-in decks: the first cards by rank, as (source_id, name, number of cards).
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
                 FROM (SELECT word_id, spelling, reading, rank FROM content.card_frequency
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

    /// The SQL of the order of the cards of [`DeckRow::items`].
    fn order(&self) -> &'static str {
        match self.card_order {
            CardOrder::Natural => "position",
            CardOrder::Frequency => "rank IS NULL, rank, position",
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
