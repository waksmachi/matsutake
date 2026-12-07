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

/// The log of the requests of Explain, for what they cost each day.
const V3: &str = "
CREATE TABLE explain_request (
  id                INTEGER PRIMARY KEY,
  requested_at      INTEGER NOT NULL,                 -- unix time, in seconds
  model             TEXT NOT NULL,                    -- the OpenRouter id
  cost              REAL,                             -- US dollars, if OpenRouter said
  prompt_tokens     INTEGER,
  completion_tokens INTEGER                           -- reasoning among them
) STRICT;

CREATE INDEX explain_request_time ON explain_request(requested_at);
";

/// The basics become the grammar words, which every open marks known, the basics among them: their
/// marks have the source `grammar`. The setting `skip_basics` goes.
const V4: &str = "
CREATE TABLE mark_new (                               -- the cards the user knows
  word_id      INTEGER NOT NULL,
  spelling     TEXT NOT NULL,
  reading      TEXT NOT NULL,
  source       TEXT NOT NULL CHECK (source IN ('user', 'grammar')),
                                                      -- the user, or the grammar words
  marked_at    INTEGER NOT NULL,
  PRIMARY KEY (word_id, spelling, reading)
) STRICT, WITHOUT ROWID;

INSERT INTO mark_new
SELECT word_id, spelling, reading, CASE source WHEN 'basics' THEN 'grammar' ELSE source END,
       marked_at
FROM mark;

DROP TABLE mark;
ALTER TABLE mark_new RENAME TO mark;

DELETE FROM setting WHERE key = 'skip_basics';
";

/// The log of the requests of the builds of content packs, for what each pack cost.
const V5: &str = "
CREATE TABLE pack_request (
  id                INTEGER PRIMARY KEY,
  requested_at      INTEGER NOT NULL,                 -- unix time, in seconds
  pack              TEXT NOT NULL,                    -- the id of the pack
  cost              REAL NOT NULL                     -- US dollars
) STRICT;
";

pub(super) fn migrations() -> Migrations<'static> {
    Migrations::new(vec![M::up(V1), M::up(V2), M::up(V3), M::up(V4), M::up(V5)])
}

#[cfg(test)]
mod tests {
    #[test]
    fn migrations_are_valid() {
        assert!(super::migrations().validate().is_ok());
    }

    #[test]
    fn the_basics_become_grammar() {
        let mut conn = rusqlite::Connection::open_in_memory().unwrap();
        super::migrations().to_version(&mut conn, 3).unwrap();
        conn.execute_batch(
            "INSERT INTO mark VALUES (2028920, 'は', 'は', 'basics', 1), (3, '一人', 'ひとり', 'user', 2);
             INSERT INTO setting VALUES ('skip_basics', '1');",
        )
        .unwrap();
        super::migrations().to_latest(&mut conn).unwrap();
        let marks: Vec<(String, String)> = conn
            .prepare("SELECT spelling, source FROM mark ORDER BY word_id DESC")
            .unwrap()
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(
            marks,
            [
                ("は".into(), "grammar".into()),
                ("一人".into(), "user".into())
            ]
        );
        let settings: u32 = conn
            .query_row("SELECT count(*) FROM setting", [], |row| row.get(0))
            .unwrap();
        assert_eq!(settings, 0);
    }
}
