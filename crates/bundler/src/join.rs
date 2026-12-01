//! The captions of a show as sentences of written Japanese.
//!
//! A captioner splits a sentence across captions, and puts a space where written Japanese has 、 or
//! 。 or nothing. A model rewrites the captions of an episode, a window at a time, as lines of
//! written Japanese, each a sentence of one person, with the caption of another person that cuts
//! into it left out. The answer counts only as far as its lines are the captions with no other
//! change; the caption where it goes wrong stays as it is, and the next window starts after it.

use std::collections::{BTreeMap, HashSet};

use crate::Error;
use crate::adapters::{Counts, count};
use crate::prompts::{JOIN, fill};
use crate::sentences::Sentence;
use crate::text::starts_with_at;

/// The captions each prompt rewrites, and those before and after it that it sees.
pub const WINDOW: usize = 30;
pub const CONTEXT: usize = 5;
/// The most captions a line may leave out.
const MAX_DROPPED: usize = 3;

/// Milliseconds of an SRT time.
pub fn ms(t: &str) -> i64 {
    let t = t.replace(',', ".");
    let p: Vec<&str> = t.split(':').collect();
    if p.len() != 3 {
        return 0;
    }
    let (h, m, s): (i64, i64, f64) = (
        p[0].parse().unwrap_or(0),
        p[1].parse().unwrap_or(0),
        p[2].parse().unwrap_or(0.0),
    );
    (((h * 3600 + m * 60) as f64 + s) * 1000.0) as i64
}

fn caption_line(n: usize, row: &Sentence, prev: Option<&Sentence>) -> String {
    let gap = match prev {
        None => String::new(),
        Some(p) => {
            let g = (ms(row.start.as_deref().unwrap_or("")) - ms(p.end.as_deref().unwrap_or("")))
                .max(0) as f64
                / 1000.0;
            format!(" [+{g:.1}s]")
        }
    };
    let who = row
        .speaker
        .as_ref()
        .map(|s| format!(" {s}:"))
        .unwrap_or_default();
    format!("{n}{gap}{who} {}", row.text)
}

/// The prompt that rewrites the captions of an episode from w (0-based), and the end of the
/// captions it shows.
pub fn prompt(rows: &[Sentence], w: usize) -> (String, usize) {
    let lo = w.saturating_sub(CONTEXT);
    let last = rows.len().min(w + WINDOW);
    let hi = rows.len().min(w + WINDOW + CONTEXT);
    let lines: Vec<String> = (lo..hi)
        .map(|i| {
            caption_line(
                i + 1,
                &rows[i],
                if i > lo { Some(&rows[i - 1]) } else { None },
            )
        })
        .collect();
    let p = fill(
        JOIN,
        &[
            ("captions", &lines.join("\n")),
            ("first", &(w + 1).to_string()),
            ("last", &last.to_string()),
        ],
    );
    (p, hi)
}

pub fn bare(s: &str) -> Vec<char> {
    s.chars().filter(|c| !"　 、。".contains(*c)).collect()
}

enum Cover {
    /// The captions to j, and those left out.
    Whole(usize, Vec<usize>),
    /// The target begins such captions.
    Prefix,
}

/// Whether the captions from i, less some, make the target: each with its spaces, 、 and 。 gone,
/// and the … at its end too if a caption follows it on the line. A dropped caption lies between 2
/// that are not.
fn cover(rows: &[Vec<char>], i: usize, hi: usize, target: &[char]) -> Option<Cover> {
    let mut prefix = false;
    fn go(
        rows: &[Vec<char>],
        hi: usize,
        target: &[char],
        c: usize,
        pos: usize,
        dropped: Vec<usize>,
        prefix: &mut bool,
    ) -> Option<(usize, Vec<usize>)> {
        if c >= hi {
            return None;
        }
        let text = &rows[c];
        let trimmed: Vec<char> = {
            let mut t = text.clone();
            while t.last() == Some(&'…') {
                t.pop();
            }
            t
        };
        let mut options = vec![text.clone()];
        if trimmed != *text {
            options.push(trimmed);
        }
        for t in &options {
            if starts_with_at(target, t, pos) {
                if pos + t.len() == target.len() && t == text {
                    return Some((c + 1, dropped));
                }
                if pos + t.len() < target.len()
                    && let Some(found) = go(
                        rows,
                        hi,
                        target,
                        c + 1,
                        pos + t.len(),
                        dropped.clone(),
                        prefix,
                    )
                {
                    return Some(found);
                }
            } else if t == text && text.starts_with(&target[pos..]) {
                *prefix = true;
            }
        }
        if pos > 0 && dropped.len() < MAX_DROPPED {
            let mut d = dropped;
            d.push(c);
            return go(rows, hi, target, c + 1, pos, d, prefix);
        }
        None
    }
    match go(rows, hi, target, i, 0, Vec::new(), &mut prefix) {
        Some((j, d)) => Some(Cover::Whole(j, d)),
        None if prefix => Some(Cover::Prefix),
        None => None,
    }
}

/// The answers of {key: prompt}.
pub type Ask<'a> =
    dyn FnMut(&BTreeMap<String, String>) -> Result<BTreeMap<String, String>, Error> + 'a;

/// A line of an answer: the captions i..j, less those dropped, and its text.
pub type Group = (usize, usize, String, Vec<usize>);

/// The captions that each line of the answer covers, from w, up to the first line that covers
/// none; and whether every line does. A line that is a caption dropped before it is left out too.
pub fn align(rows: &[Sentence], w: usize, hi: usize, answer: &str) -> (Vec<Group>, bool) {
    let bares: Vec<Vec<char>> = rows.iter().map(|r| bare(&r.text)).collect();
    let (mut out, mut i, mut text) = (Vec::new(), w, String::new());
    let mut dropped: HashSet<Vec<char>> = HashSet::new();
    for line in answer.lines().map(str::trim) {
        if line.is_empty() {
            continue;
        }
        if text.is_empty() && dropped.contains(&bare(line)) {
            continue;
        }
        text += line;
        match cover(&bares, i, hi, &bare(&text)) {
            None => return (out, false),
            Some(Cover::Prefix) => {}
            Some(Cover::Whole(j, d)) => {
                dropped.extend(d.iter().map(|c| bares[*c].clone()));
                out.push((i, j, std::mem::take(&mut text), d));
                i = j;
            }
        }
    }
    let whole = !out.is_empty() && text.is_empty();
    (out, whole)
}

/// The row of the sentence of the captions i..j, less those dropped: the id, speaker and start of
/// the first, the end of the last.
fn sentence(rows: &[Sentence], i: usize, j: usize, text: &str, dropped: &[usize]) -> Sentence {
    let kept: Vec<&Sentence> = (i..j)
        .filter(|c| !dropped.contains(c))
        .map(|c| &rows[c])
        .collect();
    let ruby: Vec<(String, String)> = kept
        .iter()
        .flat_map(|x| x.ruby.clone().unwrap_or_default())
        .collect();
    Sentence {
        text: text.to_owned(),
        end: kept[kept.len() - 1].end.clone(),
        ruby: (!ruby.is_empty()).then_some(ruby),
        ..kept[0].clone()
    }
}

/// The sentences of the captions (rows of the srt adapter, in order). `ask` gives the answers of
/// {key: prompt}; the windows of each episode go one after another, the episodes at once. A sung
/// caption (♪) stays as it is.
pub fn join(
    captions: &[Sentence],
    ask: &mut Ask,
    counts: &mut Counts,
) -> Result<Vec<Sentence>, Error> {
    let mut episodes: BTreeMap<i64, Vec<Sentence>> = BTreeMap::new();
    let mut order: Vec<i64> = Vec::new();
    for r in captions.iter().filter(|r| !r.is_sung()) {
        let ep = r.episode.unwrap_or(0);
        if !episodes.contains_key(&ep) {
            order.push(ep);
        }
        episodes.entry(ep).or_default().push(r.clone());
    }
    let mut at: BTreeMap<i64, usize> = order.iter().map(|ep| (*ep, 0)).collect();
    let mut out: BTreeMap<i64, Vec<Sentence>> = BTreeMap::new();
    while order.iter().any(|ep| at[ep] < episodes[ep].len()) {
        let mut todo: BTreeMap<String, (i64, String, usize)> = BTreeMap::new();
        for ep in &order {
            let rows = &episodes[ep];
            if at[ep] < rows.len() {
                let (p, hi) = prompt(rows, at[ep]);
                let hash = sha1_smol::Sha1::from(p.as_bytes()).digest().to_string();
                todo.insert(format!("e{ep}-{}-{}", at[ep] + 1, &hash[..8]), (*ep, p, hi));
            }
        }
        let got = ask(&todo
            .iter()
            .map(|(k, (_, p, _))| (k.clone(), p.clone()))
            .collect())?;
        for (key, (ep, _, hi)) in &todo {
            let rows = &episodes[ep];
            let w = at[ep];
            let last = rows.len().min(w + WINDOW);
            let (found, whole) = align(rows, w, *hi, got.get(key).map_or("", String::as_str));
            // the next window starts after them
            let mut found: Vec<Group> = found.into_iter().filter(|g| g.0 < last).collect();
            if !whole {
                let k = found.last().map_or(w, |g| g.1);
                count(
                    counts,
                    "windows whose answer is not the captions, from the caption it goes wrong at",
                    1,
                );
                if k < rows.len() {
                    found.push((k, k + 1, rows[k].text.clone(), Vec::new()));
                }
            }
            for (i, j, text, dropped) in &found {
                out.entry(*ep)
                    .or_default()
                    .push(sentence(rows, *i, *j, text, dropped));
                count(counts, "captions", (j - i) as i64);
                let kept = (j - i - dropped.len()) as i64;
                if kept > 1 {
                    count(counts, "captions joined", kept);
                }
                count(
                    counts,
                    "captions dropped: another person's cutting into a sentence",
                    dropped.len() as i64,
                );
            }
            at.insert(*ep, found.last().map_or(rows.len(), |g| g.1));
        }
    }
    let sung: Vec<Sentence> = captions.iter().filter(|r| r.is_sung()).cloned().collect();
    count(counts, "sung captions, as they are", sung.len() as i64);
    let mut rows: Vec<Sentence> = order
        .iter()
        .flat_map(|ep| out.remove(ep).unwrap_or_default())
        .chain(sung)
        .collect();
    rows.sort_by_key(|r| {
        (
            r.episode.unwrap_or(0),
            ms(r.start.as_deref().unwrap_or("")),
            r.id,
        )
    });
    Ok(rows)
}

/// The number of windows the captions take, at the least: for the price of a join.
pub fn windows(captions: &[Sentence]) -> usize {
    let mut per_episode: BTreeMap<i64, usize> = BTreeMap::new();
    for r in captions.iter().filter(|r| !r.is_sung()) {
        *per_episode.entry(r.episode.unwrap_or(0)).or_default() += 1;
    }
    per_episode.values().map(|n| n.div_ceil(WINDOW - 2)).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn captions(texts: &[&str]) -> Vec<Sentence> {
        texts
            .iter()
            .enumerate()
            .map(|(i, t)| Sentence {
                id: i as i64 + 1,
                text: (*t).into(),
                episode: Some(1),
                start: Some(format!("00:00:0{i},000")),
                end: Some(format!("00:00:0{i},500")),
                ..Default::default()
            })
            .collect()
    }

    fn rows() -> Vec<Sentence> {
        captions(&[
            "朝も夜も　勉強　勉強で",
            "それは大変だね",
            "宿題続きで　日曜も塾に通う",
            "先に終わった人は…",
            "帰るんだ",
            "明日 CAFE集合ね！",
        ])
    }

    #[test]
    fn the_lines_are_the_captions_with_new_spaces_and_an_interruption_left_out() {
        let (found, whole) = align(
            &rows(),
            0,
            6,
            "朝も夜も、勉強、勉強で、宿題続きで、日曜も塾に通う。\nそれは大変だね。\n先に終わった人は、帰るんだ。\n明日、CAFE集合ね！",
        );
        assert!(whole);
        assert_eq!(
            found
                .iter()
                .map(|g| (g.0, g.1, g.3.clone()))
                .collect::<Vec<_>>(),
            [(0, 3, vec![1]), (3, 5, vec![]), (5, 6, vec![])]
        );
    }

    #[test]
    fn an_answer_counts_as_far_as_it_is_the_captions() {
        assert_eq!(
            align(&rows(), 0, 6, "朝も夜も、勉強、勉強で。\n宿題続きで。"),
            (
                vec![(0, 1, "朝も夜も、勉強、勉強で。".into(), vec![])],
                false
            )
        );
        assert_eq!(
            align(&rows(), 3, 6, "先に終わった人が帰るんだ。"),
            (vec![], false)
        );
        assert!(
            !align(
                &rows(),
                0,
                6,
                "朝も夜も、勉強、勉強で。\n宿題続きで、日曜も塾に通う。"
            )
            .1
        );
    }

    #[test]
    fn the_sentences_start_where_their_window_says() {
        let mut rows = captions(&["わたしは", "本当に？", "泳ぎたい", "雨だ"]);
        rows.push(Sentence {
            id: 9,
            text: "♪ 歌".into(),
            sung: Some(true),
            ..rows[0].clone()
        });
        let mut answers = vec!["わたしは、泳ぎたい。\n本当に？\n雨".to_owned()].into_iter();
        let got = join(
            &rows,
            &mut |todo| {
                Ok(todo
                    .keys()
                    .map(|k| (k.clone(), answers.next().unwrap_or_default()))
                    .collect())
            },
            &mut Counts::new(),
        )
        .unwrap();
        assert_eq!(
            got.iter()
                .map(|r| (r.id, r.text.as_str(), r.end.as_deref().unwrap()))
                .collect::<Vec<_>>(),
            [
                (1, "わたしは、泳ぎたい。", "00:00:02,500"),
                (9, "♪ 歌", "00:00:00,500"),
                (4, "雨だ", "00:00:03,500")
            ]
        );
    }
}
