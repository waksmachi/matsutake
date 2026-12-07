//! Build checks on a full build from `sources/`. `cargo test` does not run these
//! checks. To run them after a full build, use:
//!
//! cargo test -p ingest --test build_checks -- --ignored
//!
//! Environment variable `CONTENT_DB` gives the path of `content.db`, and `JMDICT` gives the path
//! of `JMdict_e.gz`. The defaults are `out/content.db` and `sources/JMdict_e.gz` in the crate.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use rusqlite::Connection;

fn path(variable: &str, default: &str) -> PathBuf {
    std::env::var_os(variable)
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join(default))
}

fn content_db() -> Connection {
    let db = path("CONTENT_DB", "out/content.db");
    assert!(
        db.exists(),
        "{} does not exist; run a full build first",
        db.display()
    );
    Connection::open(db).unwrap()
}

fn pairs(conn: &Connection, sql: &str) -> Vec<(char, char)> {
    conn.prepare(sql)
        .unwrap()
        .query_map([], |row| Ok((row.get::<_, u32>(0)?, row.get::<_, u32>(1)?)))
        .unwrap()
        .map(|r| {
            let (a, b) = r.unwrap();
            (char::from_u32(a).unwrap(), char::from_u32(b).unwrap())
        })
        .collect()
}

#[test]
#[ignore]
fn foreign_keys_hold() {
    let conn = content_db();
    let violations: usize = conn
        .prepare("PRAGMA foreign_key_check")
        .unwrap()
        .query_map([], |_| Ok(()))
        .unwrap()
        .count();
    assert_eq!(violations, 0);
}

#[test]
#[ignore]
fn golden_component_edges_exist() {
    let conn = content_db();
    let edges: HashSet<(char, char)> = pairs(
        &conn,
        "SELECT character_id, component_id FROM character_component",
    )
    .into_iter()
    .collect();
    let golden =
        fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden_edges.tsv"))
            .unwrap();
    let missing: Vec<&str> = golden
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter(|line| {
            let mut fields = line.split('\t').map(|f| f.chars().next().unwrap());
            !edges.contains(&(fields.next().unwrap(), fields.next().unwrap()))
        })
        .collect();
    assert!(
        missing.is_empty(),
        "missing character_component rows: {missing:?}"
    );
}

/// Body of `JMdict_e.gz`: the decompressed text after the DTD, whose comments name the
/// elements too. The checks count the elements without the parser of the ingest crate.
fn jmdict_xml() -> String {
    let mut xml = String::new();
    flate2::read::MultiGzDecoder::new(
        fs::File::open(path("JMDICT", "sources/JMdict_e.gz")).unwrap(),
    )
    .read_to_string(&mut xml)
    .unwrap();
    let body = xml.find("]>").map_or(0, |i| i + 2);
    xml.split_off(body)
}

fn count(conn: &Connection, sql: &str) -> usize {
    conn.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap() as usize
}

#[test]
#[ignore]
fn one_word_for_each_jmdict_entry() {
    let entries = jmdict_xml().matches("<entry>").count();
    assert_eq!(count(&content_db(), "SELECT count(*) FROM word"), entries);
}

#[test]
#[ignore]
fn components_make_no_cycle() {
    let edges = pairs(
        &content_db(),
        "SELECT character_id, component_id FROM character_component",
    );
    let mut components: HashMap<char, Vec<char>> = HashMap::new();
    for &(c, d) in &edges {
        components.entry(c).or_default().push(d);
    }
    // A depth-first search. A character on the current path that occurs again closes a cycle.
    #[derive(Clone, Copy, PartialEq)]
    enum State {
        OnPath,
        Done,
    }
    let mut state: HashMap<char, State> = HashMap::new();
    for &start in components.keys() {
        if state.contains_key(&start) {
            continue;
        }
        let mut stack = vec![(start, 0usize)];
        state.insert(start, State::OnPath);
        while let Some(&mut (c, ref mut next)) = stack.last_mut() {
            let children = components.get(&c).map_or(&[][..], Vec::as_slice);
            if let Some(&d) = children.get(*next) {
                *next += 1;
                match state.get(&d) {
                    Some(State::OnPath) => {
                        let path: String = stack.iter().map(|&(c, _)| c).collect();
                        panic!("cycle: {path}{d}");
                    }
                    Some(State::Done) => {}
                    None => {
                        state.insert(d, State::OnPath);
                        stack.push((d, 0));
                    }
                }
            } else {
                state.insert(c, State::Done);
                stack.pop();
            }
        }
    }
}

#[test]
#[ignore]
fn expected_mutants_exist() {
    let rows: HashSet<(char, char)> = pairs(&content_db(), "SELECT mutant_id, base_id FROM mutant")
        .into_iter()
        .collect();
    for row in [
        ('亻', '人'),
        ('氵', '水'),
        ('忄', '心'),
        ('⺗', '心'),
        ('⻞', '食'),
        ('艹', '艸'),
    ] {
        assert!(
            rows.contains(&row),
            "mutant does not hold {} → {}",
            row.0,
            row.1
        );
    }
}

#[test]
#[ignore]
fn one_row_for_each_jmdict_element() {
    let xml = jmdict_xml();
    let elements = |names: &[&str]| names.iter().map(|n| xml.matches(n).count()).sum::<usize>();
    let conn = content_db();
    for (table, names) in [
        ("written_form", &["<k_ele>"][..]),
        ("reading", &["<r_ele>"]),
        ("sense", &["<sense>", "<sense/>"]),
        ("gloss", &["<gloss>", "<gloss "]),
    ] {
        assert_eq!(
            count(&conn, &format!("SELECT count(*) FROM {table}")),
            elements(names),
            "{table}"
        );
    }
}

#[test]
#[ignore]
fn each_word_has_a_reading_and_a_sense() {
    let conn = content_db();
    for table in ["reading", "sense"] {
        let missing = count(
            &conn,
            &format!("SELECT count(*) FROM word WHERE id NOT IN (SELECT word_id FROM {table})"),
        );
        assert_eq!(missing, 0, "words with no {table} row");
    }
}

#[test]
#[ignore]
fn sources_have_versions() {
    let conn = content_db();
    let sources: HashMap<String, Option<String>> = conn
        .prepare("SELECT name, version FROM source")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    for name in [
        "JMdict",
        "KanjiVG",
        "Kanji alive",
        "KANJIDIC2",
        "JmdictFurigana",
        "Kanjium",
        "Jiten",
        "Tatoeba",
    ] {
        assert!(sources.contains_key(name), "no source row for {name}");
    }
    for name in [
        "JMdict",
        "KanjiVG",
        "KANJIDIC2",
        "JmdictFurigana",
        "Kanjium",
        "Jiten",
        "Tatoeba",
    ] {
        assert!(
            sources[name].is_some(),
            "the source row of {name} has no version"
        );
    }
}

fn strings(conn: &Connection, sql: &str, character: char) -> Vec<String> {
    conn.prepare(sql)
        .unwrap()
        .query_map([character as u32], |r| r.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

fn meanings(conn: &Connection, character: char) -> Vec<String> {
    strings(
        conn,
        "SELECT text FROM character_meaning WHERE character_id = ?1 ORDER BY position",
        character,
    )
}

/// Readings of `character`, each as its type, a space, and its text.
fn readings(conn: &Connection, character: char) -> Vec<String> {
    strings(
        conn,
        "SELECT type || ' ' || text FROM character_reading WHERE character_id = ?1 ORDER BY position",
        character,
    )
}

#[test]
#[ignore]
fn golden_character_details_exist() {
    let conn = content_db();
    assert_eq!(meanings(&conn, '語'), ["word", "speech", "language"]);
    assert_eq!(
        readings(&conn, '語'),
        ["on ゴ", "kun かた.る", "kun かた.らう"]
    );
}

#[test]
#[ignore]
fn kanji_have_their_strokes() {
    let conn = content_db();
    let paths = strings(
        &conn,
        "SELECT path FROM character_stroke WHERE character_id = ?1 ORDER BY position",
        '語',
    );
    assert_eq!(paths.len(), 14);
    for path in &paths {
        jpdag::stroke::parse_path(path).unwrap();
    }
    let components = strings(
        &conn,
        "SELECT char(component_id) FROM character_stroke WHERE character_id = ?1 ORDER BY position",
        '語',
    );
    assert_eq!(components[..7], ["言"; 7]);
    assert_eq!(components[7..], ["吾"; 7]);
    let ranked_with_strokes = count(
        &conn,
        "SELECT count(*) FROM character_frequency f WHERE EXISTS (
           SELECT 1 FROM character_stroke s WHERE s.character_id = f.character_id)",
    );
    assert!(ranked_with_strokes >= 3000, "{ranked_with_strokes}");
}

#[test]
#[ignore]
fn kanji_have_their_nanori_apart() {
    let conn = content_db();
    let nanori = strings(
        &conn,
        "SELECT text FROM character_nanori WHERE character_id = ?1 ORDER BY position",
        '信',
    );
    assert!(nanori.contains(&"のぶ".to_owned()), "{nanori:?}");
    // A nanori is not a reading of the kanji page.
    assert!(!readings(&conn, '信').iter().any(|r| r.ends_with(" のぶ")));
}

#[test]
#[ignore]
fn mutants_keep_their_radical_meanings() {
    let conn = content_db();
    assert!(meanings(&conn, '氵').contains(&"water".to_owned()));
    // ⻞ has no KANJIDIC2 entry.
    assert!(meanings(&conn, '⻞').is_empty());
    assert!(readings(&conn, '⻞').is_empty());
}

#[test]
#[ignore]
fn readings_have_word_counts() {
    let conn = content_db();
    let word_count = |character: char, text: &str| -> i64 {
        conn.query_row(
            "SELECT word_count FROM character_reading WHERE character_id = ?1 AND text = ?2",
            rusqlite::params![character as u32, text],
            |r| r.get(0),
        )
        .unwrap()
    };
    // 語 is ゴ in most of its words, and かた.る in a few.
    assert!(word_count('語', "ゴ") > word_count('語', "かた.る"));
    assert!(word_count('語', "かた.る") > 0);
    // 学 is がっ in 学校, and 1 count covers both forms of the reading.
    assert!(word_count('学', "ガク") >= 100);
}

#[test]
#[ignore]
fn readings_have_accents() {
    let conn = content_db();
    // The accents of the reading `reading` of the word whose first written form is `form`, each
    // as its downstep and its pos tags.
    let accents = |form: &str, reading: &str| -> Vec<String> {
        conn.prepare(
            "SELECT a.downstep || coalesce(' ' || (
               SELECT group_concat(t.name, ' ') FROM accent_tag x JOIN tag t ON t.id = x.tag_id
               WHERE x.accent_id = a.id), '')
             FROM written_form f JOIN reading r ON r.word_id = f.word_id
             JOIN accent a ON a.reading_id = r.id
             WHERE f.position = 1 AND f.text = ?1 AND r.text = ?2
             ORDER BY a.position",
        )
        .unwrap()
        .query_map([form, reading], |r| r.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
    };
    // 3 words of はし, each with its own accent.
    assert_eq!(accents("橋", "はし"), ["2"]);
    assert_eq!(accents("箸", "はし"), ["1"]);
    assert_eq!(accents("端", "はし"), ["0"]);
    // トリ has no line of its own, and takes the accent of とり.
    assert_eq!(accents("鳥", "トリ"), accents("鳥", "とり"));
    // An accent has the pos tags of its parts of speech, and 2 parts of speech with the same
    // downstep share 1 accent.
    assert_eq!(accents("一寸", "ちょいと"), ["0 adv", "1 adv int"]);
}

#[test]
#[ignore]
fn kanji_have_frequency_ranks() {
    let conn = content_db();
    let rank = |c: char| -> Option<i64> {
        conn.query_row(
            "SELECT rank FROM character_frequency WHERE character_id = ?1",
            [u32::from(c)],
            |r| r.get(0),
        )
        .ok()
    };
    for c in ['人', '日', '一'] {
        assert!(rank(c).is_some_and(|r| r <= 20), "{c}");
    }
    // 道 is far more common than 径, which is a later form of みち.
    assert!(rank('道').unwrap() < rank('径').unwrap());
    let ranked: i64 = conn
        .query_row("SELECT count(*) FROM character_frequency", [], |r| r.get(0))
        .unwrap();
    assert!(ranked >= 2500, "{ranked} kanji with a rank");
}

#[test]
#[ignore]
fn words_have_frequency_ranks() {
    let conn = content_db();
    let rank = |sql: &str, params: &[&str]| -> Option<i64> {
        conn.query_row(sql, rusqlite::params_from_iter(params), |r| r.get(0))
            .ok()
    };
    // The rank of a reading written in kana, of the word in kana alone with that reading.
    let kana = |text: &str| {
        rank(
            "SELECT rf.rank FROM reading r JOIN reading_frequency rf ON rf.reading_id = r.id
             WHERE r.text = ?1 AND NOT EXISTS (
               SELECT 1 FROM written_form f WHERE f.word_id = r.word_id)
             ORDER BY rf.rank LIMIT 1",
            &[text],
        )
    };
    // The rank of a written form, of the word whose first reading is `reading`.
    let form = |text: &str, reading: &str| {
        rank(
            "SELECT ff.rank FROM written_form f
             JOIN written_form_frequency ff ON ff.written_form_id = f.id
             JOIN reading r ON r.word_id = f.word_id AND r.position = 1
             WHERE f.text = ?1 AND r.text = ?2",
            &[text, reading],
        )
    };
    // The particles are among the most frequent words, though は and が each have 2 words in
    // kana alone.
    for particle in ["は", "が", "を", "に"] {
        assert!(kana(particle).is_some_and(|r| r <= 10), "{particle}");
    }
    // 方 is ほう more often than かた.
    assert!(form("方", "ほう") < form("方", "かた"));
    // ちょっと is written in kana far more often than as 一寸.
    let in_kana = rank(
        "SELECT rf.rank FROM written_form f JOIN reading r ON r.word_id = f.word_id
         JOIN reading_frequency rf ON rf.reading_id = r.id
         WHERE f.text = '一寸' AND r.text = 'ちょっと'",
        &[],
    );
    assert!(in_kana.is_some_and(|r| r <= 100));
    assert!(form("一寸", "ちょっと") > in_kana);
}

#[test]
#[ignore]
fn cards_have_ranks_by_their_readings() {
    let conn = content_db();
    let rank = |spelling: &str, reading: &str| -> Option<i64> {
        conn.query_row(
            "SELECT min(rank) FROM card_frequency WHERE spelling = ?1 AND reading = ?2",
            [spelling, reading],
            |r| r.get(0),
        )
        .unwrap()
    };
    // Tatoeba's checked furigana read 日本 as にほん more than as にっぽん, and 一人 as ひとり, never
    // as いちにん. The usual reading keeps a rank near the rank of its form.
    let nihon = rank("日本", "にほん").unwrap();
    assert!(nihon <= 1000, "{nihon}");
    assert!(rank("日本", "にっぽん").unwrap() > 2 * nihon);
    let hitori = rank("一人", "ひとり").unwrap();
    assert!(hitori <= 1000, "{hitori}");
    assert!(rank("一人", "いちにん").unwrap() > 50 * hitori);
    // Written text reads 言う as いう, though speech says ゆう.
    assert!(rank("言う", "いう").unwrap() < rank("言う", "ゆう").unwrap());
    // With no counts, the first reading of JMdict takes most of the frequency: 一度 is いちど.
    let ichido = rank("一度", "いちど").unwrap();
    assert!(rank("一度", "ひとたび").unwrap() > 10 * ichido);
    // A kana spelling has its own card: 綺麗 is mostly written きれい.
    assert!(rank("きれい", "きれい").unwrap() < rank("綺麗", "きれい").unwrap());
    // Search-only spellings have no cards.
    let search_only: i64 = conn
        .query_row(
            "SELECT count(*) FROM card_frequency c
             JOIN written_form f ON f.word_id = c.word_id AND f.text = c.spelling
             JOIN written_form_tag x ON x.written_form_id = f.id
             JOIN tag t ON t.id = x.tag_id AND t.name = 'sK'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(search_only, 0);
}
