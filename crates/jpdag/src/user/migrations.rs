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

/// The decks of the words of content packs (`source` `pack`, `source_id` the id of the bundle),
/// and the number of times that the card of an item comes in the sentences of its pack. SQLite
/// cannot change the check of a column, so `deck` is made again; `User::open` turns the foreign
/// keys off for the migrations ([`migrate`]), so dropping the old table leaves the rows that point
/// to it.
const V6: &str = "
CREATE TABLE deck_new (
  id           INTEGER PRIMARY KEY,
  name         TEXT NOT NULL,
  source       TEXT NOT NULL CHECK (source IN ('builtin', 'bundle', 'app', 'import', 'pack')),
  source_id    TEXT,                                  -- jiten-dr-2k, the deck's id in a bundle,
                                                      -- or the id of the bundle of a pack
  version      TEXT,                                  -- for a pack, what its words were made from
  card_order   TEXT NOT NULL CHECK (card_order IN ('natural', 'frequency'))
) STRICT;

INSERT INTO deck_new SELECT id, name, source, source_id, version, card_order FROM deck;
DROP TABLE deck;
ALTER TABLE deck_new RENAME TO deck;
CREATE UNIQUE INDEX deck_source ON deck(source, source_id);

ALTER TABLE deck_item ADD COLUMN weight INTEGER;      -- the times that the card comes in the
                                                      -- sentences of a pack, for its coverage
";

/// The focus, a list of decks in priority order, becomes the goal: one deck, or none. A user with
/// several decks in focus keeps the first.
const V7: &str = "
CREATE TABLE goal (
  id           INTEGER PRIMARY KEY CHECK (id = 1),    -- one row at most
  deck_id      INTEGER NOT NULL REFERENCES deck(id) ON DELETE CASCADE
) STRICT;

INSERT INTO goal SELECT 1, deck_id FROM focus ORDER BY priority LIMIT 1;
DROP TABLE focus;
";

/// The built-in decks of the first 2,000 and 5,000 cards become one deck of every ranked card, in
/// the order of their ranks: the frequency deck. A goal of either becomes the frequency deck, and so
/// do the cards that either introduced. A new `user.db`, which has no deck yet, gets the frequency
/// deck as `User::open` adds the built-in decks.
const V8: &str = "
INSERT INTO deck (name, source, source_id, card_order)
SELECT 'Frequency', 'builtin', 'frequency', 'natural'
WHERE EXISTS (SELECT 1 FROM deck WHERE source = 'builtin');

UPDATE goal SET deck_id = (SELECT id FROM deck WHERE source = 'builtin' AND source_id = 'frequency')
WHERE deck_id IN (SELECT id FROM deck
                  WHERE source = 'builtin' AND source_id IN ('jiten-dr-2k', 'jiten-dr-5k'));

UPDATE card SET deck_id = (SELECT id FROM deck WHERE source = 'builtin' AND source_id = 'frequency')
WHERE deck_id IN (SELECT id FROM deck
                  WHERE source = 'builtin' AND source_id IN ('jiten-dr-2k', 'jiten-dr-5k'));

DELETE FROM deck WHERE source = 'builtin' AND source_id IN ('jiten-dr-2k', 'jiten-dr-5k');
";

/// The entries that the user flagged as grammar in a debug build, as candidates for `FILLERS`.
/// Each card of them is a grammar word until the user unflags it.
const V9: &str = "
CREATE TABLE grammar_flag (
  word_id      INTEGER NOT NULL,                      -- the entry
  spelling     TEXT NOT NULL,                         -- the spelling flagged, as FILLERS has one
  flagged_at   INTEGER NOT NULL,
  PRIMARY KEY (word_id)
) STRICT, WITHOUT ROWID;
";

/// The sentences that the user flagged as misparsed for a card in a debug build: the bundle has
/// the card's word at the wrong place, or has another word there. A flagged sentence is no longer
/// the sentence of its card.
const V10: &str = "
CREATE TABLE misparse (
  bundle       TEXT NOT NULL,                         -- the id of the sentence's bundle
  sentence_id  INTEGER NOT NULL,                      -- the id of the sentence in its bundle
  word_id      INTEGER NOT NULL,                      -- the card
  spelling     TEXT NOT NULL,
  reading      TEXT NOT NULL,
  flagged_at   INTEGER NOT NULL,
  PRIMARY KEY (bundle, sentence_id, word_id, spelling, reading)
) STRICT, WITHOUT ROWID;
";

/// What the user wrote of a misparse when flagging it, if anything.
const V11: &str = "
ALTER TABLE misparse ADD COLUMN comment TEXT;
";

/// A flag is any issue with a sentence for its card, which the comment gives, not only a misparse.
/// Every build has the Flag button, not only a debug build.
const V12: &str = "
ALTER TABLE misparse RENAME TO sentence_flag;
";

/// Brings the schema of `conn` up to date, with the foreign keys off, as a migration that makes a
/// table again needs (the bundled SQLite turns them on by default), then turns them on.
pub(super) fn migrate(conn: &mut rusqlite::Connection) -> Result<(), rusqlite_migration::Error> {
    conn.pragma_update(None, "foreign_keys", false)?;
    migrations().to_latest(conn)?;
    conn.pragma_update(None, "foreign_keys", true)?;
    Ok(())
}

pub(super) fn migrations() -> Migrations<'static> {
    Migrations::new(vec![
        M::up(V1),
        M::up(V2),
        M::up(V3),
        M::up(V4),
        M::up(V5),
        M::up(V6).foreign_key_check(),
        M::up(V7).foreign_key_check(),
        M::up(V8).foreign_key_check(),
        M::up(V9),
        M::up(V10),
        M::up(V11),
        M::up(V12),
    ])
}

#[cfg(test)]
mod tests {
    #[test]
    fn migrations_are_valid() {
        assert!(super::migrations().validate().is_ok());
    }

    #[test]
    fn decks_keep_their_cards_and_the_first_in_focus_becomes_the_goal() {
        let mut conn = rusqlite::Connection::open_in_memory().unwrap();
        super::migrations().to_version(&mut conn, 5).unwrap();
        conn.execute_batch(
            "PRAGMA foreign_keys = ON;
             INSERT INTO deck VALUES (7, 'Mine', 'app', NULL, NULL, 'frequency');
             INSERT INTO deck VALUES (8, 'Other', 'app', NULL, NULL, 'natural');
             INSERT INTO deck_item VALUES (7, 1, 3, '一人', 'ひとり', '一人');
             INSERT INTO focus VALUES (8, 2), (7, 1);
             INSERT INTO card VALUES (3, '一人', 'ひとり', 'review', 0, 1.0, 5.0, 10, 5, 1, 0, 5, 7);",
        )
        .unwrap();
        super::migrate(&mut conn).unwrap();
        let kept: (i64, i64, i64, i64, Option<i64>) = conn
            .query_row(
                "SELECT (SELECT count(*) FROM deck_item WHERE deck_id = 7),
                        (SELECT count(*) FROM goal),
                        (SELECT deck_id FROM goal),
                        (SELECT deck_id FROM card),
                        (SELECT weight FROM deck_item)",
                [],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                    ))
                },
            )
            .unwrap();
        assert_eq!(kept, (1, 1, 7, 7, None));
        conn.execute(
            "INSERT INTO deck (name, source, source_id, card_order)
             VALUES ('Show', 'pack', 'show', 'natural')",
            [],
        )
        .unwrap();
        // A second goal is refused.
        assert!(conn.execute("INSERT INTO goal VALUES (2, 8)", []).is_err());
        // The foreign keys still point to the deck.
        conn.execute("DELETE FROM deck WHERE id = 7", []).unwrap();
        let left: (i64, i64, Option<i64>) = conn
            .query_row(
                "SELECT (SELECT count(*) FROM deck_item), (SELECT count(*) FROM goal),
                        (SELECT deck_id FROM card)",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!(left, (0, 0, None));
    }

    #[test]
    fn the_2k_and_5k_decks_become_the_frequency_deck() {
        let mut conn = rusqlite::Connection::open_in_memory().unwrap();
        super::migrations().to_version(&mut conn, 7).unwrap();
        conn.execute_batch(
            "INSERT INTO deck VALUES (1, 'Jiten dramas 2k', 'builtin', 'jiten-dr-2k', NULL, 'natural');
             INSERT INTO deck VALUES (2, 'Jiten dramas 5k', 'builtin', 'jiten-dr-5k', NULL, 'natural');
             INSERT INTO deck VALUES (7, 'Mine', 'app', NULL, NULL, 'natural');
             INSERT INTO goal VALUES (1, 2);
             INSERT INTO card VALUES (3, '一人', 'ひとり', 'review', 0, 1.0, 5.0, 10, 5, 1, 0, 5, 1);
             INSERT INTO card VALUES (4, '行く', 'いく', 'review', 0, 1.0, 5.0, 10, 5, 1, 0, 5, 7);",
        )
        .unwrap();
        super::migrate(&mut conn).unwrap();
        let decks: Vec<String> = conn
            .prepare("SELECT source_id FROM deck WHERE source = 'builtin'")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(decks, ["frequency"]);
        let frequency: i64 = conn
            .query_row(
                "SELECT id FROM deck WHERE source_id = 'frequency'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let goal: i64 = conn
            .query_row("SELECT deck_id FROM goal", [], |row| row.get(0))
            .unwrap();
        assert_eq!(goal, frequency);
        let cards: Vec<i64> = conn
            .prepare("SELECT deck_id FROM card ORDER BY word_id")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(cards, [frequency, 7]);
    }

    #[test]
    fn a_new_file_has_no_frequency_deck_until_it_opens() {
        let mut conn = rusqlite::Connection::open_in_memory().unwrap();
        super::migrate(&mut conn).unwrap();
        let decks: i64 = conn
            .query_row("SELECT count(*) FROM deck", [], |row| row.get(0))
            .unwrap();
        assert_eq!(decks, 0);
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
