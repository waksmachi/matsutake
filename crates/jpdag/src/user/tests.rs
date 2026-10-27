//! Tests of the user's store. Each test builds a small `content.db`, a bundle, and a `user.db` in
//! temporary files.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use rusqlite::{Connection, params};

use super::*;
use crate::Dictionary;
use crate::schema::{
    BUNDLE_APPLICATION_ID, BUNDLE_SCHEMA_VERSION, CREATE_BUNDLE_TABLES, CREATE_TABLES,
};

/// 2026-10-26 12:00 UTC. The day of the tests starts at 04:00 UTC.
const NOON: i64 = 1_793_016_000;
const MINUTE: i64 = 60;
const HOUR: i64 = 3600;
const DAY_SECONDS: i64 = 86_400;

fn at(time: i64) -> Now {
    Now {
        time,
        utc_offset: 0,
    }
}

/// A temporary file, deleted when it drops.
struct Temp(PathBuf);

impl Temp {
    fn new(kind: &str) -> Temp {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let path = std::env::temp_dir().join(format!(
            "jpdag-user-{kind}-{}-{}.db",
            std::process::id(),
            COUNT.fetch_add(1, Ordering::Relaxed)
        ));
        remove(&path);
        Temp(path)
    }
}

fn remove(path: &Path) {
    for suffix in ["", "-wal", "-shm"] {
        let mut name = path.as_os_str().to_owned();
        name.push(suffix);
        let _ = fs::remove_file(name);
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        remove(&self.0);
    }
}

/// The words of the tests, each as (id, written forms, readings, glosses), and the cards with a
/// rank, each as (word_id, spelling, reading, rank).
const WORDS: &[(u32, &[&str], &[&str], &str)] = &[
    (1, &["日本"], &["にほん", "にっぽん"], "Japan"),
    (2, &["鳥"], &["とり", "トリ"], "bird"),
    (3, &["一人", "独り"], &["ひとり"], "one person"),
    (4, &["行く"], &["いく"], "to go"),
];

const CARDS: &[(u32, &str, &str, u32)] = &[
    (4, "行く", "いく", 1),
    (1, "日本", "にほん", 2),
    (3, "一人", "ひとり", 3),
    (2, "鳥", "とり", 4),
    (2, "トリ", "トリ", 5),
    (3, "独り", "ひとり", 6),
    (1, "日本", "にっぽん", 7),
];

/// The files of a test, and the store and the dictionary open on them.
struct Fixture {
    user: User,
    dictionary: Dictionary,
    _files: [Temp; 3],
}

fn content(path: &Path) {
    let conn = Connection::open(path).unwrap();
    conn.pragma_update(None, "foreign_keys", false).unwrap();
    conn.execute_batch(CREATE_TABLES).unwrap();
    conn.pragma_update(None, "user_version", SCHEMA_VERSION)
        .unwrap();
    let mut next = 1;
    for &(id, forms, readings, gloss) in WORDS {
        conn.execute("INSERT INTO word VALUES (?1)", [id]).unwrap();
        for (position, text) in (1..).zip(forms) {
            conn.execute(
                "INSERT INTO written_form VALUES (?1, ?2, ?3, ?4)",
                params![next, id, position, text],
            )
            .unwrap();
            next += 1;
        }
        for (position, text) in (1..).zip(readings) {
            conn.execute(
                "INSERT INTO reading VALUES (?1, ?2, ?3, ?4, 0)",
                params![next, id, position, text],
            )
            .unwrap();
            next += 1;
        }
        conn.execute("INSERT INTO sense VALUES (?1, ?2, 1, NULL)", [next, id])
            .unwrap();
        conn.execute(
            "INSERT INTO gloss VALUES (?1, 1, ?2, NULL)",
            params![next, gloss],
        )
        .unwrap();
        next += 1;
    }
    for &(word_id, spelling, reading, rank) in CARDS {
        conn.execute(
            "INSERT INTO card_frequency VALUES (?1, ?2, ?3, ?4)",
            params![word_id, spelling, reading, rank],
        )
        .unwrap();
    }
}

/// A bundle with sentences of 鳥 in each of its spellings.
fn bundle(path: &Path) {
    let conn = Connection::open(path).unwrap();
    conn.execute_batch(CREATE_BUNDLE_TABLES).unwrap();
    conn.pragma_update(None, "user_version", BUNDLE_SCHEMA_VERSION)
        .unwrap();
    conn.pragma_update(None, "application_id", BUNDLE_APPLICATION_ID)
        .unwrap();
    conn.execute(
        "INSERT INTO bundle VALUES ('test', 'Test', '2026-10-26', 'CC0', 'testers', NULL, NULL)",
        [],
    )
    .unwrap();
    let sentences: &[(i64, &str, u32, (u32, u32))] = &[
        (10, "鳥が飛ぶ。", 2, (0, 1)),
        (11, "とりが鳴く。", 2, (0, 2)),
        (12, "トリを見た。", 2, (0, 2)),
        (13, "あの鳥は青い。", 2, (2, 3)),
        (20, "一人で行った。", 4, (3, 5)),
    ];
    for &(id, text, word_id, (start, end)) in sentences {
        conn.execute(
            "INSERT INTO sentence VALUES (?1, ?2, NULL, NULL)",
            params![id, text],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO translation VALUES (?1, 1, 'eng', 'English', NULL)",
            [id],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sentence_word VALUES (?1, ?2, 1, NULL, ?3, ?4, 0)",
            params![word_id, id, start, end],
        )
        .unwrap();
    }
}

impl Fixture {
    fn new() -> Fixture {
        let files = [Temp::new("content"), Temp::new("bundle"), Temp::new("user")];
        content(&files[0].0);
        bundle(&files[1].0);
        let mut dictionary = Dictionary::open(&files[0].0).unwrap();
        dictionary.attach_bundle(&files[1].0).unwrap();
        let user = User::open(&files[2].0, &files[0].0).unwrap();
        Fixture {
            user,
            dictionary,
            _files: files,
        }
    }

    fn reopen(&mut self) {
        let user = User::open(&self._files[2].0, &self._files[0].0).unwrap();
        self.user = user;
    }

    fn next(&self, time: i64) -> Option<ReviewCard> {
        self.user.next_card(&self.dictionary, at(time)).unwrap()
    }

    /// Answers the next card at `time`, and gives its key.
    fn answer(&mut self, time: i64, rating: Rating) -> CardKey {
        let card = self.next(time).expect("a card is due");
        let sentence = card.sentence.as_ref().map(|s| (s.bundle.as_str(), s.id));
        self.user
            .answer(
                &card.key,
                card.deck_id,
                rating,
                sentence,
                Some(3000),
                at(time),
            )
            .unwrap();
        card.key
    }

    /// Adds a deck of `cards` in that order, as a deck made in the app.
    fn deck(&self, name: &str, cards: &[(u32, &str, &str)]) -> i64 {
        let conn = &self.user.conn;
        conn.execute(
            "INSERT INTO deck (name, source, card_order) VALUES (?1, 'app', 'natural')",
            [name],
        )
        .unwrap();
        let deck = conn.last_insert_rowid();
        for (position, (word_id, spelling, reading)) in (1..).zip(cards) {
            conn.execute(
                "INSERT INTO deck_item VALUES (?1, ?2, ?3, ?4, ?5, ?4)",
                params![deck, position, word_id, spelling, reading],
            )
            .unwrap();
        }
        deck
    }

    fn deck_id(&self, source_id: &str) -> i64 {
        self.user
            .decks()
            .unwrap()
            .into_iter()
            .find(|d| d.source_id.as_deref() == Some(source_id))
            .unwrap()
            .id
    }
}

fn key(word_id: u32, spelling: &str, reading: &str) -> CardKey {
    CardKey::new(word_id, spelling, reading)
}

#[test]
fn a_new_store_focuses_on_the_first_builtin_deck() {
    let mut fixture = Fixture::new();
    let decks = fixture.user.decks().unwrap();
    let names: Vec<(&str, Option<u32>, u32)> = decks
        .iter()
        .map(|d| (d.name.as_str(), d.priority, d.size))
        .collect();
    // The test content has 7 ranked cards, fewer than each deck takes.
    assert_eq!(
        names,
        [
            ("Jiten dramas 2k", Some(1), 7),
            ("Jiten dramas 5k", None, 7)
        ]
    );
    // Opening again neither adds decks nor changes the focus.
    fixture.user.set_focus(&[]).unwrap();
    fixture.reopen();
    let decks = fixture.user.decks().unwrap();
    assert_eq!(decks.len(), 2);
    assert!(decks.iter().all(|d| d.priority.is_none()));
}

#[test]
fn new_cards_come_in_the_order_of_the_deck() {
    let mut fixture = Fixture::new();
    let first = fixture.next(NOON).unwrap();
    assert_eq!(first.key, key(4, "行く", "いく"));
    assert_eq!(first.state, None);
    assert_eq!(
        first.counts,
        QueueCounts {
            learning: 0,
            review: 0,
            new: 7
        }
    );
    assert_eq!(
        first.word.as_ref().unwrap().senses[0].glosses[0].text,
        "to go"
    );
    // Again, Hard, and Good are steps of minutes, and Easy is days.
    assert_eq!(first.intervals[0], MINUTE);
    assert_eq!(first.intervals[2], 10 * MINUTE);
    assert!(first.intervals[3] > DAY_SECONDS);
    fixture.answer(NOON, Rating::Good);
    let second = fixture.next(NOON + 1).unwrap();
    assert_eq!(second.key, key(1, "日本", "にほん"));
    assert_eq!(
        second.counts,
        QueueCounts {
            learning: 1,
            review: 0,
            new: 6
        }
    );
}

#[test]
fn a_due_learning_card_comes_before_the_new_cards() {
    let mut fixture = Fixture::new();
    fixture.answer(NOON, Rating::Again);
    // 1 minute later, 行く is due again.
    assert_eq!(
        fixture.next(NOON + MINUTE).unwrap().key,
        key(4, "行く", "いく")
    );
    assert_eq!(
        fixture.next(NOON + 30).unwrap().key,
        key(1, "日本", "にほん")
    );
}

#[test]
fn a_card_in_2_decks_is_introduced_once() {
    let mut fixture = Fixture::new();
    let mine = fixture.deck("Mine", &[(2, "鳥", "とり"), (4, "行く", "いく")]);
    let builtin = fixture.deck_id("jiten-dr-2k");
    fixture.user.set_focus(&[mine, builtin]).unwrap();
    let mut seen = Vec::new();
    for i in 0..7 {
        seen.push(fixture.answer(NOON + i, Rating::Easy));
    }
    assert_eq!(
        seen,
        [
            key(2, "鳥", "とり"),
            key(4, "行く", "いく"),
            key(1, "日本", "にほん"),
            key(3, "一人", "ひとり"),
            key(2, "トリ", "トリ"),
            key(3, "独り", "ひとり"),
            key(1, "日本", "にっぽん"),
        ]
    );
    // Each card has its deck, and nothing is left today.
    let decks: Vec<i64> = fixture
        .user
        .rows::<(Option<i64>,)>("SELECT deck_id FROM card ORDER BY introduced, word_id", [])
        .unwrap()
        .into_iter()
        .map(|(d,)| d.unwrap())
        .collect();
    assert_eq!(decks[..2], [mine, mine]);
    assert!(decks[2..].iter().all(|&d| d == builtin));
    assert_eq!(fixture.next(NOON + 10), None);
}

#[test]
fn the_new_cards_of_a_day_stop_at_the_limit() {
    let mut fixture = Fixture::new();
    fixture.user.set_setting("new_per_day", "2").unwrap();
    fixture.answer(NOON, Rating::Easy);
    fixture.answer(NOON, Rating::Easy);
    assert_eq!(fixture.next(NOON).map(|c| c.key), None);
    // The next day starts at 04:00, and brings 2 more.
    let tomorrow = NOON + 16 * HOUR + 1;
    let card = fixture.next(tomorrow).unwrap();
    assert_eq!(card.key, key(3, "一人", "ひとり"));
    assert_eq!(card.counts.new, 2);
}

#[test]
fn a_backlog_of_reviews_pauses_the_new_cards() {
    let mut fixture = Fixture::new();
    fixture.user.set_setting("review_limit", "1").unwrap();
    fixture.answer(NOON, Rating::Easy);
    fixture.answer(NOON, Rating::Easy);
    // Both are due in a week or so, and 2 reviews are more than the limit.
    let later = NOON + 30 * DAY_SECONDS;
    let card = fixture.next(later).unwrap();
    assert_eq!(card.state, Some(State::Review));
    assert_eq!(card.counts.new, 0);
    assert_eq!(card.counts.review, 2);
}

#[test]
fn the_least_recalled_review_comes_first() {
    let mut fixture = Fixture::new();
    let first = fixture.answer(NOON, Rating::Good);
    fixture.answer(NOON + MINUTE, Rating::Easy);
    // Good on its last step graduates 行く with a shorter interval than Easy gives 日本, so
    // after 2 months, 行く is the less likely to be recalled.
    assert_eq!(fixture.answer(NOON + 11 * MINUTE, Rating::Good), first);
    let later = NOON + 60 * DAY_SECONDS;
    assert_eq!(fixture.next(later).unwrap().key, first);
}

#[test]
fn learning_cards_due_later_today_come_when_nothing_else_is_left() {
    let mut fixture = Fixture::new();
    fixture.user.set_setting("new_per_day", "1").unwrap();
    fixture.answer(NOON, Rating::Good);
    // The card is due in 10 minutes, and the day has nothing else.
    let card = fixture.next(NOON + MINUTE).unwrap();
    assert_eq!(card.key, key(4, "行く", "いく"));
    fixture.answer(NOON + MINUTE, Rating::Good);
    assert_eq!(fixture.next(NOON + 2 * MINUTE), None);
}

#[test]
fn undo_restores_the_card_before_the_review() {
    let mut fixture = Fixture::new();
    let first = fixture.answer(NOON, Rating::Good);
    let before = fixture.user.card_row(&first).unwrap().unwrap();
    fixture.answer(NOON + 11 * MINUTE, Rating::Good);
    assert_eq!(
        fixture.user.card_row(&first).unwrap().unwrap().state,
        State::Review
    );
    assert_eq!(fixture.user.undo().unwrap(), Some(first.clone()));
    assert_eq!(fixture.user.card_row(&first).unwrap().unwrap(), before);
    // Undoing the first review makes the card new again.
    assert_eq!(fixture.user.undo().unwrap(), Some(first.clone()));
    assert_eq!(fixture.user.card_row(&first).unwrap(), None);
    assert_eq!(fixture.user.undo().unwrap(), None);
    assert_eq!(fixture.next(NOON).unwrap().key, first);
}

#[test]
fn a_card_shows_a_sentence_with_its_own_spelling() {
    let mut fixture = Fixture::new();
    let mine = fixture.deck(
        "Birds",
        &[(2, "とり", "とり"), (2, "トリ", "トリ"), (2, "鳥", "とり")],
    );
    fixture.user.set_focus(&[mine]).unwrap();
    let card = fixture.next(NOON).unwrap();
    let sentence = card.sentence.unwrap();
    assert_eq!(sentence.text, "とりが鳴く。");
    assert_eq!((sentence.word_start, sentence.word_end), (Some(0), Some(2)));
    fixture.answer(NOON, Rating::Easy);
    assert_eq!(
        fixture.next(NOON).unwrap().sentence.unwrap().text,
        "トリを見た。"
    );
    fixture.answer(NOON, Rating::Easy);
    // 鳥 has 2 sentences. Each review avoids the sentences of the last reviews.
    let first = fixture.next(NOON).unwrap().sentence.unwrap();
    assert!(["鳥が飛ぶ。", "あの鳥は青い。"].contains(&first.text.as_str()));
    fixture.answer(NOON, Rating::Again);
    let second = fixture.next(NOON + MINUTE).unwrap().sentence.unwrap();
    assert_ne!(first.text, second.text);
    if second.text == "あの鳥は青い。" {
        assert_eq!((second.word_start, second.word_end), (Some(2), Some(3)));
    }
}

#[test]
fn a_card_with_no_sentence_shows_none() {
    let fixture = Fixture::new();
    // The sentence of 行く has it as 行った.
    let card = fixture.next(NOON).unwrap();
    assert_eq!(card.key, key(4, "行く", "いく"));
    assert_eq!(card.sentence.unwrap().text, "一人で行った。");
    let sentence = fixture.dictionary.card_sentence(1, "日本", &[], 0).unwrap();
    assert_eq!(sentence, None);
}

#[test]
fn settings_are_checked_and_kept() {
    let mut fixture = Fixture::new();
    assert!(
        fixture
            .user
            .set_setting("desired_retention", "1.5")
            .is_err()
    );
    assert!(fixture.user.set_setting("rollover_hour", "24").is_err());
    assert!(fixture.user.set_setting("learning_steps", "1 m").is_err());
    assert!(fixture.user.set_setting("colour", "red").is_err());
    fixture
        .user
        .set_setting("learning_steps", "30 300 3600")
        .unwrap();
    fixture.reopen();
    assert_eq!(fixture.user.settings().learning_steps, [30, 300, 3600]);
    assert_eq!(fixture.user.settings().new_per_day, 20);
}

#[test]
fn days_start_at_the_rollover_hour_in_the_users_zone() {
    // 03:59 in Japan is the day before 04:00.
    let japan = Now {
        time: 0,
        utc_offset: 9 * 3600,
    };
    let clock = Clock::new(japan, 4);
    let four = clock.start(clock.day(NOON));
    assert_eq!(clock.day(four - 1) + 1, clock.day(four));
    // 04:00 in Japan is 19:00 UTC.
    assert_eq!(four.rem_euclid(DAY_SECONDS), 19 * HOUR);
}

#[test]
fn the_path_of_a_uri_is_escaped() {
    assert_eq!(
        uri_path(Path::new("/Users/a b/Application Support/c?d.db")),
        "/Users/a%20b/Application%20Support/c%3Fd.db"
    );
}

#[test]
fn review_days_count_the_answers_of_each_day() {
    let mut fixture = Fixture::new();
    fixture.answer(NOON - 2 * DAY_SECONDS, Rating::Good);
    fixture.answer(NOON, Rating::Again);
    fixture.answer(NOON + MINUTE, Rating::Good);
    // 03:00 of the next day is before the rollover at 04:00, so it counts for today.
    fixture.answer(NOON + 15 * HOUR, Rating::Good);
    let days = fixture.user.review_days(at(NOON + 15 * HOUR), 4).unwrap();
    assert_eq!(days.counts, [0, 1, 0, 3]);
    assert_eq!(days.today - days.first_day, 3);
    // Day numbers count days since 1970-01-01: 2026-10-26 is day 20,752.
    assert_eq!(days.today, 20_752);
}
