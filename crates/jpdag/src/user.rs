//! The user's store: `user.db`, which holds the cards, the reviews, the decks, the focus, the
//! marks, and the settings, as `Docs/learning-design.md` gives them. It attaches `content.db`
//! read-only, so a query can join the cards of the user with the ranks of the cards.

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, Params};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::schema::SCHEMA_VERSION;

mod deck;
mod known;
mod migrations;
mod queue;
mod schedule;
mod stats;
mod status;
#[cfg(test)]
mod tests;

pub use deck::{CardOrder, CardProgress, Deck, DeckCard, DeckSource, DeckStats};
pub use known::{BASICS, FILLERS, GRAMMAR_ENTRIES};
pub use queue::{QueueCounts, ReviewCard};
pub use schedule::{Rating, State};
pub use stats::{ExplainDays, ReviewDays};
pub use status::{CardStatus, ReviewEntry};

/// Number of prepared statements that the connection keeps.
const STATEMENT_CACHE: usize = 32;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("cannot read a row: {0}")]
    Row(#[from] serde_rusqlite::Error),
    #[error("cannot update user.db: {0}")]
    Migration(#[from] rusqlite_migration::Error),
    #[error("content.db has schema version {found}, and this build reads version {expected}")]
    SchemaVersion { found: i32, expected: i32 },
    #[error("the dictionary: {0}")]
    Dictionary(#[from] crate::dictionary::Error),
    #[error("FSRS: {0}")]
    Fsrs(#[from] fsrs::FSRSError),
    #[error("bad value {value:?} for the setting {key}")]
    Setting { key: String, value: String },
    #[error("no deck has the id {0}")]
    NoDeck(i64),
    #[error("the deck {0} is not one the user made")]
    NotOwnDeck(i64),
    #[error("cannot read the card of a review: {0}")]
    Json(#[from] serde_json::Error),
}

/// A card: 1 spelling of 1 JMdict entry, read 1 way. The texts are as JMdict writes them.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CardKey {
    /// The `ent_seq` of the entry.
    pub word_id: u32,
    /// A written form of the entry, or a reading for a card in kana.
    pub spelling: String,
    pub reading: String,
}

impl CardKey {
    pub fn new(word_id: u32, spelling: &str, reading: &str) -> CardKey {
        CardKey {
            word_id,
            spelling: spelling.to_owned(),
            reading: reading.to_owned(),
        }
    }
}

/// A time, and the offset of the user's time zone from UTC, which sets when a day starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Now {
    /// Unix time, in seconds.
    pub time: i64,
    /// Seconds east of UTC: 32400 in Japan.
    pub utc_offset: i32,
}

/// The days of the user: each starts at the rollover hour, in the user's time zone.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Clock {
    utc_offset: i64,
    rollover: i64,
}

const DAY: i64 = 86_400;

impl Clock {
    pub(crate) fn new(now: Now, rollover_hour: u32) -> Clock {
        Clock {
            utc_offset: i64::from(now.utc_offset),
            rollover: i64::from(rollover_hour) * 3600,
        }
    }

    /// The number of the day of the time `t`.
    pub(crate) fn day(&self, t: i64) -> i64 {
        (t + self.utc_offset - self.rollover).div_euclid(DAY)
    }

    /// The time at which the day `day` starts.
    pub(crate) fn start(&self, day: i64) -> i64 {
        day * DAY + self.rollover - self.utc_offset
    }
}

/// The settings of the reviews, with their defaults.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    /// New cards a day.
    pub new_per_day: u32,
    /// No new cards on a day with more reviews due than this.
    pub review_limit: u32,
    /// The chance of recall that FSRS schedules for: 0.9 is 90%.
    pub desired_retention: f32,
    /// The steps of a new card, in seconds.
    pub learning_steps: Vec<u32>,
    /// The steps of a forgotten card, in seconds.
    pub relearning_steps: Vec<u32>,
    /// The hour of the user's day at which the next day starts.
    pub rollover_hour: u32,
    /// The 21 parameters of FSRS-6, or none for the defaults.
    pub fsrs_parameters: Vec<f32>,
    /// The ids of the sentence bundles that the user turned off.
    pub bundles_off: Vec<String>,
    /// The OpenRouter id of the model of Explain.
    pub explain_model: String,
    /// The reasoning effort that Explain asks of its model, one of [`REASONING_EFFORTS`], or none
    /// for the model's own.
    pub explain_reasoning: Option<String>,
    /// The most that a request of Explain can cost, in US dollars.
    pub explain_max_cost: f64,
}

/// The reasoning efforts of OpenRouter.
pub const REASONING_EFFORTS: [&str; 6] = ["none", "minimal", "low", "medium", "high", "xhigh"];

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            new_per_day: 20,
            review_limit: 200,
            desired_retention: 0.9,
            learning_steps: vec![60, 600],
            relearning_steps: vec![600],
            rollover_hour: 4,
            fsrs_parameters: Vec::new(),
            bundles_off: Vec::new(),
            explain_model: "openai/gpt-6.1-sol".to_owned(),
            explain_reasoning: None,
            explain_max_cost: 0.05,
        }
    }
}

/// The keys of the `setting` table.
pub const SETTING_KEYS: [&str; 11] = [
    "new_per_day",
    "review_limit",
    "desired_retention",
    "learning_steps",
    "relearning_steps",
    "rollover_hour",
    "fsrs_parameters",
    "bundles_off",
    "explain_model",
    "explain_reasoning",
    "explain_max_cost",
];

impl Settings {
    /// Sets the setting `key` from its text in the `setting` table. The items of a list are
    /// separated by spaces.
    fn set(&mut self, key: &str, value: &str) -> Result<(), Error> {
        let bad = || Error::Setting {
            key: key.to_owned(),
            value: value.to_owned(),
        };
        fn list<T: std::str::FromStr>(value: &str) -> Option<Vec<T>> {
            value.split_whitespace().map(|v| v.parse().ok()).collect()
        }
        match key {
            "new_per_day" => self.new_per_day = value.parse().map_err(|_| bad())?,
            "review_limit" => self.review_limit = value.parse().map_err(|_| bad())?,
            "desired_retention" => {
                let retention: f32 = value.parse().map_err(|_| bad())?;
                if !(0.7..=0.99).contains(&retention) {
                    return Err(bad());
                }
                self.desired_retention = retention;
            }
            "learning_steps" => self.learning_steps = list(value).ok_or_else(bad)?,
            "relearning_steps" => self.relearning_steps = list(value).ok_or_else(bad)?,
            "rollover_hour" => {
                let hour: u32 = value.parse().map_err(|_| bad())?;
                if hour > 23 {
                    return Err(bad());
                }
                self.rollover_hour = hour;
            }
            "bundles_off" => {
                self.bundles_off = value.split_whitespace().map(str::to_owned).collect();
            }
            "explain_model" => {
                if value.is_empty() || value.contains(char::is_whitespace) {
                    return Err(bad());
                }
                self.explain_model = value.to_owned();
            }
            "explain_reasoning" => {
                self.explain_reasoning = match value {
                    "" => None,
                    effort if REASONING_EFFORTS.contains(&effort) => Some(effort.to_owned()),
                    _ => return Err(bad()),
                }
            }
            "explain_max_cost" => {
                let cost: f64 = value.parse().map_err(|_| bad())?;
                if !(cost.is_finite() && cost > 0.0) {
                    return Err(bad());
                }
                self.explain_max_cost = cost;
            }
            "fsrs_parameters" => {
                let parameters: Vec<f32> = list(value).ok_or_else(bad)?;
                fsrs::FSRS::new(&parameters).map_err(|_| bad())?;
                self.fsrs_parameters = parameters;
            }
            _ => return Err(bad()),
        }
        Ok(())
    }
}

/// A `user.db`, open read-write, with `content.db` attached read-only as `content`.
pub struct User {
    conn: Connection,
    settings: Settings,
    fsrs: fsrs::FSRS,
}

impl User {
    /// Opens the `user.db` at `path`, creating it if there is none, and brings its schema up to
    /// date. Attaches the `content.db` at `content`, read-only.
    pub fn open(path: &Path, content: &Path) -> Result<User, Error> {
        let mut conn = Connection::open(path)?;
        conn.set_prepared_statement_cache_capacity(STATEMENT_CACHE);
        conn.pragma_update(None, "foreign_keys", true)?;
        conn.pragma_update(None, "journal_mode", "wal")?;
        migrations::migrations().to_latest(&mut conn)?;
        attach_content(&conn, content)?;
        let mut user = User {
            conn,
            settings: Settings::default(),
            fsrs: fsrs::FSRS::default(),
        };
        user.load_settings()?;
        deck::add_builtin_decks(&user.conn)?;
        // The grammar words come from content.db, which a new build can change.
        user.apply_grammar()?;
        Ok(user)
    }

    /// The settings of the reviews.
    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Changes the setting `key` to `value`, its text as the `setting` table holds it.
    pub fn set_setting(&mut self, key: &str, value: &str) -> Result<(), Error> {
        let mut settings = self.settings.clone();
        settings.set(key, value)?;
        self.conn.execute(
            "INSERT OR REPLACE INTO setting (key, value) VALUES (?1, ?2)",
            [key, value],
        )?;
        self.fsrs = fsrs::FSRS::new(&settings.fsrs_parameters)?;
        self.settings = settings;
        Ok(())
    }

    fn load_settings(&mut self) -> Result<(), Error> {
        let mut settings = Settings::default();
        for (key, value) in self.rows::<(String, String)>("SELECT key, value FROM setting", [])? {
            // A setting that this build does not know, or cannot read, keeps its default.
            let _ = settings.set(&key, &value);
        }
        self.fsrs = fsrs::FSRS::new(&settings.fsrs_parameters)?;
        self.settings = settings;
        Ok(())
    }

    fn clock(&self, now: Now) -> Clock {
        Clock::new(now, self.settings.rollover_hour)
    }

    /// Runs a query, and maps each result row to a `T` by column name.
    fn rows<T: DeserializeOwned>(&self, sql: &str, params: impl Params) -> Result<Vec<T>, Error> {
        let mut statement = self.conn.prepare_cached(sql)?;
        let rows = serde_rusqlite::from_rows::<T>(statement.query(params)?);
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Runs a query that gives 1 row at most.
    fn row<T: DeserializeOwned>(&self, sql: &str, params: impl Params) -> Result<Option<T>, Error> {
        Ok(self.rows(sql, params)?.into_iter().next())
    }

    /// Runs a query that gives 1 number.
    fn count(&self, sql: &str, params: impl Params) -> Result<u32, Error> {
        let mut statement = self.conn.prepare_cached(sql)?;
        let count: Option<i64> = statement.query_row(params, |row| row.get(0)).optional()?;
        Ok(count.unwrap_or(0).try_into().unwrap_or(u32::MAX))
    }
}

/// Attaches the `content.db` at `path` as `content`, read-only, and checks its version.
fn attach_content(conn: &Connection, path: &Path) -> Result<(), Error> {
    let uri = format!("file:{}?mode=ro", uri_path(path));
    conn.execute("ATTACH DATABASE ?1 AS content", [uri])?;
    let found: i32 = conn.pragma_query_value(Some("content"), "user_version", |row| row.get(0))?;
    if found != SCHEMA_VERSION {
        return Err(Error::SchemaVersion {
            found,
            expected: SCHEMA_VERSION,
        });
    }
    Ok(())
}

/// Escapes a path for a `file:` URI: each byte but the unreserved characters and `/` is `%XX`.
fn uri_path(path: &Path) -> String {
    let mut uri = String::new();
    for &b in path.to_string_lossy().as_bytes() {
        if b.is_ascii_alphanumeric() || b"-._~/".contains(&b) {
            uri.push(char::from(b));
        } else {
            uri.push_str(&format!("%{b:02X}"));
        }
    }
    uri
}

/// A 64-bit FNV-1a hash, for choices that must be the same each time: the fuzz of an interval,
/// and the sentence of a card.
pub(crate) fn hash(parts: &[&[u8]]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for part in parts {
        for &b in *part {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
        hash ^= 0xff;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}
