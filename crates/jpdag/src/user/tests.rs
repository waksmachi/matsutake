//! Tests of the user's store. Each test builds a small `content.db`, a bundle, and a `user.db` in
//! temporary files.

use std::collections::HashSet;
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
    (DOG, &["犬"], &["いぬ"], "dog"),
];

/// A word with no rank, whose sentences have other words, to score them.
const DOG: u32 = 6;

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
        "INSERT INTO bundle VALUES ('test', 'Test', '2026-10-26', 'CC0', 'testers', NULL, NULL, 'core')",
        [],
    )
    .unwrap();
    let sentences: &[(i64, &str, u32, (u32, u32))] = &[
        (10, "鳥が飛ぶ。", 2, (0, 1)),
        (11, "とりが鳴く。", 2, (0, 2)),
        (12, "トリを見た。", 2, (0, 2)),
        (13, "あの鳥は青い。", 2, (2, 3)),
        (20, "一人で行った。", 4, (3, 5)),
        (30, "犬と一人で行く。", DOG, (0, 1)),
        (31, "日本の一人の犬。", DOG, (6, 7)),
        (32, "犬で行く。", DOG, (0, 1)),
        (33, "犬。", DOG, (0, 1)),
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
    // The other words of the sentences of 犬, each as (sentence, word, span).
    let others: &[(i64, u32, (u32, u32))] = &[
        (30, 3, (2, 4)),
        (30, 4, (5, 7)),
        (31, 1, (0, 2)),
        (31, 3, (3, 5)),
        (32, 4, (2, 4)),
    ];
    for (position, &(id, word_id, (start, end))) in (2..).zip(others) {
        conn.execute(
            "INSERT INTO sentence_word VALUES (?1, ?2, ?3, NULL, ?4, ?5, 0)",
            params![word_id, id, position, start, end],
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
                "INSERT INTO deck_item (deck_id, position, word_id, spelling, reading, text)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?4)",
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
fn a_new_store_has_the_frequency_deck_as_its_goal() {
    let mut fixture = Fixture::new();
    let decks = fixture.user.decks().unwrap();
    let names: Vec<(&str, bool, u32)> = decks
        .iter()
        .map(|d| (d.name.as_str(), d.is_goal, d.size))
        .collect();
    // The frequency deck has every ranked card: the test content has 7.
    assert_eq!(names, [("Frequency", true, 7)]);
    // Opening again neither adds decks nor changes the goal.
    fixture.user.set_goal(None).unwrap();
    fixture.reopen();
    let decks = fixture.user.decks().unwrap();
    assert_eq!(decks.len(), 1);
    assert!(decks.iter().all(|d| !d.is_goal));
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
    let builtin = fixture.deck_id("frequency");
    fixture.user.set_goal(Some(mine)).unwrap();
    let mut seen = Vec::new();
    for i in 0..2 {
        seen.push(fixture.answer(NOON + i, Rating::Easy));
    }
    // The goal has no new card left, so none comes until the user chooses another.
    assert_eq!(fixture.next(NOON + 2), None);
    fixture.user.set_goal(Some(builtin)).unwrap();
    for i in 2..7 {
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
fn new_cards_spread_evenly_among_the_reviews() {
    let mut fixture = Fixture::new();
    for _ in 0..4 {
        fixture.answer(NOON, Rating::Easy);
    }
    fixture.user.set_setting("new_per_day", "2").unwrap();
    // A month later, the 4 cards are due, with 2 new cards: a new card after every 2 reviews or
    // so, starting with a review.
    let later = NOON + 30 * DAY_SECONDS;
    let mut kinds = String::new();
    while let Some(card) = fixture.next(later) {
        kinds.push(if card.state.is_none() { 'N' } else { 'R' });
        fixture.answer(later, Rating::Easy);
    }
    assert_eq!(kinds, "RNRRNR");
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
    fixture.user.set_goal(Some(mine)).unwrap();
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
    // 行く has 3 sentences, and 一人で行った。 has it as 行った, with no other word.
    let card = fixture.next(NOON).unwrap();
    assert_eq!(card.key, key(4, "行く", "いく"));
    assert_eq!(card.sentence.unwrap().text, "一人で行った。");
    // The sentences of 一人 write it 一人, never 独り.
    let sentence = fixture
        .dictionary
        .card_sentence(3, "独り", &[], &[], None, 0)
        .unwrap();
    assert_eq!(sentence, None);
}

#[test]
fn a_flagged_sentence_is_not_the_sentence_of_its_card() {
    let mut fixture = Fixture::new();
    // 行く has 3 sentences; 一人で行った。 is the only one within its budget.
    let card = fixture.next(NOON).unwrap();
    let go = card.key.clone();
    let first = card.sentence.unwrap();
    assert_eq!(first.text, "一人で行った。");
    fixture
        .user
        .flag_sentence(
            &go,
            &first.bundle,
            first.id,
            Some("行った is not 行く here"),
        )
        .unwrap();
    let comment: Option<String> = fixture
        .user
        .conn
        .query_row("SELECT comment FROM sentence_flag", [], |row| row.get(0))
        .unwrap();
    assert_eq!(comment.as_deref(), Some("行った is not 行く here"));
    // The card has another of its sentences, though it costs more than the budget.
    let mut flagged = vec![first.id];
    while let Some(sentence) = fixture.next(NOON).unwrap().sentence {
        assert!(!flagged.contains(&sentence.id));
        fixture
            .user
            .flag_sentence(&go, &sentence.bundle, sentence.id, None)
            .unwrap();
        flagged.push(sentence.id);
    }
    // With each of them flagged, the card has none.
    assert_eq!(flagged.len(), 3);
    assert_eq!(fixture.next(NOON).unwrap().key, go);
    // An unflagged sentence is the card's again.
    fixture
        .user
        .unflag_sentence(&go, &first.bundle, first.id)
        .unwrap();
    assert_eq!(
        fixture.next(NOON).unwrap().sentence.unwrap().text,
        "一人で行った。"
    );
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
    assert!(fixture.user.set_setting("explain_model", "").is_err());
    assert!(
        fixture
            .user
            .set_setting("explain_reasoning", "max")
            .is_err()
    );
    assert_eq!(fixture.user.settings().explain_model, "openai/gpt-6.1-sol");
    assert_eq!(fixture.user.settings().explain_reasoning, None);
    fixture
        .user
        .set_setting("explain_model", "openai/gpt-6-luna")
        .unwrap();
    fixture
        .user
        .set_setting("explain_reasoning", "low")
        .unwrap();
    fixture
        .user
        .set_setting("learning_steps", "30 300 3600")
        .unwrap();
    fixture
        .user
        .set_setting("bundles_off", "tatoeba show-s1")
        .unwrap();
    fixture.reopen();
    assert_eq!(fixture.user.settings().learning_steps, [30, 300, 3600]);
    assert_eq!(fixture.user.settings().bundles_off, ["tatoeba", "show-s1"]);
    assert_eq!(fixture.user.settings().new_per_day, 20);
    assert_eq!(fixture.user.settings().explain_model, "openai/gpt-6-luna");
    assert_eq!(
        fixture.user.settings().explain_reasoning.as_deref(),
        Some("low")
    );
    fixture.user.set_setting("explain_reasoning", "").unwrap();
    assert_eq!(fixture.user.settings().explain_reasoning, None);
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

#[test]
fn explain_days_count_the_costs_of_each_day() {
    let fixture = Fixture::new();
    let log = |time, cost| {
        fixture
            .user
            .log_explain_request(time, "openai/gpt-6.1-sol", cost, Some(500), Some(1200))
            .unwrap()
    };
    log(NOON - 2 * DAY_SECONDS, Some(0.01));
    log(NOON, Some(0.02));
    // A request whose cost OpenRouter did not give counts, and costs nothing.
    log(NOON + MINUTE, None);
    // 03:00 of the next day is before the rollover at 04:00, so it counts for today.
    log(NOON + 15 * HOUR, Some(0.005));
    let days = fixture.user.explain_days(at(NOON + 15 * HOUR), 4).unwrap();
    let costs: Vec<f64> = days
        .costs
        .iter()
        .map(|c| (c * 1000.0).round() / 1000.0)
        .collect();
    assert_eq!(costs, [0.0, 0.01, 0.0, 0.025]);
    assert_eq!(days.today, 20_752);
}

#[test]
fn the_cost_of_each_pack_and_in_all() {
    let fixture = Fixture::new();
    let user = &fixture.user;
    assert!(user.pack_costs().unwrap().is_empty());
    assert_eq!(user.spent().unwrap(), 0.0);
    user.log_pack_request(NOON, "show", 0.25).unwrap();
    user.log_pack_request(NOON + MINUTE, "film", 1.0).unwrap();
    user.log_pack_request(NOON + 2 * MINUTE, "show", 0.5)
        .unwrap();
    user.log_explain_request(NOON, "openai/gpt-6.1-sol", Some(0.125), None, None)
        .unwrap();
    user.log_explain_request(NOON, "openai/gpt-6.1-sol", None, None, None)
        .unwrap();
    let costs = user.pack_costs().unwrap();
    let got: Vec<_> = costs
        .iter()
        .map(|c| (c.pack.as_str(), c.cost, c.last))
        .collect();
    assert_eq!(
        got,
        [
            ("show", 0.75, NOON + 2 * MINUTE),
            ("film", 1.0, NOON + MINUTE)
        ]
    );
    assert_eq!(user.spent().unwrap(), 1.875);
}

#[test]
fn a_known_card_leaves_review_and_comes_back_where_it_left_off() {
    let mut fixture = Fixture::new();
    let first = fixture.answer(NOON, Rating::Again);
    fixture.user.mark_known(&first).unwrap();
    // Due again in 1 minute, but known: the next card is new.
    assert_eq!(
        fixture.next(NOON + MINUTE).unwrap().key,
        key(1, "日本", "にほん")
    );
    assert_eq!(fixture.next(NOON + MINUTE).unwrap().counts.learning, 0);
    fixture.user.unmark(&first).unwrap();
    let back = fixture.next(NOON + MINUTE).unwrap();
    assert_eq!(back.key, first);
    assert_eq!(back.state, Some(State::Learning));
}

#[test]
fn a_known_card_is_never_introduced() {
    let mut fixture = Fixture::new();
    fixture.user.mark_known(&key(4, "行く", "いく")).unwrap();
    assert_eq!(fixture.next(NOON).unwrap().key, key(1, "日本", "にほん"));
}

#[test]
fn a_flagged_entry_is_grammar_until_it_is_unflagged() {
    let mut fixture = Fixture::new();
    let go = key(4, "行く", "いく");
    let builtin = fixture.deck_id("frequency");
    let size = |fixture: &Fixture| {
        fixture
            .user
            .decks()
            .unwrap()
            .into_iter()
            .find(|d| d.id == builtin)
            .unwrap()
            .size
    };
    let before = size(&fixture);
    fixture.user.flag_grammar(&go).unwrap();
    assert_eq!(
        fixture.user.grammar_flags().unwrap(),
        [(4, "行く".to_owned())]
    );
    // Each card of the entry is a grammar word: known, and in no deck.
    assert!(fixture.user.is_known(&go).unwrap());
    let cards = fixture.user.deck_cards(builtin, at(NOON)).unwrap();
    assert!(cards.iter().all(|c| c.key.word_id != 4));
    assert!(size(&fixture) < before);
    // It stays flagged when the file opens again.
    fixture.reopen();
    assert!(fixture.user.is_known(&go).unwrap());
    fixture.user.unflag_grammar(&go).unwrap();
    assert!(fixture.user.grammar_flags().unwrap().is_empty());
    assert!(!fixture.user.is_known(&go).unwrap());
    assert_eq!(size(&fixture), before);
}

#[test]
fn each_open_marks_the_grammar_words_and_unmarks_the_others() {
    let mut fixture = Fixture::new();
    // 一人 is a particle here, every sense of it; 行く is a verb that also helps verbs.
    let content = fixture._files[0].0.clone();
    Connection::open(&content)
        .unwrap()
        .execute_batch(
            "INSERT INTO tag VALUES (1, 'pos', 'prt', NULL), (2, 'pos', 'aux-v', NULL),
                                    (3, 'pos', 'v5k-s', NULL);
             INSERT INTO sense_tag SELECT id, 1 FROM sense WHERE word_id = 3;
             INSERT INTO sense VALUES (900, 4, 2, NULL);
             INSERT INTO sense_tag SELECT id, 3 FROM sense WHERE word_id = 4 AND position = 1;
             INSERT INTO sense_tag VALUES (900, 2);
             INSERT INTO card_frequency VALUES (4, 'い', 'い', 50);",
        )
        .unwrap();
    let ha = key(BASICS[0].0, BASICS[0].1, BASICS[0].2);
    let alone = key(3, "一人", "ひとり");
    let go = key(4, "行く", "いく");
    // A card of 1 kana is grammar, whatever its entry.
    let one_kana = key(4, "い", "い");
    fixture.user.mark_known(&key(3, "独り", "ひとり")).unwrap();
    fixture.reopen();
    assert!(fixture.user.is_known(&ha).unwrap());
    assert!(fixture.user.is_known(&alone).unwrap());
    assert!(!fixture.user.is_known(&go).unwrap());
    assert!(fixture.user.is_known(&one_kana).unwrap());
    // The built-in decks leave the grammar words out.
    let builtin = fixture.deck_id("frequency");
    let cards = fixture.user.deck_cards(builtin, at(NOON)).unwrap();
    let keys: Vec<CardKey> = cards.into_iter().map(|c| c.key).collect();
    assert!(!keys.contains(&alone));
    assert!(keys.contains(&go));
    // Nor has any other deck, nor the stats of one: the user does not know them by being new.
    let mine = fixture.user.create_deck("Mine").unwrap();
    fixture.user.add_to_deck(mine, &alone).unwrap();
    fixture.user.add_to_deck(mine, &go).unwrap();
    let cards = fixture.user.deck_cards(mine, at(NOON)).unwrap();
    assert_eq!(
        cards.into_iter().map(|c| c.key).collect::<Vec<_>>(),
        std::slice::from_ref(&go)
    );
    let stats = fixture.user.deck_stats(mine, at(NOON)).unwrap();
    assert_eq!((stats.new, stats.mature), (1, 0));
    let stats = fixture.user.frequency_progress(at(NOON)).unwrap().stats;
    let size = fixture
        .user
        .decks()
        .unwrap()
        .into_iter()
        .find(|d| d.id == builtin)
        .unwrap()
        .size;
    assert_eq!(stats.new + stats.mature, size);
    // A new content.db where 一人 is no particle: its mark goes, and the user's own mark of 独り
    // stays.
    Connection::open(&content)
        .unwrap()
        .execute_batch("DELETE FROM sense_tag WHERE tag_id = 1")
        .unwrap();
    fixture.reopen();
    assert!(!fixture.user.is_known(&alone).unwrap());
    assert!(fixture.user.is_known(&key(3, "独り", "ひとり")).unwrap());
    assert!(fixture.user.set_setting("skip_grammar", "1").is_err());
}

#[test]
fn a_word_lists_its_cards_with_their_status() {
    let mut fixture = Fixture::new();
    let mine = fixture.deck("Mine", &[(3, "独り", "ひとり")]);
    fixture.user.set_goal(Some(mine)).unwrap();
    fixture.answer(NOON, Rating::Easy);
    fixture
        .user
        .mark_known(&key(3, "ひとり", "ひとり"))
        .unwrap();
    let cards = fixture.user.word_cards(3, at(NOON + HOUR)).unwrap();
    let keys: Vec<_> = cards.iter().map(|c| c.key.clone()).collect();
    assert_eq!(
        keys,
        [
            key(3, "一人", "ひとり"),
            key(3, "独り", "ひとり"),
            key(3, "ひとり", "ひとり")
        ]
    );
    assert_eq!(cards[0].rank, Some(3));
    assert_eq!((cards[0].state, cards[0].known), (None, false));
    assert_eq!(cards[1].state, Some(State::Review));
    assert_eq!(cards[1].reviews.len(), 1);
    assert_eq!(cards[1].reviews[0].rating, 4);
    assert!(cards[1].interval_days.unwrap() > 1.0);
    assert!(cards[1].retrievability.unwrap() > 0.9);
    assert!(cards[2].known);
    assert!(cards.iter().all(|c| c.in_dictionary));
}

#[test]
fn the_user_makes_edits_and_deletes_decks() {
    let mut fixture = Fixture::new();
    let deck = fixture.user.create_deck("Birds").unwrap();
    assert!(
        fixture
            .user
            .add_to_deck(deck, &key(2, "鳥", "とり"))
            .unwrap()
    );
    assert!(
        fixture
            .user
            .add_to_deck(deck, &key(2, "トリ", "トリ"))
            .unwrap()
    );
    assert!(
        !fixture
            .user
            .add_to_deck(deck, &key(2, "鳥", "とり"))
            .unwrap()
    );
    fixture.user.rename_deck(deck, "Birds and more").unwrap();
    fixture.user.set_goal(Some(deck)).unwrap();
    let decks = fixture.user.decks().unwrap();
    assert_eq!(
        (decks[0].name.as_str(), decks[0].size),
        ("Birds and more", 2)
    );
    let cards = fixture.user.deck_cards(deck, at(NOON)).unwrap();
    assert_eq!(cards.len(), 2);
    assert_eq!(fixture.user.deck_stats(deck, at(NOON)).unwrap().new, 2);
    fixture
        .user
        .remove_from_deck(deck, &key(2, "鳥", "とり"))
        .unwrap();
    assert_eq!(fixture.next(NOON).unwrap().key, key(2, "トリ", "トリ"));
    // A built-in deck is not the user's to change.
    let builtin = fixture.deck_id("frequency");
    assert!(matches!(
        fixture.user.add_to_deck(builtin, &key(2, "鳥", "とり")),
        Err(Error::NotOwnDeck(_))
    ));
    fixture.user.delete_deck(deck).unwrap();
    assert_eq!(fixture.user.decks().unwrap().len(), 1);
    assert!(fixture.user.decks().unwrap().iter().all(|d| !d.is_goal));
}

#[test]
fn a_deck_counts_its_cards_by_progress() {
    let mut fixture = Fixture::new();
    fixture.answer(NOON, Rating::Easy);
    fixture.answer(NOON, Rating::Again);
    fixture.user.mark_known(&key(3, "一人", "ひとり")).unwrap();
    let builtin = fixture.deck_id("frequency");
    let stats = fixture.user.deck_stats(builtin, at(NOON + MINUTE)).unwrap();
    // The card marked known counts as mature.
    assert_eq!(
        (stats.new, stats.learning, stats.young, stats.mature),
        (4, 1, 1, 1)
    );
    // The learning card is due today.
    assert_eq!(stats.due_today, 1);
    assert!(stats.retrievability.is_some());
    let cards = fixture.user.deck_cards(builtin, at(NOON + MINUTE)).unwrap();
    assert_eq!(cards[0].key, key(4, "行く", "いく"));
    assert_eq!(cards[0].progress, CardProgress::Young);
    assert_eq!(cards[2].progress, CardProgress::Mature);
    assert_eq!(cards[2].retrievability, None);
}

#[test]
fn a_sentence_costs_the_ranks_of_its_unseen_words() {
    let fixture = Fixture::new();
    let costs = |familiar: &[u32], seed: u64| {
        let familiar = familiar.iter().copied().collect();
        fixture
            .dictionary
            .card_sentence_costs(DOG, "犬", Some(&familiar), seed)
            .unwrap()
            .into_iter()
            .map(|(id, cost)| (id, (cost * 1000.0).round() / 1000.0))
            .collect::<Vec<_>>()
    };
    // Knowing nothing: 犬。 has no other word, 犬で行く。 has 行く of rank 1, 犬と一人で行く。 adds
    // 一人 of rank 3, and 日本の一人の犬。 has 一人 and 日本, of rank 2. A word costs log2(rank + 1).
    assert_eq!(
        costs(&[], 0),
        [(33, 0.0), (32, 1.0), (30, 3.0), (31, 3.585)]
    );
    // Knowing 行く, 犬で行く。 costs nothing too, and the seed orders the 2.
    let first = |seed| costs(&[4], seed)[0].0;
    assert!((0..20).any(|seed| first(seed) == 33));
    assert!((0..20).any(|seed| first(seed) == 32));
    assert_eq!(costs(&[4], 0)[2..], [(30, 2.0), (31, 3.585)]);
}

#[test]
fn a_sentence_is_chosen_within_twice_the_cost_of_the_word() {
    let fixture = Fixture::new();
    let texts = |word_id, spelling, avoid: &[i64]| {
        let avoid: Vec<_> = avoid.iter().map(|&id| (String::from("test"), id)).collect();
        let mut texts: Vec<String> = (0..40)
            .map(|seed| {
                fixture
                    .dictionary
                    .card_sentence(word_id, spelling, &avoid, &[], Some(&HashSet::new()), seed)
                    .unwrap()
                    .unwrap()
                    .text
            })
            .collect();
        texts.sort();
        texts.dedup();
        texts
    };
    // 犬 has no rank, so its budget takes every sentence.
    assert_eq!(
        texts(DOG, "犬", &[]),
        ["日本の一人の犬。", "犬。", "犬で行く。", "犬と一人で行く。"]
    );
    // 行く, of rank 1, costs 1: only 一人で行った。, with no other word, is within 2.
    assert_eq!(texts(4, "行く", &[]), ["一人で行った。"]);
    // Shown lately, it comes again, as the others cost more than the budget.
    assert_eq!(texts(4, "行く", &[20]), ["一人で行った。"]);
    // A sentence shown lately gives way to the others within the budget.
    assert_eq!(texts(DOG, "犬", &[30, 31]), ["犬。", "犬で行く。"]);
    // 一人, of rank 3, has a budget of 4: 犬と一人で行く。 costs 犬 with no rank and 行く, and
    // 日本の一人の犬。 costs 犬 and 日本. With none within it, the cheapest comes, even shown lately.
    assert_eq!(texts(3, "一人", &[]), ["犬と一人で行く。"]);
    assert_eq!(texts(3, "一人", &[30]), ["犬と一人で行く。"]);
}

#[test]
fn a_pack_deck_has_the_words_of_its_sentences_the_most_frequent_first() {
    let mut fixture = Fixture::new();
    // A core bundle, such as Tatoeba, has no deck.
    fixture.user.sync_pack_decks(&fixture.dictionary).unwrap();
    assert!(
        fixture
            .user
            .decks()
            .unwrap()
            .iter()
            .all(|d| d.source != DeckSource::Pack)
    );

    let path = fixture._files[1].0.clone();
    fixture.dictionary.detach_bundle("test").unwrap();
    Connection::open(&path)
        .unwrap()
        .execute("UPDATE bundle SET role = 'supplementary'", [])
        .unwrap();
    fixture.dictionary.attach_bundle(&path).unwrap();
    fixture.user.sync_pack_decks(&fixture.dictionary).unwrap();
    let deck = fixture.deck_id("test");
    let cards = fixture.user.deck_cards(deck, at(NOON)).unwrap();
    let keys: Vec<CardKey> = cards.into_iter().map(|c| c.key).collect();
    // 犬 comes 4 times, 行く 3 (行っ among them). 一人 and 鳥 come twice, and 一人 has the better
    // rank. Each spelling of 鳥 is its own card: とり and トリ come once each in kana.
    assert_eq!(
        keys,
        [
            key(DOG, "犬", "いぬ"),
            key(4, "行く", "いく"),
            key(3, "一人", "ひとり"),
            key(2, "鳥", "とり"),
            key(1, "日本", "にほん"),
            key(2, "トリ", "トリ"),
            key(2, "とり", "とり"),
        ]
    );
    let stats = fixture.user.deck_stats(deck, at(NOON)).unwrap();
    let occurrences = stats.occurrences.unwrap();
    assert_eq!(occurrences.coverage(), Some(0.0));
    // A built-in deck has no occurrences.
    let builtin = fixture.deck_id("frequency");
    let builtin_stats = fixture.user.deck_stats(builtin, at(NOON)).unwrap();
    assert_eq!(builtin_stats.occurrences, None);

    // Its cards come once it is the goal, and the cards that the user studies cover their words.
    fixture.user.set_goal(Some(deck)).unwrap();
    assert_eq!(fixture.answer(NOON, Rating::Good), key(DOG, "犬", "いぬ"));
    let stats = fixture.user.deck_stats(deck, at(NOON)).unwrap();
    // 犬 comes 4 times of 14, and is learning.
    let occurrences = stats.occurrences.unwrap();
    assert_eq!((occurrences.learning, occurrences.new), (4, 10));
    assert_eq!(occurrences.coverage(), Some(4.0 / 14.0));

    // A pack that has not changed keeps its deck, and the deck stays the goal.
    fixture.user.sync_pack_decks(&fixture.dictionary).unwrap();
    assert_eq!(fixture.deck_id("test"), deck);
    assert!(
        fixture
            .user
            .decks()
            .unwrap()
            .iter()
            .find(|d| d.id == deck)
            .unwrap()
            .is_goal
    );

    // Once the pack is deleted, so is its deck, and the user has no goal.
    fixture.user.forget_pack_deck("test").unwrap();
    let decks = fixture.user.decks().unwrap();
    assert!(decks.iter().all(|d| d.id != deck && !d.is_goal));
    assert_eq!(fixture.next(NOON + 1).unwrap().counts.new, 0);
}

#[test]
fn the_frequency_progress_is_of_its_milestone() {
    let mut fixture = Fixture::new();
    // The test content has 7 ranked cards, fewer than the first milestone: its milestone is all.
    let progress = fixture.user.frequency_progress(at(NOON)).unwrap();
    assert_eq!((progress.top, progress.all), (7, true));
    let stats = &progress.stats;
    assert_eq!(stats.new + stats.mature, 7);
    fixture.answer(NOON, Rating::Good);
    let stats = fixture.user.frequency_progress(at(NOON)).unwrap().stats;
    assert_eq!(stats.learning, 1);
    assert_eq!(stats.new + stats.mature + stats.learning, 7);
}
