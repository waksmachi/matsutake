//! The words and furigana of a sentence, from its reading.

use serde::{Deserialize, Serialize};

use crate::Error;
use crate::entries::Entries;
use crate::furigana::Furigana;
use crate::words::Lexicon;

/// A link of a sentence: [entry, how, start, end, text, reading, candidates, checked], as
/// links.jsonl writes it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LinkRow(
    pub Option<u32>,
    pub String,
    pub Option<usize>,
    pub Option<usize>,
    pub String,
    pub Option<String>,
    pub Option<Vec<u32>>,
    pub bool,
);

/// The reading, furigana and links of a sentence.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Linked {
    pub id: i64,
    pub reading: Option<String>,
    pub cut: bool,
    pub furigana: Option<String>,
    pub links: Vec<LinkRow>,
}

/// A proper name in a sentence: [start, end, name].
pub type Name = (usize, usize, String);

/// Where the names are, as (start, end).
pub fn places(names: &[Name]) -> Vec<(usize, usize)> {
    names.iter().map(|&(s, e, _)| (s, e)).collect()
}

/// The links of the sentence `text` read `reading`, with its proper names, which no other link
/// overlaps, and its furigana: a person's (`furigana`), else from the cut.
#[allow(clippy::too_many_arguments)]
pub fn link(
    lx: &mut Lexicon,
    en: &Entries,
    fg: &Furigana,
    id: i64,
    text: &str,
    reading: Option<&str>,
    names: &[Name],
    furigana: Option<&str>,
) -> Result<Linked, Error> {
    let cut = match reading {
        Some(r) if !r.is_empty() => lx.cut(text, &places(names), r)?,
        _ => None,
    };
    let Some((t, ms, pieces)) = cut else {
        return Ok(Linked {
            id,
            reading: reading.map(String::from),
            cut: false,
            furigana: furigana.map(String::from),
            links: Vec::new(),
        });
    };
    let mut links: Vec<LinkRow> = en
        .links(lx, &t, &ms, &pieces)
        .into_iter()
        .map(|l| {
            LinkRow(
                l.word_id,
                l.how.into(),
                Some(l.start),
                Some(l.end),
                l.text,
                l.reading,
                l.candidates,
                false,
            )
        })
        .filter(|x| {
            !names
                .iter()
                .any(|(s, e, _)| x.2.unwrap_or(0) < *e && *s < x.3.unwrap_or(0))
        })
        .collect();
    links.extend(names.iter().map(|(s, e, n)| {
        LinkRow(
            None,
            "name".into(),
            Some(*s),
            Some(*e),
            n.clone(),
            None,
            None,
            false,
        )
    }));
    links.sort_by_key(|x| (x.2.unwrap_or(0), std::cmp::Reverse(x.3.unwrap_or(0))));
    let furigana = match furigana {
        Some(f) if !f.is_empty() => f.to_owned(),
        _ => fg.sentence(text, &pieces),
    };
    Ok(Linked {
        id,
        reading: reading.map(String::from),
        cut: true,
        furigana: Some(furigana),
        links,
    })
}
