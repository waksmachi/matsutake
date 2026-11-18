//! The schema of `user.db`, as migrations. `PRAGMA user_version` counts the migrations that a
//! file has had. A migration never changes once a build ships it: a change of the schema is a new
//! migration.

use rusqlite_migration::{M, Migrations};

/// The first schema, as `Docs/learning-design.md` gives it.
const V1: &str = "
CREATE TABLE deck (
  id           INTEGER PRIMARY KEY,
  name         TEXT NOT NULL,
  source       TEXT NOT NULL CHECK (source IN ('builtin', 'bundle', 'app', 'import')),
  source_id    TEXT,                                  -- jiten-dr-2k, or the deck's id in a bundle
  version      TEXT,
  card_order   TEXT NOT NULL CHECK (card_order IN ('natural', 'frequency'))
) STRICT;

CREATE UNIQUE INDEX deck_source ON deck(source, source_id);

CREATE TABLE card (
  word_id      INTEGER NOT NULL,                      -- JMdict ent_seq
  spelling     TEXT NOT NULL,                         -- a written form or a reading, as JMdict
                                                      -- writes it
  reading      TEXT NOT NULL,                         -- as JMdict writes it
  state        TEXT NOT NULL CHECK (state IN ('learning', 'review', 'relearning')),
  step         INTEGER NOT NULL,                      -- the current step, for learning cards
  stability    REAL NOT NULL,                         -- FSRS, in days
  difficulty   REAL NOT NULL,                         -- FSRS, from 1 to 10
  due          INTEGER NOT NULL,                      -- unix time, in seconds
  last_review  INTEGER NOT NULL,
  reps         INTEGER NOT NULL,
  lapses       INTEGER NOT NULL,
  introduced   INTEGER NOT NULL,                      -- time of the first review
  deck_id      INTEGER REFERENCES deck(id) ON DELETE SET NULL,
                                                      -- the deck that introduced it
  PRIMARY KEY (word_id, spelling, reading)
) STRICT, WITHOUT ROWID;

CREATE INDEX card_due ON card(state, due);
CREATE INDEX card_introduced ON card(introduced);

CREATE TABLE review (
  id           INTEGER PRIMARY KEY,
  word_id      INTEGER NOT NULL,
  spelling     TEXT NOT NULL,
  reading      TEXT NOT NULL,
  reviewed_at  INTEGER NOT NULL,                      -- unix time, in seconds
  rating       INTEGER NOT NULL CHECK (rating BETWEEN 1 AND 4),
  kind         TEXT NOT NULL CHECK (kind IN ('learn', 'review', 'relearn', 'imported')),
  duration_ms  INTEGER,                               -- from showing the front to answering
  bundle       TEXT,                                  -- the sentence shown, if any
  sentence_id  INTEGER,
  before       TEXT                                   -- the card row before the review, as JSON,
                                                      -- for undo; NULL for a new card
) STRICT;

CREATE INDEX review_card ON review(word_id, spelling, reading, reviewed_at);

CREATE TABLE deck_item (
  deck_id      INTEGER NOT NULL REFERENCES deck(id) ON DELETE CASCADE,
  position     INTEGER NOT NULL,
  word_id      INTEGER,                               -- NULL if the item resolves to no card
  spelling     TEXT,
  reading      TEXT,
  text         TEXT NOT NULL,                         -- the item as its source wrote it
  PRIMARY KEY (deck_id, position)
) STRICT, WITHOUT ROWID;

CREATE INDEX deck_item_card ON deck_item(word_id, spelling, reading);

CREATE TABLE focus (
  deck_id      INTEGER PRIMARY KEY REFERENCES deck(id) ON DELETE CASCADE,
  priority     INTEGER NOT NULL UNIQUE                -- 1 is the first deck
) STRICT;

CREATE TABLE mark (
  word_id      INTEGER NOT NULL,
  spelling     TEXT NOT NULL,
  reading      TEXT NOT NULL,
  kind         TEXT NOT NULL CHECK (kind IN ('known', 'ignored')),
  marked_at    INTEGER NOT NULL,
  PRIMARY KEY (word_id, spelling, reading)
) STRICT, WITHOUT ROWID;

CREATE TABLE setting (
  key          TEXT PRIMARY KEY,
  value        TEXT NOT NULL
) STRICT;
";

/// Known is the only mark, and a mark says who set it: the user, or the setting `skip_basics`. No
/// build set a mark before, so the old table is empty.
const V2: &str = "
DROP TABLE mark;

CREATE TABLE mark (                                   -- the cards the user knows
  word_id      INTEGER NOT NULL,
  spelling     TEXT NOT NULL,
  reading      TEXT NOT NULL,
  source       TEXT NOT NULL CHECK (source IN ('user', 'basics')),
                                                      -- the user, or the setting skip_basics
  marked_at    INTEGER NOT NULL,
  PRIMARY KEY (word_id, spelling, reading)
) STRICT, WITHOUT ROWID;
";

pub(super) fn migrations() -> Migrations<'static> {
    Migrations::new(vec![M::up(V1), M::up(V2)])
}

#[cfg(test)]
mod tests {
    #[test]
    fn migrations_are_valid() {
        assert!(super::migrations().validate().is_ok());
    }
}
