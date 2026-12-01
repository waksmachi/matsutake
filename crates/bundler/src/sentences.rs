//! The input of the bundler: 1 sentence per line of a JSONL file.
//!
//! ```json
//! {"id": 4707, "text": "二十歳になりました。", "author": null,
//!  "translations": [{"language": "eng", "text": "...", "author": "..."}],
//!  "reading": "ハタチニナリマシタ。", "furigana": "[二十歳|はたち]になりました。"}
//! ```
//!
//! `id` is unique in the file: the id of the sentence in its source, or its line number.
//! `reading` (katakana, optional) is a reading that a person made, which the models do not
//! replace; `furigana` (optional) is a person's furigana in the format of the bundle, kept as it
//! is. A caption also has its episode, its times, and its speaker where the captions say.

use std::io::{BufRead, Write};
use std::path::Path;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

use crate::Error;
use crate::text::kata;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Translation {
    pub language: String,
    pub text: String,
    pub author: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Sentence {
    pub id: i64,
    pub text: String,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub translations: Vec<Translation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reading: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub furigana: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub episode: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speaker: Option<String>,
    /// The ruby that the captioner wrote, as [kanji before it, reading].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ruby: Option<Vec<(String, String)>>,
    /// A sung caption (♪).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sung: Option<bool>,
}

impl Sentence {
    pub fn is_sung(&self) -> bool {
        self.sung == Some(true)
    }
}

pub fn write<T: Serialize>(path: &Path, rows: &[T]) -> Result<(), Error> {
    let tmp = path.with_extension("jsonl.tmp");
    let mut f = std::io::BufWriter::new(std::fs::File::create(&tmp)?);
    for r in rows {
        serde_json::to_writer(&mut f, r)?;
        f.write_all(b"\n")?;
    }
    f.flush()?;
    drop(f);
    std::fs::rename(tmp, path)?;
    Ok(())
}

pub fn read<T: DeserializeOwned>(path: &Path) -> Result<Vec<T>, Error> {
    let mut out = Vec::new();
    for line in std::io::BufReader::new(std::fs::File::open(path)?).lines() {
        let line = line?;
        if !line.trim().is_empty() {
            out.push(serde_json::from_str(&line)?);
        }
    }
    Ok(out)
}

/// The rows of a file, or none if it is not there.
pub fn read_or_empty<T: DeserializeOwned>(path: &Path) -> Result<Vec<T>, Error> {
    if path.exists() {
        read(path)
    } else {
        Ok(Vec::new())
    }
}

/// The katakana reading that furigana in the format of the bundle spell, as `[場所|ば|しょ]とかある？`
/// gives バショトカアル？, or None for text in another format.
pub fn furigana_reading(furigana: &str) -> Option<String> {
    let mut out = String::new();
    let mut rest = furigana;
    while !rest.is_empty() {
        let Some(i) = rest.find('[') else {
            out += rest;
            break;
        };
        out += &rest[..i];
        let j = i + rest[i..].find(']')?;
        let fields: Vec<&str> = rest[i + 1..j].split('|').collect();
        if fields.len() < 2 || fields[0].is_empty() {
            return None;
        }
        out += &fields[1..].concat();
        rest = &rest[j + 1..];
    }
    Some(kata(&out))
}

/// The text that furigana in the format of the bundle spell, or None.
pub fn furigana_text(furigana: &str) -> Option<String> {
    let mut out = String::new();
    let mut rest = furigana;
    while !rest.is_empty() {
        let Some(i) = rest.find('[') else {
            out += rest;
            break;
        };
        out += &rest[..i];
        let j = i + rest[i..].find(']')?;
        out += rest[i + 1..j].split('|').next().unwrap_or("");
        rest = &rest[j + 1..];
    }
    Some(out)
}

/// Plain text as sentences: a line break or 。！？ ends a sentence; blank pieces drop.
pub fn split_text(text: &str) -> Vec<String> {
    let text: String = text.nfc().collect();
    let mut out = Vec::new();
    let mut piece = String::new();
    let mut chars = text.chars().peekable();
    let mut push = |p: &mut String| {
        let t = p.trim();
        if !t.is_empty() {
            out.push(t.to_owned());
        }
        p.clear();
    };
    while let Some(c) = chars.next() {
        if c == '\n' {
            push(&mut piece);
            continue;
        }
        piece.push(c);
        if "。！？!?".contains(c) {
            push(&mut piece);
            while chars
                .peek()
                .is_some_and(|c| c.is_whitespace() && *c != '\n')
            {
                chars.next();
            }
        }
    }
    push(&mut piece);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn furigana_spell_their_reading_and_text() {
        assert_eq!(
            furigana_reading("[場所|ば|しょ]とかある？").as_deref(),
            Some("バショトカアル？")
        );
        assert_eq!(
            furigana_text("[場所|ば|しょ]とかある？").as_deref(),
            Some("場所とかある？")
        );
    }

    #[test]
    fn plain_text_splits_into_sentences() {
        assert_eq!(
            split_text("今日は。晴れ！\n明日"),
            ["今日は。", "晴れ！", "明日"]
        );
    }
}
