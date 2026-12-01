//! The cases that shaped the check, the cut, the entries and the furigana. They read content.db
//! (app/assets) and SudachiDict full (tools/bundler/sources, which `bundler data` fills), and load
//! in a few seconds; without them, they pass without checking anything.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use bundler::dictcheck::{Dictionary, check};
use bundler::entries::Entries;
use bundler::furigana::Furigana;
use bundler::sentences::furigana_text;
use bundler::sudachi::Sudachi;
use bundler::verdict::verdict;
use bundler::words::{Lexicon, LexiconData, Piece};

struct Data {
    kd: Arc<Dictionary>,
    lx: Mutex<Lexicon>,
    en: Entries,
    fg: Furigana,
}

fn repo(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}

fn data() -> Option<&'static Data> {
    static DATA: OnceLock<Option<Data>> = OnceLock::new();
    DATA.get_or_init(|| {
        let (content, dic) = (
            repo("app/assets/content.db"),
            repo("tools/bundler/sources/system_full.dic"),
        );
        if !(content.exists() && dic.exists()) {
            eprintln!("no content.db or SudachiDict: the cases check nothing");
            return None;
        }
        let con = rusqlite::Connection::open_with_flags(
            content,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .unwrap();
        let kd = Arc::new(Dictionary::load(&con).unwrap());
        let sd = Sudachi::open(&dic, &repo("crates/bundler/resources/sudachi")).unwrap();
        let lx = Lexicon::new(kd.clone(), sd, Arc::new(LexiconData::load(&con).unwrap()));
        let en = Entries::load(&con, bundler::data::INDEX_WORDS).unwrap();
        let fg = Furigana::load(&con).unwrap();
        Some(Data {
            kd,
            lx: Mutex::new(lx),
            en,
            fg,
        })
    })
    .as_ref()
}

fn passes(d: &Data, s: &str, r: &str) -> bool {
    check(&d.kd, s, &[], r).is_none() && d.lx.lock().unwrap().passes(s, &[], r).unwrap().is_none()
}

type Words = Vec<(String, Option<u32>, &'static str)>;

/// The words of a sentence read `reading`, as (text, entry, how), and the pieces of its cut.
fn words(d: &Data, s: &str, r: &str) -> (Words, Vec<Piece>) {
    let mut lx = d.lx.lock().unwrap();
    let (t, ms, pieces) = lx.cut(s, &[], r).unwrap().expect("a cut");
    let ws =
        d.en.links(&mut lx, &t, &ms, &pieces)
            .into_iter()
            .map(|l| (t.text[l.start..l.end].iter().collect(), l.word_id, l.how))
            .collect();
    (ws, pieces)
}

fn has(ws: &[(String, Option<u32>, &str)], text: &str, w: Option<u32>, how: &str) -> bool {
    ws.iter().any(|x| x.0 == text && x.1 == w && x.2 == how)
}

#[test]
fn a_word_with_kana_inside() {
    let Some(d) = data() else { return };
    assert!(passes(
        d,
        "では、後ほどご連絡します。",
        "デワ、ノチホドゴレンラクシマス。"
    ));
    assert!(!passes(
        d,
        "では、後ほどご連絡します。",
        "デワ、アトホドゴレンラクシマス。"
    ));
}

#[test]
fn a_merge_into_a_jmdict_word() {
    let Some(d) = data() else { return };
    assert!(passes(d, "五月二十日に会う。", "ゴガツハツカニアウ。"));
    assert!(passes(d, "四月一日に行った。", "シガツツイタチニイッタ。"));
}

#[test]
fn the_jmdict_readings_of_inflected_words() {
    let Some(d) = data() else { return };
    assert!(passes(
        d,
        "寒い夜には、暖炉で薪を燃すのが日課だ。",
        "サムイヨルニワ、ダンロデマキヲモヤスノガニッカダ。"
    ));
}

#[test]
fn numbers_are_read_as_numbers() {
    let Some(d) = data() else { return };
    let v = |s: &str, r: &str| verdict(&d.kd, &mut d.lx.lock().unwrap(), s, &[], r).unwrap();
    assert_eq!(v("7時30分だ。", "シチジサンジュップンダ。"), None);
    assert_eq!(v("２０歳です。", "ハタチデス。"), None);
    assert_eq!(v("1,000円", "イッセンエン"), None);
    assert!(v("7時30分だ。", "シチジサンプンダ。").is_some());
    assert!(v("１０人", "イチニン").is_some());
    assert!(v("２回", "２カイ").is_some());
}

#[test]
fn the_reading_picks_the_entry() {
    let Some(d) = data() else { return };
    let (ws, _) = words(d, "彼が通った道。", "カレガトオッタミチ。");
    assert!(has(&ws, "通っ", Some(1433030), "1 entry")); // 通る, not 通う
}

#[test]
fn a_potential_verb() {
    let Some(d) = data() else { return };
    let (ws, _) = words(d, "涙を隠せない。", "ナミダヲカクセナイ。");
    assert_eq!((ws[2].0.as_str(), ws[2].1), ("隠せ", Some(1170650))); // 隠す
}

#[test]
fn particles_stay_apart() {
    let Some(d) = data() else { return };
    let (ws, _) = words(d, "彼の妻。", "カレノツマ。");
    assert_eq!(
        ws.iter().map(|w| w.0.as_str()).collect::<Vec<_>>(),
        ["彼", "の", "妻"]
    );
    assert_eq!(ws[2].2, "homograph"); // wife, gable, my dear
}

#[test]
fn the_auxiliaries_the_index_does_not_link() {
    let Some(d) = data() else { return };
    let (ws, _) = words(d, "どこから来ましたか？", "ドコカラキマシタカ？");
    assert!(has(&ws, "まし", None, "auxiliary"));
    assert!(has(&ws, "た", None, "auxiliary"));
}

#[test]
fn a_compound_links_its_parts() {
    let Some(d) = data() else { return };
    let (ws, _) = words(
        d,
        "私は海外旅行に行った。",
        "ワタシワカイガイリョコウニイッタ。",
    );
    assert!(has(&ws, "海外旅行", Some(1772620), "1 entry"));
    assert!(has(&ws, "海外", Some(1201260), "part"));
    assert!(has(&ws, "旅行", Some(1553170), "part"));
}

#[test]
fn a_cut_finer_than_sudachi() {
    let Some(d) = data() else { return };
    let (ws, _) = words(d, "木の間に家が見える。", "キノアイダニイエガミエル。");
    assert_eq!(
        ws.iter().take(3).map(|w| w.0.as_str()).collect::<Vec<_>>(),
        ["木", "の", "間"]
    );
}

#[test]
fn a_counter_after_digits() {
    let Some(d) = data() else { return };
    let (ws, _) = words(
        d,
        "列車が１０分で出ます。",
        "レッシャガジュップンデデマス。",
    );
    assert!(ws.iter().any(|w| w.0 == "分"));
}

#[test]
fn a_classical_lemma_is_not_used() {
    let Some(d) = data() else { return };
    let (ws, _) = words(d, "良い革は何年ももつ。", "ヨイカワワナンネンモモツ。");
    assert_eq!((ws[0].0.as_str(), ws[0].1), ("良い", Some(1605820)));
}

#[test]
fn furigana_per_kanji_and_okurigana() {
    let Some(d) = data() else { return };
    let s = "明日電話を待ってるよ。";
    let (_, pieces) = words(d, s, "アシタデンワヲマッテルヨ。");
    assert_eq!(
        d.fg.sentence(s, &pieces),
        "[明日|あした][電話|でん|わ]を[待|ま]ってるよ。"
    );
}

#[test]
fn furigana_spell_the_sentence() {
    let Some(d) = data() else { return };
    let s = "１２０センチの彼の妻。";
    let (_, pieces) = words(d, s, "ヒャクニジュッセンチノカレノツマ。");
    assert_eq!(
        furigana_text(&d.fg.sentence(s, &pieces)).as_deref(),
        Some(s)
    );
}

#[test]
fn a_marked_name_takes_any_reading() {
    let Some(d) = data() else { return };
    let passes = |s: &str, names: &[(usize, usize)], r: &str| {
        verdict(&d.kd, &mut d.lx.lock().unwrap(), s, names, r)
            .unwrap()
            .is_none()
    };
    let (s, r) = ("一口さんは先に帰った。", "イモアライサンワサキニカエッタ。");
    assert!(!passes(s, &[], r));
    assert!(passes(s, &[(0, 2)], r));
    // The rest of the sentence is checked as ever, and the name is not read as nothing.
    assert!(!passes(s, &[(0, 2)], "イモアライサンワマエニカエッタ。"));
    assert!(!passes(s, &[(0, 2)], "サンワサキニカエッタ。"));
    // The name is where it is in the sentence, though its digits are checked as kanji.
    let (s, r) = ("２５歳の一口さん。", "ニジュウゴサイノイモアライサン。");
    assert!(!passes(s, &[], r));
    assert!(passes(s, &[(4, 6)], r));
    assert!(!passes(s, &[(4, 6)], "ニジュウゴヒトノイモアライサン。"));
}

#[test]
fn a_marked_name_is_a_piece_where_nothing_else_spells_its_reading() {
    let Some(d) = data() else { return };
    let mut lx = d.lx.lock().unwrap();
    let mut furigana = |s: &str, names: &[(usize, usize)], r: &str| {
        let (_, _, pieces) = lx.cut(s, names, r).unwrap().expect("a cut");
        d.fg.sentence(s, &pieces)
    };
    assert_eq!(
        furigana(
            "一口さんは先に帰った。",
            &[(0, 2)],
            "イモアライサンワサキニカエッタ。"
        ),
        "[一口|いもあらい]さんは[先|さき]に[帰|かえ]った。"
    );
    let (s, r) = ("田中さんは先に帰った。", "タナカサンワサキニカエッタ。");
    assert_eq!(furigana(s, &[(0, 2)], r), furigana(s, &[], r));
}
