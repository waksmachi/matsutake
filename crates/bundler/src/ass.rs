//! The captions of an .ass (or .ssa) subtitle file that are Japanese dialogue or lyrics.
//!
//! - A file can hold several languages, each in styles of its own, whose names say little: a style
//!   is Japanese if enough of its lines have kana. Where the lines of a style have 2 rows, 1 for
//!   each language, the rows are told apart the same way.
//! - A file captured from television draws each row of a caption, and each ruby, as a line of its
//!   own at a place on the screen: the rows of a caption are joined again, and the ruby go.
//! - Comments, drawings, and the copies of a line that draw its border or its glow go. Lines can
//!   be in any order, so they are sorted by time.
//! - Lyrics (karaoke, or a style named after a song) are sung.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::LazyLock;

use regex::Regex;

use crate::join::ms;
use crate::text::is_kanji;

/// The share of the lines of a style that have kana, at the least, for it to be Japanese.
const KANA_SHARE: f64 = 1.0 / 3.0;
/// The size of ruby against that of its text, at the most.
const RUBY_SIZE: f64 = 0.75;

/// A caption: its times as the file writes them, its text with a line break between its rows, who
/// says it if the file tells, and whether it is sung.
#[derive(Clone, Debug, PartialEq)]
pub struct Caption {
    pub start: String,
    pub end: String,
    pub text: String,
    pub actor: Option<String>,
    pub sung: bool,
}

static BLOCK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{[^}]*\}").unwrap());
static POS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\\pos\(\s*(-?[\d.]+)\s*,\s*(-?[\d.]+)\s*\)").unwrap());
static SCALE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\\fscy([\d.]+)").unwrap());
static SIZE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\\fs([\d.]+)").unwrap());
static COLOUR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\\1?c&?H?([0-9A-Fa-f]+)").unwrap());
static DRAWING: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\\p[1-9]").unwrap());
static KARAOKE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\\[kK][fo]?\d").unwrap());
static SONG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^n?c?(op|ed)(\d|[^a-z]|jp?|$)|song|lyric|opening|ending|insert|歌").unwrap()
});

struct Line {
    start: String,
    end: String,
    style: String,
    actor: String,
    raw: String,
    rows: Vec<String>,
}

fn is_kana(c: char) -> bool {
    ('ぁ'..='ゖ').contains(&c) || ('ァ'..='ヺ').contains(&c) || ('ｦ'..='ﾝ').contains(&c)
}

fn has_kana(s: &str) -> bool {
    s.chars().any(is_kana)
}

/// Whether text is an .ass or .ssa file.
pub fn is_ass(text: &str) -> bool {
    text.lines()
        .any(|l| l.trim().eq_ignore_ascii_case("[events]"))
}

/// The lines of dialogue, and the size of the font of each style.
fn parse(text: &str) -> (Vec<Line>, HashMap<String, f64>) {
    let columns =
        |l: &str| -> Vec<String> { l.split(',').map(|c| c.trim().to_lowercase()).collect() };
    let mut section = String::new();
    let mut format = columns("layer,start,end,style,name,marginl,marginr,marginv,effect,text");
    let mut style_format: Vec<String> = Vec::new();
    let (mut lines, mut sizes) = (Vec::new(), HashMap::new());
    for l in text.lines().map(str::trim) {
        if l.starts_with('[') && l.ends_with(']') {
            section = l.to_lowercase();
            continue;
        }
        let Some((kind, rest)) = l.split_once(':') else {
            continue;
        };
        let rest = rest.trim_start();
        match (section.as_str(), kind.trim().to_lowercase().as_str()) {
            ("[events]", "format") => format = columns(rest),
            ("[events]", "dialogue") => {
                let fields: Vec<&str> = rest.splitn(format.len(), ',').collect();
                let field = |name: &str| {
                    let i = format.iter().position(|c| c == name);
                    i.and_then(|i| fields.get(i)).copied().unwrap_or("")
                };
                let raw = field("text");
                if DRAWING.is_match(raw) {
                    continue;
                }
                let plain = BLOCK.replace_all(raw, "").replace("\\h", " ");
                let rows: Vec<String> = plain
                    .split("\\N")
                    .flat_map(|r| r.split("\\n"))
                    .map(|r| r.trim().to_owned())
                    .filter(|r| !r.is_empty())
                    .collect();
                let actor = match field("name") {
                    "" => field("actor"),
                    name => name,
                };
                lines.push(Line {
                    start: field("start").trim().to_owned(),
                    end: field("end").trim().to_owned(),
                    style: field("style").trim().trim_start_matches('*').to_owned(),
                    actor: actor.trim().to_owned(),
                    raw: raw.to_owned(),
                    rows,
                });
            }
            (s, "format") if s.ends_with("styles]") => style_format = columns(rest),
            (s, "style") if s.ends_with("styles]") => {
                let fields: Vec<&str> = rest.split(',').map(str::trim).collect();
                let field = |name: &str| {
                    let i = style_format.iter().position(|c| c == name)?;
                    fields.get(i).copied()
                };
                if let (Some(name), Some(size)) = (
                    field("name"),
                    field("fontsize").and_then(|s| s.parse::<f64>().ok()),
                ) {
                    sizes.insert(name.trim_start_matches('*').to_owned(), size);
                }
            }
            _ => {}
        }
    }
    (lines, sizes)
}

/// Leaves the lines of Japanese styles, and their Japanese rows.
fn japanese(lines: &mut Vec<Line>) {
    lines.retain(|l| !l.rows.is_empty());
    let mut styles: BTreeMap<String, (usize, usize, [usize; 3])> = BTreeMap::new();
    for l in lines.iter() {
        let s = styles.entry(l.style.clone()).or_default();
        s.0 += 1;
        s.1 += l.rows.iter().any(|r| has_kana(r)) as usize;
        if let [a, b] = l.rows.as_slice() {
            s.2[2] += 1;
            s.2[0] += has_kana(a) as usize;
            s.2[1] += has_kana(b) as usize;
        }
    }
    lines.retain(|l| {
        let s = &styles[&l.style];
        s.1 as f64 >= s.0 as f64 * KANA_SHARE
    });
    for l in lines.iter_mut() {
        let [first, second, pairs] = styles[&l.style].2;
        let few = |n: usize| n * 10 < pairs;
        let most = |n: usize| n * 2 > pairs;
        if pairs < 10 || !((few(first) && most(second)) || (few(second) && most(first))) {
            continue;
        }
        // Each line of the style is written in 2 languages.
        match l.rows.len() {
            2 => {
                l.rows.remove(if few(first) { 0 } else { 1 });
            }
            _ => l.rows.retain(|r| has_kana(r)),
        }
    }
    lines.retain(|l| !l.rows.is_empty());
}

fn number(re: &Regex, s: &str) -> Option<f64> {
    re.captures(s)?[1].parse().ok()
}

/// The captions of the file, in order of time.
pub fn captions(text: &str) -> Vec<Caption> {
    let (mut lines, sizes) = parse(text);
    japanese(&mut lines);
    let mut seen = HashSet::new();
    lines.retain(|l| {
        seen.insert((
            l.start.clone(),
            l.end.clone(),
            l.rows.clone(),
            POS.find(&l.raw).map(|m| m.as_str().to_owned()),
        ))
    });
    // The size of the text is that of the style of the most lines.
    let mut count: HashMap<&str, usize> = HashMap::new();
    for l in &lines {
        *count.entry(&l.style).or_default() += 1;
    }
    let main = count
        .iter()
        .max_by_key(|(s, n)| (**n, std::cmp::Reverse(**s)))
        .and_then(|(s, _)| sizes.get(*s).copied());
    let size = |l: &Line| -> Option<f64> {
        let font = number(&SIZE, &l.raw).or(sizes.get(&l.style).copied())?;
        Some(font * number(&SCALE, &l.raw).unwrap_or(100.0) / 100.0)
    };
    let ruby = |l: &Line| {
        let small = matches!((size(l), main), (Some(s), Some(m)) if s <= m * RUBY_SIZE);
        small
            && POS.is_match(&l.raw)
            && l.rows
                .iter()
                .all(|r| has_kana(r) && !r.chars().any(is_kanji))
    };
    let mut kept: Vec<Line> = Vec::new();
    for l in lines {
        if !ruby(&l) {
            kept.push(l);
        }
    }
    let actors: HashSet<&str> = kept
        .iter()
        .map(|l| l.actor.as_str())
        .filter(|a| !a.is_empty())
        .collect();
    let actors_tell = actors.len() > 1;
    // The positioned lines of the same times and style are the rows of 1 caption.
    let mut groups: Vec<Vec<&Line>> = Vec::new();
    let mut open: HashMap<(&str, &str, &str), usize> = HashMap::new();
    for l in &kept {
        let key = (l.start.as_str(), l.end.as_str(), l.style.as_str());
        match open.get(&key) {
            Some(&g) if POS.is_match(&l.raw) => groups[g].push(l),
            _ => {
                if POS.is_match(&l.raw) {
                    open.insert(key, groups.len());
                }
                groups.push(vec![l]);
            }
        }
    }
    let mut out = Vec::new();
    for mut g in groups {
        let place = |l: &Line| {
            POS.captures(&l.raw)
                .map(|c| (c[2].parse().unwrap_or(0.0), c[1].parse().unwrap_or(0.0)))
                .unwrap_or((0.0, 0.0))
        };
        g.sort_by(|a, b| {
            place(a)
                .partial_cmp(&place(b))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let mut rows: Vec<(f64, String)> = Vec::new();
        let mut colour: Option<String> = None;
        let flush = |rows: &mut Vec<(f64, String)>, out: &mut Vec<Caption>, l: &Line| {
            let mut text = String::new();
            let mut last: Option<f64> = None;
            for (y, t) in rows.drain(..) {
                if last.is_some_and(|p| (y - p).abs() > main.unwrap_or(40.0) / 2.0) {
                    text.push('\n');
                }
                text += &t;
                last = Some(y);
            }
            if !text.trim().is_empty() {
                out.push(Caption {
                    start: l.start.clone(),
                    end: l.end.clone(),
                    text,
                    actor: (actors_tell && !l.actor.is_empty()).then(|| l.actor.clone()),
                    sung: KARAOKE.is_match(&l.raw) || SONG.is_match(&l.style),
                });
            }
        };
        let first = g[0];
        for l in g {
            // Another colour is another speaker.
            let c = COLOUR
                .captures(&l.raw)
                .map(|c| c[1].trim_start_matches('0').to_uppercase());
            if !rows.is_empty() && c != colour && POS.is_match(&l.raw) {
                flush(&mut rows, &mut out, first);
            }
            colour = c;
            let y = place(l).0;
            for (i, r) in l.rows.iter().enumerate() {
                rows.push((y + i as f64 * 1000.0, r.clone()));
            }
        }
        flush(&mut rows, &mut out, first);
    }
    out.sort_by_key(|c| ms(&c.start));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(events: &[&str]) -> String {
        format!(
            "[Script Info]\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize\nStyle: Default,A,60\n\
             Style: Rubi,A,30\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, \
             MarginV, Effect, Text\n{}\n",
            events.join("\n")
        )
    }

    fn line(start: u32, style: &str, text: &str) -> String {
        format!(
            "Dialogue: 0,0:00:{start:02}.00,0:00:{:02}.00,{style},,0,0,0,,{text}",
            start + 1
        )
    }

    fn texts(events: &[String]) -> Vec<String> {
        let e: Vec<&str> = events.iter().map(String::as_str).collect();
        captions(&file(&e)).into_iter().map(|c| c.text).collect()
    }

    #[test]
    fn the_japanese_styles_stay_whatever_their_names() {
        let mut e = Vec::new();
        for i in 0..6 {
            e.push(line(i, "A", "猫が好きだよ"));
            e.push(line(i, "B", "我喜欢猫"));
            e.push(line(i, "C", "I like cats, コーヒー, no"));
            e.push(line(i, "C", "I like cats"));
            e.push(line(i, "C", "I like dogs"));
            e.push(line(i, "C", "I like tea"));
        }
        e.push(line(7, "A", "全員集合！"));
        let got = texts(&e);
        assert!(
            got.iter().all(|t| t == "猫が好きだよ" || t == "全員集合！"),
            "{got:?}"
        );
        assert_eq!(got.len(), 7);
    }

    #[test]
    fn a_line_of_2_languages_keeps_its_japanese_row() {
        let mut e: Vec<String> = (0..12)
            .map(|i| {
                line(
                    i,
                    "Default",
                    &format!("谢谢你{i}\\N{{\\fs35}}ありがとう{i}"),
                )
            })
            .collect();
        e.push(line(13, "Default", "什么\\N全員集合！"));
        e.push(line(14, "Default", "没有翻译"));
        let got = texts(&e);
        assert_eq!(got[0], "ありがとう0");
        assert_eq!(got[12], "全員集合！");
        assert_eq!(got.len(), 13);
    }

    #[test]
    fn the_rows_of_a_caption_join_and_its_ruby_go() {
        let e = [
            line(1, "Default", "{\\pos(252,137)\\c&H0000FF00}南の島で一番の"),
            line(1, "Default", "{\\pos(372,77)\\c&H0000FF00}これが"),
            line(1, "Default", "{\\pos(512,137)\\c&H0000FF00\\fscx50}海。"),
            line(
                1,
                "Default",
                "{\\pos(260,110)\\c&H0000FF00\\fscx50\\fscy50}みなみ",
            ),
            line(1, "Rubi", "{\\pos(260,50)}しま"),
            line(1, "Default", "{\\pos(252,337)\\c&H0000FFFF}もう近いね"),
        ];
        assert_eq!(texts(&e), ["これが\n南の島で一番の海。", "もう近いね"]);
    }

    #[test]
    fn copies_comments_and_drawings_go_and_the_lines_are_in_order_of_time() {
        let e = [
            line(5, "Default", "{\\blur4}そうだね"),
            line(5, "Default", "{\\blur1}そうだね"),
            line(2, "Default", "ねえ\\N聞いてる？"),
            line(3, "Default", "{\\p1}m 0 0 l 1 1"),
            line(3, "Default", "何").replace("Dialogue", "Comment"),
        ];
        assert_eq!(texts(&e), ["ねえ\n聞いてる？", "そうだね"]);
    }

    #[test]
    fn lyrics_are_sung_and_the_text_can_hold_commas() {
        let text = file(&[
            &line(1, "OP - JP", "風よ, もっと遠く"),
            &line(2, "Default", "{\\k20}か{\\k30}ぜ"),
            &line(3, "Default", "おはよう"),
            &line(4, "Editorial", "です"),
        ]);
        let got: Vec<(String, bool)> = captions(&text)
            .into_iter()
            .map(|c| (c.text, c.sung))
            .collect();
        assert_eq!(
            got,
            [
                ("風よ, もっと遠く".to_owned(), true),
                ("かぜ".into(), true),
                ("おはよう".into(), false),
                ("です".into(), false)
            ]
        );
    }
}
