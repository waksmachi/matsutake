//! Known cards. A card that the user marks known is never reviewed, and a deck never introduces
//! it: marking a card known is the only way out of review. The grammar words are always marked
//! known: the entries of [`GRAMMAR_ENTRIES`], the basics, the fillers, and the cards spelled with 1
//! kana.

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

/// The fillers, each as (entry, a spelling): the interjections of Jiten's top 5,000 that are a
/// sound and no word, as hesitations (えっと, あの), reactions (えっ, ほら, うわっ), laughs (ハハハ),
/// pain (痛っ), and calls (おーい, こら). What they mean is in the voice, so a card of them teaches
/// nothing; the interjections with a meaning to learn (はい, ありがとう, 頑張って) are not fillers.
/// Each card of their entries is a grammar word.
pub const FILLERS: [(u32, &str); 54] = [
    (2830360, "いや"),
    (1000430, "あの"),
    (2394370, "あっ"),
    (2194050, "えっ"),
    (2847612, "あれ"),
    (1011710, "ほら"),
    (2607690, "よし"),
    (2119750, "なんだ"),
    (1005110, "さあ"),
    (1565440, "あー"),
    (2002400, "うーん"),
    (2853750, "そっか"),
    (2770620, "おっ"),
    (2069620, "はあ"),
    (2061250, "うわっ"),
    (1000520, "あら"),
    (2870322, "んっ"),
    (2002810, "うっ"),
    (2826615, "ハハハ"),
    (2835840, "はっ"),
    (1001150, "えっと"),
    (2087950, "わあ"),
    (2019590, "へえ"),
    (1111010, "フフフ"),
    (2711110, "おー"),
    (2220340, "アハハ"),
    (1612640, "あのね"),
    (2840542, "んー"),
    (1004780, "こら"),
    (2853873, "おーい"),
    (2205270, "あーあ"),
    (2093510, "こりゃ"),
    (2260130, "痛っ"),
    (2787320, "ほい"),
    (2740860, "よっしゃ"),
    (2122580, "ったく"),
    (2826108, "ねえねえ"),
    (1077410, "チッ"),
    (2840495, "ほらほら"),
    (2036150, "ウフフ"),
    (2089490, "やあ"),
    (1012990, "やれ"),
    (2828104, "フー"),
    (2845172, "ちょっ"),
    (2395940, "しっ"),
    (2870321, "くっ"),
    (2864430, "うおー"),
    (2195260, "イェイ"),
    (2143920, "シーッ"),
    (2844785, "ワン"),
    (2036520, "えへへ"),
    (2253740, "ヘイ"),
    (2834438, "イテッ"),
    (2864614, "あらら"),
];

pub(super) fn unix_now() -> i64 {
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

    /// Flags the entry of the card `key` as grammar, in a debug build: each card of it is a grammar
    /// word, as a filler's is, until it is unflagged. The flags are candidates for [`FILLERS`].
    pub fn flag_grammar(&mut self, key: &CardKey) -> Result<(), Error> {
        self.conn.execute(
            "INSERT OR REPLACE INTO grammar_flag (word_id, spelling, flagged_at) VALUES (?1, ?2, ?3)",
            params![key.word_id, key.spelling, unix_now()],
        )?;
        self.apply_grammar()
    }

    /// Unflags the entry of the card `key`: its cards are grammar words again only if they are
    /// otherwise.
    pub fn unflag_grammar(&mut self, key: &CardKey) -> Result<(), Error> {
        self.conn
            .execute("DELETE FROM grammar_flag WHERE word_id = ?1", [key.word_id])?;
        self.apply_grammar()
    }

    /// The entries flagged as grammar, each as (entry, the spelling flagged), the first flagged
    /// first.
    pub fn grammar_flags(&self) -> Result<Vec<(u32, String)>, Error> {
        let mut stmt = self
            .conn
            .prepare("SELECT word_id, spelling FROM grammar_flag ORDER BY flagged_at, word_id")?;
        let flags = stmt
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<Result<_, _>>()?;
        Ok(flags)
    }

    /// Marks the grammar words known. A mark that the user set stays. The grammar words are the
    /// cards of a grammar entry, of a filler ([`FILLERS`]), or of an entry flagged as grammar
    /// ([`User::flag_grammar`]), and the cards spelled with 1 kana (な, あ, お): what 1 kana means
    /// is in its sentence, and it is hard to tell from a part of another word. Each such card that
    /// content.db ranks, that a deck has, or that the user studied is marked, and a mark of a card
    /// that is no longer grammar goes.
    pub(super) fn apply_grammar(&mut self) -> Result<(), Error> {
        let tx = self.conn.transaction()?;
        tx.execute_batch(&format!(
            "CREATE TEMP TABLE IF NOT EXISTS grammar_entry (word_id INTEGER PRIMARY KEY);
             DELETE FROM grammar_entry;
             INSERT INTO grammar_entry {GRAMMAR_ENTRIES};
             CREATE TEMP TABLE IF NOT EXISTS grammar_card (
               word_id INTEGER, spelling TEXT, reading TEXT,
               PRIMARY KEY (word_id, spelling, reading)) WITHOUT ROWID;
             DELETE FROM grammar_card;"
        ))?;
        for (word_id, _) in FILLERS {
            tx.execute("INSERT OR IGNORE INTO grammar_entry VALUES (?1)", [word_id])?;
        }
        tx.execute(
            "INSERT OR IGNORE INTO grammar_entry SELECT word_id FROM grammar_flag",
            [],
        )?;
        // The basics are grammar, though some have a sense of another kind (の, よ).
        for (word_id, spelling, reading) in BASICS {
            tx.execute("INSERT OR IGNORE INTO grammar_entry VALUES (?1)", [word_id])?;
            tx.execute(
                "INSERT OR IGNORE INTO grammar_card VALUES (?1, ?2, ?3)",
                params![word_id, spelling, reading],
            )?;
        }
        tx.execute(
            "INSERT OR IGNORE INTO grammar_card
             SELECT word_id, spelling, reading FROM (
               SELECT word_id, spelling, reading FROM content.card_frequency
               UNION SELECT word_id, spelling, reading FROM deck_item
                 WHERE word_id IS NOT NULL AND spelling IS NOT NULL AND reading IS NOT NULL
               UNION SELECT word_id, spelling, reading FROM card)
             WHERE word_id IN (SELECT word_id FROM grammar_entry)
                OR (length(spelling) = 1 AND spelling GLOB '[ぁ-ゟァ-ヿ]')",
            [],
        )?;
        tx.execute(
            "DELETE FROM mark WHERE source = 'grammar' AND NOT EXISTS (
               SELECT 1 FROM grammar_card g WHERE g.word_id = mark.word_id
                 AND g.spelling = mark.spelling AND g.reading = mark.reading)",
            [],
        )?;
        tx.execute(
            "INSERT OR IGNORE INTO mark (word_id, spelling, reading, source, marked_at)
             SELECT word_id, spelling, reading, 'grammar', ?1 FROM grammar_card",
            [unix_now()],
        )?;
        tx.commit()?;
        Ok(())
    }
}

/// The grammar entries of content.db, as a query of their ids: those whose every sense is a
/// particle, an auxiliary, a copula, or a conjunction, and one at least is not a conjunction
/// alone. A sense can be an adverb or an interjection too (なんて, とか). The verbs that also help
/// other verbs (する, ある) have senses of their own, so they are not grammar; nor are the
/// conjunctions alone (しかし, そして), which each have 1 meaning, as a word of vocabulary does.
/// A sense with no part of speech counts for nothing.
pub const GRAMMAR_ENTRIES: &str = "
SELECT word_id FROM (
  SELECT s.word_id,
         max(t.name IN ('prt', 'aux', 'aux-v', 'aux-adj', 'cop', 'conj')) AS grammar,
         max(t.name IN ('prt', 'aux', 'aux-v', 'aux-adj', 'cop')) AS core
  FROM content.sense s
  JOIN content.sense_tag st ON st.sense_id = s.id
  JOIN content.tag t ON t.id = st.tag_id AND t.category = 'pos'
  GROUP BY s.id)
GROUP BY word_id
HAVING min(grammar) = 1 AND max(core) = 1";
