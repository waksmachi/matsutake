//! Known cards. A card that the user marks known is never reviewed, and a deck never introduces
//! it: marking a card known is the only way out of review. The basics are 14 particles and
//! copulas that the setting `skip_basics` marks known.

use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::params;

use super::{CardKey, Error, User};

/// The basics, each as (entry, spelling, reading): the particles は, が, を, に, で, と, も, の, へ,
/// か, よ, and ね, and the copulas だ and です, each as its card in kana.
pub const BASICS: [(u32, &str, &str); 14] = [
    (2028920, "は", "は"),
    (2028930, "が", "が"),
    (2029010, "を", "を"),
    (2028990, "に", "に"),
    (2028980, "で", "で"),
    (1008490, "と", "と"),
    (2028940, "も", "も"),
    (1469800, "の", "の"),
    (2029000, "へ", "へ"),
    (2028970, "か", "か"),
    (2029090, "よ", "よ"),
    (2029080, "ね", "ね"),
    (2089020, "だ", "だ"),
    (1628500, "です", "です"),
];

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

impl User {
    /// Marks the card `key` known. Its reviews and its state stay, for the day it is unmarked.
    pub fn mark_known(&mut self, key: &CardKey) -> Result<(), Error> {
        self.conn.execute(
            "INSERT OR REPLACE INTO mark (word_id, spelling, reading, source, marked_at)
             VALUES (?1, ?2, ?3, 'user', ?4)",
            params![key.word_id, key.spelling, key.reading, unix_now()],
        )?;
        Ok(())
    }

    /// Unmarks the card `key`: a card the user studied goes back to where it left off, and a new
    /// card can come from a deck again.
    pub fn unmark(&mut self, key: &CardKey) -> Result<(), Error> {
        self.conn.execute(
            "DELETE FROM mark WHERE word_id = ?1 AND spelling = ?2 AND reading = ?3",
            params![key.word_id, key.spelling, key.reading],
        )?;
        Ok(())
    }

    /// Whether the user marked the card `key` known.
    pub fn is_known(&self, key: &CardKey) -> Result<bool, Error> {
        Ok(self.count(
            "SELECT count(*) FROM mark WHERE word_id = ?1 AND spelling = ?2 AND reading = ?3",
            params![key.word_id, key.spelling, key.reading],
        )? > 0)
    }

    /// Marks the basics known, or removes the marks that this did. A mark that the user set stays.
    pub(super) fn apply_basics(&mut self, on: bool) -> Result<(), Error> {
        let tx = self.conn.transaction()?;
        if on {
            let now = unix_now();
            for (word_id, spelling, reading) in BASICS {
                tx.execute(
                    "INSERT OR IGNORE INTO mark (word_id, spelling, reading, source, marked_at)
                     VALUES (?1, ?2, ?3, 'basics', ?4)",
                    params![word_id, spelling, reading, now],
                )?;
            }
        } else {
            tx.execute("DELETE FROM mark WHERE source = 'basics'", [])?;
        }
        tx.commit()?;
        Ok(())
    }
}
