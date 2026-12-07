//! Adapters: a source into the sentences of [`crate::sentences`].
//!
//!   tatoeba DIR   an export of Tatoeba: the sentences of the Japanese index, which comes from the
//!                 Tanaka Corpus, that have an English translation, with the furigana that a
//!                 person wrote
//!   text FILE     plain text: a line break or 。！？ ends a sentence
//!   subtitles     Japanese subtitles (.srt, .ass, .ssa): each caption, split where a （speaker）
//!                 label or a （sound） starts; [`crate::join`] makes them sentences

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::Error;
use crate::ass;
use crate::sentences::{Sentence, Translation, furigana_reading, furigana_text, split_text};
use crate::sudachi::Sudachi;

/// What an adapter counted, by what.
pub type Counts = BTreeMap<String, i64>;

pub fn count(counts: &mut Counts, what: &str, n: i64) {
    *counts.entry(what.to_owned()).or_default() += n;
}

fn tsv(path: &Path) -> Result<Vec<Vec<String>>, Error> {
    let text = std::fs::read_to_string(path)?;
    Ok(text
        .lines()
        .map(|l| {
            l.trim_end_matches('\r')
                .split('\t')
                .map(String::from)
                .collect()
        })
        .collect())
}

fn author(name: &str) -> Option<String> {
    (!name.is_empty() && name != "\\N").then(|| name.to_owned())
}

/// The line of the Japanese index of each sentence, as the folder of a work keeps it (index.jsonl).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct IndexLine {
    pub id: i64,
    pub words: String,
}

/// The lines of the Japanese index of the sentences. An export can give a sentence 2 lines: the
/// first counts.
pub fn tatoeba_index(folder: &Path, rows: &[Sentence]) -> Result<Vec<IndexLine>, Error> {
    let mut wanted: HashSet<i64> = rows.iter().map(|r| r.id).collect();
    let mut out = Vec::new();
    for f in tsv(&folder.join("jpn_indices.csv"))? {
        if let [id, _, words, ..] = f.as_slice()
            && let Ok(id) = id.parse()
            && wanted.remove(&id)
        {
            out.push(IndexLine {
                id,
                words: words.clone(),
            });
        }
    }
    Ok(out)
}

/// The sentences of the Japanese index with an English translation, oldest translation first, and
/// the furigana that a person wrote when they spell the sentence.
pub fn tatoeba(folder: &Path, counts: &mut Counts) -> Result<Vec<Sentence>, Error> {
    let mut japanese = HashMap::new();
    for f in tsv(&folder.join("jpn_sentences_detailed.tsv"))? {
        if f.len() >= 4
            && let Ok(id) = f[0].parse::<i64>()
        {
            japanese.insert(id, (f[2].clone(), author(&f[3])));
        }
    }
    let indexed: BTreeSet<i64> = tsv(&folder.join("jpn_indices.csv"))?
        .iter()
        .filter_map(|f| f.first()?.parse().ok())
        .collect();
    let mut links: HashMap<i64, BTreeSet<i64>> = HashMap::new();
    for f in tsv(&folder.join("jpn-eng_links.tsv"))? {
        if f.len() >= 2
            && let (Ok(a), Ok(b)) = (f[0].parse(), f[1].parse())
        {
            links.entry(a).or_default().insert(b);
        }
    }
    let wanted: HashSet<i64> = links.values().flatten().copied().collect();
    let mut english = HashMap::new();
    for f in tsv(&folder.join("eng_sentences_detailed.tsv"))? {
        if f.len() >= 4
            && let Ok(id) = f[0].parse::<i64>()
            && wanted.contains(&id)
        {
            english.insert(id, (f[2].clone(), author(&f[3])));
        }
    }
    let mut human = HashMap::new();
    for f in tsv(&folder.join("jpn_transcriptions.tsv"))? {
        if f.len() >= 5
            && f[2] == "Hrkt"
            && author(&f[3]).is_some()
            && let Ok(id) = f[0].parse::<i64>()
        {
            human.insert(id, f[4].clone());
        }
    }
    count(counts, "index lines", indexed.len() as i64);
    let mut out = Vec::new();
    for sid in indexed {
        let Some((text, author)) = japanese.get(&sid) else {
            count(counts, "deleted sentences", 1);
            continue;
        };
        let tr: Vec<Translation> = links
            .get(&sid)
            .into_iter()
            .flatten()
            .filter_map(|e| english.get(e))
            .map(|(t, a)| Translation {
                language: "eng".into(),
                text: t.clone(),
                author: a.clone(),
            })
            .collect();
        if tr.is_empty() {
            count(counts, "no English translation", 1);
            continue;
        }
        let mut row = Sentence {
            id: sid,
            text: text.clone(),
            author: author.clone(),
            translations: tr,
            ..Default::default()
        };
        if let Some(fg) = human.get(&sid) {
            match furigana_reading(fg) {
                Some(reading)
                    if furigana_text(fg).as_deref() == Some(text.as_str())
                        && !reading.is_empty() =>
                {
                    row.reading = Some(reading);
                    row.furigana = Some(fg.clone());
                    count(counts, "furigana by a person", 1);
                }
                _ => count(
                    counts,
                    "furigana by a person that do not spell the sentence",
                    1,
                ),
            }
        }
        count(counts, "sentences", 1);
        out.push(row);
    }
    Ok(out)
}

pub fn text(path: &Path, counts: &mut Counts) -> Result<Vec<Sentence>, Error> {
    let rows: Vec<Sentence> = split_text(&std::fs::read_to_string(path)?)
        .into_iter()
        .enumerate()
        .map(|(n, s)| Sentence {
            id: n as i64 + 1,
            text: s,
            ..Default::default()
        })
        .collect();
    count(counts, "sentences", rows.len() as i64);
    Ok(rows)
}

static TIME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(\d+:\d+:\d+[,.]\d+)\s*-->\s*(\d+:\d+:\d+[,.]\d+)").unwrap());
/// {\an8}: where the caption sits
static OVERRIDE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{\\[^}]*\}").unwrap());
/// （はなこ）, （花子(はなこ)）, （ドアが開く音）
static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"（(?:[^（）(]|\([^)]*\))*）").unwrap());
static RUBY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"([㐀-鿿々〆ヶA-Za-zＡ-Ｚａ-ｚ]*)\(([^)]*)\)").unwrap());
static JAPANESE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[ぁ-ゖァ-ヺ㐀-鿿々]").unwrap());
static SPACE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+").unwrap());
static EPISODE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"S\d+E(\d+)|[Ee]p?(\d+)|第(\d+)話|\[(\d+)\]| - (\d+)").unwrap());

/// The notes that mark a caption as sung.
const NOTES: [char; 3] = ['♪', '♬', '♫'];
/// The arrow at the end of a row of captions from television: the next caption goes on with it.
static ARROW: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)[➡→]\u{FE0E}?([》〉｠」』）]*)\s*$").unwrap());
static NARROW: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[｡-､ｦ-ﾟ]+").unwrap());

/// Half-width kana and Japanese punctuation, as captions from television have them, at full width.
fn widen(s: &str) -> String {
    NARROW
        .replace_all(s, |c: &regex::Captures| crate::text::nfkc(&c[0]))
        .into_owned()
}

/// The season and episode that the name of a subtitle file gives, as it shows them: S01E08, or 8.
pub fn episode_label(name: &str) -> Option<String> {
    static FULL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)S(\d+) ?E(\d+)").unwrap());
    static PLAIN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"[ _](\d{1,3})(?:v\d)?(?:[ _.\[(]|$)").unwrap());
    let n = |s: &str| s.parse::<u32>().ok();
    if let Some(c) = FULL.captures(name) {
        return Some(format!("S{:02}E{:02}", n(&c[1])?, n(&c[2])?));
    }
    let c = EPISODE.captures(name).or_else(|| PLAIN.captures(name))?;
    let m = (1..c.len()).find_map(|g| c.get(g))?;
    Some(n(m.as_str())?.to_string())
}

/// The episode of a file of captions, from its name, else its place among the files.
pub fn episode(name: &str, n: i64) -> i64 {
    EPISODE
        .captures(name)
        .and_then(|c| {
            (1..c.len())
                .find_map(|g| c.get(g))
                .and_then(|m| m.as_str().parse().ok())
        })
        .unwrap_or(n)
}

/// Line breaks and runs of spaces as 1 full-width space, or a half-width one next to a Latin word.
fn join_lines(s: &str) -> String {
    let s: Vec<char> = SPACE.replace_all(s.trim(), "　").chars().collect();
    let latin = |c: Option<&char>| c.is_some_and(|c| c.is_ascii_alphabetic());
    (0..s.len())
        .map(|i| {
            if s[i] == '　' && ((i > 0 && latin(s.get(i - 1))) || latin(s.get(i + 1))) {
                ' '
            } else {
                s[i]
            }
        })
        .collect()
}

/// A piece of a caption: its text without labels, sounds, ruby or ♪; the ruby as [kanji before it,
/// reading]; whether it is sung; and the （label） just before it.
pub type CaptionPiece = (String, Vec<(String, String)>, bool, Option<String>);

/// The sentences of 1 caption.
pub fn caption_pieces(text: &str) -> Vec<CaptionPiece> {
    let text = widen(&ARROW.replace_all(&OVERRIDE.replace_all(text, ""), "$1"));
    let mut out = Vec::new();
    let pieces: Vec<&str> = TAG.split(&text).collect();
    let mut tags: Vec<Option<String>> = vec![None];
    for m in TAG.find_iter(&text) {
        let inner: String = {
            let c: Vec<char> = m.as_str().chars().collect();
            c[1..c.len() - 1].iter().collect()
        };
        tags.push(Some(RUBY.replace_all(&inner, "$1").into_owned()));
    }
    for (piece, speaker) in pieces.into_iter().zip(tags) {
        let piece = piece
            .split('\n')
            .map(str::trim)
            .collect::<Vec<_>>()
            .join("\n");
        let sung = piece.contains(NOTES);
        let piece = piece.replace(NOTES, "");
        let ruby = RUBY
            .captures_iter(&piece)
            .map(|c| (c[1].to_owned(), c[2].to_owned()))
            .collect();
        let piece = join_lines(&RUBY.replace_all(&piece, "$1"));
        if !piece.is_empty() {
            out.push((piece, ruby, sung, speaker));
        }
    }
    out
}

/// The captions of the subtitle files of a folder, or of 1 file, in order: each piece of each
/// caption.
pub fn subtitles(path: &Path, counts: &mut Counts) -> Result<Vec<Sentence>, Error> {
    let mut files: Vec<std::path::PathBuf> = if path.is_dir() {
        std::fs::read_dir(path)?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| crate::jimaku::is_subtitle(&p.to_string_lossy()))
            .collect()
    } else {
        vec![path.to_owned()]
    };
    files.sort();
    let mut out = Vec::new();
    for (n, f) in files.iter().enumerate() {
        let name = f
            .file_name()
            .map(|x| x.to_string_lossy().into_owned())
            .unwrap_or_default();
        let ep = episode(&name, n as i64 + 1);
        out.extend(subtitle_text(
            &crate::jimaku::decode(&std::fs::read(f)?)
                .ok_or_else(|| Error::NotText(f.display().to_string()))?,
            ep,
            counts,
        ));
    }
    Ok(out)
}

/// The captions of the text of 1 subtitle file of the episode `ep`, whatever its format.
pub fn subtitle_text(content: &str, ep: i64, counts: &mut Counts) -> Vec<Sentence> {
    if ass::is_ass(content) {
        ass_text(content, ep, counts)
    } else {
        srt_text(content, ep, counts)
    }
}

/// The captions of the text of 1 .ass file of the episode `ep`.
pub fn ass_text(content: &str, ep: i64, counts: &mut Counts) -> Vec<Sentence> {
    let mut out = Vec::new();
    for (n, c) in ass::captions(content).into_iter().enumerate() {
        count(counts, "captions", 1);
        let from = out.len();
        add_pieces(
            &mut out,
            &c.text,
            ep,
            n as i64 + 1,
            (&c.start, &c.end),
            counts,
        );
        for r in &mut out[from..] {
            r.speaker = r.speaker.take().or(c.actor.clone());
            r.sung = (r.is_sung() || c.sung).then_some(true);
        }
    }
    out
}

/// The captions of the text of 1 .srt file of the episode `ep`.
pub fn srt_text(content: &str, ep: i64, counts: &mut Counts) -> Vec<Sentence> {
    let content = content.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    let mut out = Vec::new();
    for block in content.trim().split("\n\n") {
        let lines: Vec<&str> = block.split('\n').collect();
        let Some((at, t)) = lines
            .iter()
            .take(2)
            .enumerate()
            .find_map(|(i, l)| TIME.captures(l).map(|c| (i, c)))
        else {
            continue;
        };
        count(counts, "captions", 1);
        let body = lines[at + 1..].join("\n");
        let cue = lines[0]
            .trim()
            .parse::<i64>()
            .ok()
            .filter(|_| lines[0].trim().chars().all(|c| c.is_ascii_digit()))
            .unwrap_or(counts["captions"]);
        add_pieces(&mut out, &body, ep, cue, (&t[1], &t[2]), counts);
    }
    out
}

/// Adds the pieces of the caption `cue` of the episode `ep` that are Japanese.
fn add_pieces(
    out: &mut Vec<Sentence>,
    body: &str,
    ep: i64,
    cue: i64,
    times: (&str, &str),
    counts: &mut Counts,
) {
    for (part, (s, ruby, sung, speaker)) in caption_pieces(body).into_iter().enumerate() {
        if !JAPANESE.is_match(&s) {
            count(counts, "pieces with no Japanese (♪～, …)", 1);
            continue;
        }
        if s.contains('×') {
            count(counts, "censored (×××)", 1);
            continue;
        }
        let has_ruby = !ruby.is_empty();
        out.push(Sentence {
            id: ep * 100_000 + cue * 10 + part as i64,
            text: s,
            episode: Some(ep),
            start: Some(times.0.to_owned()),
            end: Some(times.1.to_owned()),
            speaker,
            ruby: has_ruby.then_some(ruby),
            sung: sung.then_some(true),
            ..Default::default()
        });
        if has_ruby {
            count(counts, "with ruby by the captioner", 1);
        }
        if sung {
            count(counts, "sung (♪)", 1);
        }
        count(counts, "caption pieces", 1);
    }
}

/// The rows whose text no row before them has.
pub fn unrepeated(rows: Vec<Sentence>, counts: &mut Counts) -> Vec<Sentence> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for r in rows {
        if !seen.insert(r.text.clone()) {
            count(counts, "repeats of an earlier sentence", 1);
            continue;
        }
        count(counts, "sentences", 1);
        out.push(r);
    }
    out
}

const NOT_CONTENT: [&str; 8] = [
    "補助記号",
    "空白",
    "記号",
    "感動詞",
    "助詞",
    "助動詞",
    "接頭辞",
    "接尾辞",
];

/// The number of words in the text that are not particles, auxiliaries, interjections, affixes or
/// symbols.
pub fn content_words(sd: &mut Sudachi, text: &str) -> Result<usize, Error> {
    Ok(sd
        .parse(text)?
        .iter()
        .filter(|m| !NOT_CONTENT.contains(&m.pos[0].as_str()))
        .count())
}

/// The rows whose text has at least n content words.
pub fn at_least(
    rows: Vec<Sentence>,
    n: usize,
    sd: &mut Sudachi,
    counts: &mut Counts,
) -> Result<Vec<Sentence>, Error> {
    let mut out = Vec::new();
    for r in rows {
        if content_words(sd, &r.text)? < n {
            count(counts, &format!("fewer than {n} content words"), 1);
            count(counts, "sentences", -1);
            continue;
        }
        out.push(r);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_caption_splits_at_its_labels() {
        assert_eq!(
            caption_pieces("{\\an8}（はなこ）えっと ええ\n（太郎）わああ～！"),
            [
                ("えっと　ええ".into(), vec![], false, Some("はなこ".into())),
                ("わああ～！".into(), vec![], false, Some("太郎".into()))
            ]
        );
        assert_eq!(
            caption_pieces("（花子(はなこ)）\n田中(たなか)さん\n　　元気？"),
            [(
                "田中さん　元気？".into(),
                vec![("田中".into(), "たなか".into())],
                false,
                Some("花子".into())
            )]
        );
        assert_eq!(caption_pieces("{\\an8}（ピアノの\n静かな音色）"), []);
        assert_eq!(
            caption_pieces("（はなこ）♪ 春の風は…"),
            [("春の風は…".into(), vec![], true, Some("はなこ".into()))]
        );
        assert_eq!(
            caption_pieces("“THE 名人”のような"),
            [("“THE 名人”のような".into(), vec![], false, None)]
        );
    }

    #[test]
    fn captions_from_television_are_cleaned() {
        assert_eq!(
            caption_pieces("あの ﾊﾟﾝﾀﾞは\n竹ﾊﾞｶﾘ食べる｡")[0].0,
            "あの　パンダは　竹バカリ食べる。"
        );
        assert_eq!(caption_pieces("急いだので➡\u{FE0E}")[0].0, "急いだので");
        assert_eq!(caption_pieces("《雨なら→》")[0].0, "《雨なら》");
        assert_eq!(caption_pieces("太郎･花子")[0].0, "太郎･花子");
        assert_eq!(
            caption_pieces("♬～空を")[0],
            ("～空を".into(), vec![], true, None)
        );
    }

    #[test]
    fn the_label_of_a_file_is_its_season_and_episode() {
        let label = |n: &str| episode_label(n).unwrap_or_default();
        assert_eq!(label("Some Show S01E01-[1080p].srt"), "S01E01");
        assert_eq!(label("[Group] Some Show! - 07 (1080p) [D9ACC05A].ass"), "7");
        assert_eq!(label("[Fan-Studio] SOME SHOW! [02][Ma10p_1080p].ass"), "2");
        assert_eq!(label("Semi;colon 01.ass"), "1");
        assert_eq!(label("Movie.srt"), "");
    }

    #[test]
    fn the_episode_comes_from_the_file_name() {
        assert_eq!(episode("Some.Show.S01E08.srt", 1), 8);
        assert_eq!(episode("ある・ばん・ぐみ！ 第3話.srt", 1), 3);
        assert_eq!(episode("other.srt", 4), 4);
    }

    #[test]
    fn a_sentence_has_its_first_line_of_the_index() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("jpn_indices.csv"),
            "1\t9\t猫 が(#2028930)\r\n2\t9\t犬\n1\t8\t鳥\nx\n",
        )
        .unwrap();
        let rows = [Sentence {
            id: 1,
            ..Default::default()
        }];
        assert_eq!(
            tatoeba_index(dir.path(), &rows).unwrap(),
            [IndexLine {
                id: 1,
                words: "猫 が(#2028930)".into()
            }]
        );
    }
}
