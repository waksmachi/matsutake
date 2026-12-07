//! Builds the tables of `content.db` from JMdict, KanjiVG, `data/mutants.tsv`, KANJIDIC2,
//! JmdictFurigana, Kanjium, Jiten, and Tatoeba.
//! `Docs/ingest-design.md` describes the pipeline.

mod accents;
mod card_frequency;
mod components;
mod db;
mod frequency;
mod furigana;
mod jmdict;
mod kanji_frequency;
mod kanji_links;
mod kanjidic;
mod kanjivg;
mod mutants;
mod source;
mod tatoeba_readings;
mod words;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, Result, bail};
use jpdag::schema::COMMON_RANK;

const USAGE: &str = "usage: ingest --jmdict JMdict_e.gz --kanjivg kanjivg-YYYYMMDD.xml.gz \
--kanjidic kanjidic2.xml.gz --furigana JmdictFurigana-YYYY-MM-DD.txt \
--accents kanjium-accents-COMMIT.txt --frequency jiten-drama.zip \
--tatoeba sources/tatoeba-YYYY-MM-DD --out DIR";

const JMDICT_ATTRIBUTION: &str = "This app uses the JMdict dictionary file. The file is the \
property of the Electronic Dictionary Research and Development Group, and is used in conformance \
with the licence of the Group. https://www.edrdg.org/edrdg/licence.html";

const KANJIVG_ATTRIBUTION: &str = "This app uses the character data of KanjiVG, copyright (C) \
2009-2013 Ulrich Apel, under the Creative Commons Attribution-Share Alike 3.0 licence. \
https://kanjivg.tagaini.net";

const KANJI_ALIVE_ATTRIBUTION: &str = "This app uses mutant data from Kanji alive, under the \
Creative Commons Attribution 4.0 licence. https://kanjialive.com";

const KANJIDIC_ATTRIBUTION: &str = "This app uses the KANJIDIC2 dictionary file. The file is the \
property of the Electronic Dictionary Research and Development Group, and is used in conformance \
with the licence of the Group. https://www.edrdg.org/edrdg/licence.html";

const FURIGANA_ATTRIBUTION: &str = "This app uses JmdictFurigana by Doublevil, under the \
Creative Commons Attribution-ShareAlike licence of JMdict. \
https://github.com/Doublevil/JmdictFurigana";

const KANJIUM_ATTRIBUTION: &str = "The pitch accent notation, verb particle data, phonetics, \
homonyms and other additions or modifications to EDICT, KANJIDIC or KRADFILE were provided by \
Uros O. through his free database, Kanjium, under the Creative Commons Attribution-ShareAlike 4.0 \
licence. https://github.com/mifunetoshiro/kanjium";

const JITEN_ATTRIBUTION: &str = "This app uses the word frequency list of dramas of Jiten, under \
the Creative Commons Attribution-ShareAlike 4.0 licence. https://jiten.moe";

const TATOEBA_ATTRIBUTION: &str = "This app ranks the kanji by their counts in the Japanese \
sentences of Tatoeba, and the readings of words by their furigana, under the Creative Commons \
Attribution 2.0 France licence. https://tatoeba.org";

struct Args {
    jmdict: PathBuf,
    kanjivg: PathBuf,
    kanjidic: PathBuf,
    furigana: PathBuf,
    accents: PathBuf,
    frequency: PathBuf,
    tatoeba: PathBuf,
    out: PathBuf,
}

fn parse_args() -> Result<Args> {
    let mut args = std::env::args_os().skip(1);
    let (mut jmdict, mut kanjivg, mut kanjidic, mut furigana, mut accents, mut frequency) =
        (None, None, None, None, None, None);
    let (mut tatoeba, mut out) = (None, None);
    while let Some(flag) = args.next() {
        let slot = match flag.to_str() {
            Some("--jmdict") => &mut jmdict,
            Some("--kanjivg") => &mut kanjivg,
            Some("--kanjidic") => &mut kanjidic,
            Some("--furigana") => &mut furigana,
            Some("--accents") => &mut accents,
            Some("--frequency") => &mut frequency,
            Some("--tatoeba") => &mut tatoeba,
            Some("--out") => &mut out,
            _ => bail!("unknown argument {flag:?}\n{USAGE}"),
        };
        *slot = Some(PathBuf::from(
            args.next()
                .with_context(|| format!("{flag:?} needs a value"))?,
        ));
    }
    let need = |path: Option<PathBuf>, flag: &str| {
        path.with_context(|| format!("{flag} is missing\n{USAGE}"))
    };
    Ok(Args {
        jmdict: need(jmdict, "--jmdict")?,
        kanjivg: need(kanjivg, "--kanjivg")?,
        kanjidic: need(kanjidic, "--kanjidic")?,
        furigana: need(furigana, "--furigana")?,
        accents: need(accents, "--accents")?,
        frequency: need(frequency, "--frequency")?,
        tatoeba: need(tatoeba, "--tatoeba")?,
        out: need(out, "--out")?,
    })
}

/// Data of the build report, in addition to the rows.
struct Findings {
    set: components::CharacterSet,
    kvg_unresolved: Vec<kanjivg::UnresolvedGroup>,
    kvg_misnumbered: Vec<kanjivg::MisnumberedStroke>,
    not_kanjivg_components: Vec<char>,
    /// Kanji of the written forms.
    form_kanji: BTreeSet<char>,
    kanjidic: kanjidic::Kanjidic,
    furigana: furigana::Furigana,
    accents: accents::Accents,
    frequency: frequency::Frequency,
    kanji_frequency: kanji_frequency::KanjiFrequency,
    card_frequency: card_frequency::CardFrequency,
    tatoeba_readings: tatoeba_readings::TatoebaReadings,
}

fn run(args: &Args) -> Result<String> {
    // Stage 1.
    let jmdict = jmdict::parse(source::open_path(&args.jmdict)?)?;

    // Stage 2.
    let mut entries = words::build(&jmdict);
    let kanji_links = kanji_links::link(&entries.written_forms);

    // Stage 3.
    let kvg = kanjivg::parse(source::open_path(&args.kanjivg)?)?;

    // Stage 4.
    let stage4 = mutants::read(mutants::MUTANTS)?;
    let kanjivg_components: HashSet<char> = kvg.entries.values().flatten().copied().collect();
    let not_kanjivg_components = mutants::not_kanjivg_components(&stage4, &kanjivg_components);

    // Stage 5.
    let set = components::complete(kanji_links.iter().map(|&(_, k)| k), &kvg.entries, &stage4);

    // Stage 6.
    let kanjidic = kanjidic::parse(source::open_path(&args.kanjidic)?, &set.characters)?;

    // Stage 7.
    let mut furigana = furigana::count(
        source::open_path(&args.furigana)?,
        furigana::version_from_path(&args.furigana),
        &entries,
        &kanjidic,
    )?;

    // Stage 8.
    let mut accents = accents::read(
        source::open_path(&args.accents)?,
        accents::version_from_path(&args.accents),
        &mut entries,
        &jmdict.entities,
    )?;

    // Stage 9.
    let mut frequency = frequency::read(&args.frequency, &entries)?;

    // Stage 10.
    let mut kanji_frequency = kanji_frequency::read(&args.tatoeba, &set.characters)?;

    // Stage 11.
    let kana_ranks = frequency.kana_ranks_that_count(&entries);
    let index = tatoeba_readings::index_entries(
        &entries,
        &frequency.form_rows,
        &frequency.reading_rows,
        &kana_ranks,
    );
    let tatoeba_readings = tatoeba_readings::read(&args.tatoeba, &entries, &index)?;
    let mut card_frequency = card_frequency::rank(
        &entries,
        &frequency.form_rows,
        &kana_ranks,
        &tatoeba_readings.counts,
    );

    // Stage 12.
    let word_ranks = card_frequency.word_ranks();
    let is_common = |word_id| word_ranks.get(&word_id).is_some_and(|&r| r <= COMMON_RANK);
    let character_readings = kanjidic
        .reading_rows()
        .into_iter()
        .map(|(id, position, kind, text)| {
            let (count, common) = char::from_u32(id).map_or((0, 0), |c| {
                (
                    furigana.word_count(c, position),
                    furigana.common_word_count(c, position, is_common),
                )
            });
            (id, position, kind, text, count, common)
        })
        .collect();
    let pair = |&(a, b): &(char, char)| (a as u32, b as u32);
    let mut stroked: Vec<char> = kvg
        .strokes
        .keys()
        .filter(|c| set.characters.contains(c))
        .copied()
        .collect();
    stroked.sort();
    let character_strokes = stroked
        .iter()
        .flat_map(|c| {
            (1..).zip(&kvg.strokes[c]).map(|(position, stroke)| {
                let component = stroke.component.map(|d| d as u32);
                (*c as u32, position, stroke.path.clone(), component)
            })
        })
        .collect();
    let rows = db::Rows {
        entries,
        written_form_kanji: kanji_links.iter().map(|&(id, k)| (id, k as u32)).collect(),
        characters: set.characters.iter().map(|&c| c as u32).collect(),
        character_meanings: kanjidic.meaning_rows(),
        character_readings,
        character_nanori: kanjidic.nanori_rows(),
        character_components: set.character_components.iter().map(pair).collect(),
        character_strokes,
        mutants: set.mutants.iter().map(pair).collect(),
        furigana: std::mem::take(&mut furigana.rows),
        accents: std::mem::take(&mut accents.rows),
        accent_tags: std::mem::take(&mut accents.tags),
        written_form_frequencies: std::mem::take(&mut frequency.form_rows),
        reading_frequencies: std::mem::take(&mut frequency.reading_rows),
        character_frequencies: std::mem::take(&mut kanji_frequency.rows),
        card_frequencies: std::mem::take(&mut card_frequency.rows),
        sources: vec![
            db::Source {
                name: "JMdict",
                version: jmdict.version.clone(),
                licence: "CC BY-SA 4.0",
                attribution: JMDICT_ATTRIBUTION,
            },
            db::Source {
                name: "KanjiVG",
                version: kvg.version.clone(),
                licence: "CC BY-SA 3.0",
                attribution: KANJIVG_ATTRIBUTION,
            },
            db::Source {
                name: "Kanji alive",
                version: None,
                licence: "CC BY 4.0",
                attribution: KANJI_ALIVE_ATTRIBUTION,
            },
            db::Source {
                name: "KANJIDIC2",
                version: kanjidic.version.clone(),
                licence: "CC BY-SA 4.0",
                attribution: KANJIDIC_ATTRIBUTION,
            },
            db::Source {
                name: "JmdictFurigana",
                version: furigana.version.clone(),
                licence: "CC BY-SA 4.0",
                attribution: FURIGANA_ATTRIBUTION,
            },
            db::Source {
                name: "Kanjium",
                version: accents.version.clone(),
                licence: "CC BY-SA 4.0",
                attribution: KANJIUM_ATTRIBUTION,
            },
            db::Source {
                name: "Jiten",
                version: frequency.version.clone(),
                licence: "CC BY-SA 4.0",
                attribution: JITEN_ATTRIBUTION,
            },
            db::Source {
                name: "Tatoeba",
                version: kanji_frequency.version.clone(),
                licence: "CC BY 2.0 FR",
                attribution: TATOEBA_ATTRIBUTION,
            },
        ],
    };
    fs::create_dir_all(&args.out)
        .with_context(|| format!("cannot create {}", args.out.display()))?;
    let size = db::write(&args.out, &rows)?;

    let findings = Findings {
        set,
        kvg_unresolved: kvg.unresolved,
        kvg_misnumbered: kvg.misnumbered,
        not_kanjivg_components,
        form_kanji: kanji_links.iter().map(|&(_, k)| k).collect(),
        kanjidic,
        furigana,
        accents,
        frequency,
        kanji_frequency,
        card_frequency,
        tatoeba_readings,
    };
    Ok(report(&rows, &findings, size))
}

fn describe(c: char) -> String {
    format!("{c} U+{:04X}", c as u32)
}

fn report(rows: &db::Rows, findings: &Findings, size: u64) -> String {
    let set = &findings.set;
    let mut r = String::new();
    let _ = writeln!(r, "content.db build report\n");

    let _ = writeln!(r, "Sources");
    for source in &rows.sources {
        let version = match (&source.version, source.name) {
            (Some(version), _) => version.clone(),
            (None, "Kanji alive") => "none (data/mutants.tsv holds its data)".into(),
            (None, "KANJIDIC2") => "none: the file has no <date_of_creation> element".into(),
            (None, "JmdictFurigana") => "none: the file name has no date".into(),
            (None, "Kanjium") => "none: the file name has no commit".into(),
            (None, "Jiten") => "none: the index has no revision".into(),
            (None, "Tatoeba") => "none: the folder name has no date".into(),
            (None, _) => "none: the file has no version comment".into(),
        };
        let _ = writeln!(r, "  {:<20} {version}", source.name);
    }

    let _ = writeln!(r, "\nRows");
    for (table, count) in rows.counts() {
        let _ = writeln!(r, "  {table:<20} {count}");
    }
    let _ = writeln!(r, "\nCharacters with a KanjiVG entry: {}", set.with_entry);
    let _ = writeln!(r, "Uncovered characters: {}", set.uncovered());

    let _ = writeln!(
        r,
        "\nKanji of a word with no KanjiVG entry: {}",
        set.uncovered_form_kanji.len()
    );
    for &c in &set.uncovered_form_kanji {
        let _ = writeln!(r, "  {}", describe(c));
    }
    let _ = writeln!(
        r,
        "\nDirect components with no KanjiVG entry: {}",
        set.uncovered_components.len()
    );
    for &c in &set.uncovered_components {
        let _ = writeln!(r, "  {}", describe(c));
    }

    let mut undeclared: Vec<_> = rows.entries.undeclared_tags().collect();
    undeclared.sort_by(|a, b| (a.category, &a.name).cmp(&(b.category, &b.name)));
    let _ = writeln!(
        r,
        "\nJMdict tags that the DTD does not declare: {}",
        undeclared.len()
    );
    for tag in undeclared {
        let _ = writeln!(r, "  {} {}", tag.category.as_str(), tag.name);
    }
    let skipped = &rows.entries.skipped_restrictions;
    let _ = writeln!(
        r,
        "\nRestrictions that name no form of their entry: {}",
        skipped.len()
    );
    for s in skipped {
        let _ = writeln!(r, "  ent_seq {}: <{}>{}", s.seq, s.element, s.text);
    }

    let _ = writeln!(
        r,
        "\nKanjiVG groups whose kvg:element value does not give exactly 1 code point after normalization: {}",
        findings.kvg_unresolved.len()
    );
    let mut unresolved = findings.kvg_unresolved.clone();
    unresolved.sort_by(|a, b| (a.kanji, &a.element).cmp(&(b.kanji, &b.element)));
    for group in &unresolved {
        let _ = writeln!(r, "  {}: {}", describe(group.kanji), group.element);
    }

    report_strokes(&mut r, findings, rows);

    let _ = writeln!(r, "\nmutant rows: {}", set.mutants.len());
    for &(mutant, base) in &set.mutants {
        let _ = writeln!(r, "  {} → {}", describe(mutant), describe(base));
    }
    let _ = writeln!(
        r,
        "\nMutants in data/mutants.tsv that are not a KanjiVG component: {}",
        findings.not_kanjivg_components.len()
    );
    for &c in &findings.not_kanjivg_components {
        let _ = writeln!(r, "  {}", describe(c));
    }

    report_kanjidic(&mut r, findings);
    report_furigana(&mut r, &findings.furigana);
    report_accents(&mut r, &findings.accents, &rows.accents);
    report_frequency(&mut r, &findings.frequency, rows);
    report_kanji_frequency(&mut r, &findings.kanji_frequency, rows);
    report_card_frequency(&mut r, findings, rows);

    let _ = writeln!(
        r,
        "\nSize of content.db: {size} bytes ({:.1} MB)",
        size as f64 / 1e6
    );
    r
}

/// Adds the strokes of stage 3 to the report `r`, with the characters whose number of strokes is
/// not the stroke count of KANJIDIC2.
fn report_strokes(r: &mut String, findings: &Findings, rows: &db::Rows) {
    let mut counts: BTreeMap<u32, u32> = BTreeMap::new();
    for &(character_id, ..) in &rows.character_strokes {
        *counts.entry(character_id).or_default() += 1;
    }
    let _ = writeln!(r, "\nCharacters with strokes: {}", counts.len());

    let misnumbered = &findings.kvg_misnumbered;
    let _ = writeln!(
        r,
        "\nKanjiVG strokes whose id does not end with -s and their number: {}",
        misnumbered.len()
    );
    for stroke in misnumbered {
        let id = stroke.id.as_deref().unwrap_or("no id");
        let _ = writeln!(
            r,
            "  {} stroke {}: {id}",
            describe(stroke.kanji),
            stroke.position
        );
    }

    let differ: Vec<(char, u32, u32)> = counts
        .iter()
        .filter_map(|(&id, &count)| {
            let c = char::from_u32(id)?;
            let kanjidic = findings.kanjidic.entries.get(&c)?.stroke_count?;
            (kanjidic != count).then_some((c, count, kanjidic))
        })
        .collect();
    let _ = writeln!(
        r,
        "\nCharacters whose KanjiVG strokes are not the KANJIDIC2 stroke count: {}",
        differ.len()
    );
    for (c, count, kanjidic) in differ {
        let _ = writeln!(
            r,
            "  {}: {count} strokes, KANJIDIC2 {kanjidic}",
            describe(c)
        );
    }
}

/// Adds the findings of stage 6 to the report `r`.
fn report_kanjidic(r: &mut String, findings: &Findings) {
    let set = &findings.set;
    let entries = &findings.kanjidic.entries;
    let _ = writeln!(r, "\nCharacters with a KANJIDIC2 entry: {}", entries.len());
    let _ = writeln!(
        r,
        "KANJIDIC2 entries that stage 6 ignores: {}",
        findings.kanjidic.ignored
    );

    let mutants: BTreeSet<char> = set.mutants.iter().map(|&(mutant, _)| mutant).collect();
    let no_entry = |c: &&char| !entries.contains_key(c);
    let lists: [(&str, Vec<char>); 3] = [
        (
            "Kanji of a word",
            findings
                .form_kanji
                .iter()
                .filter(no_entry)
                .copied()
                .collect(),
        ),
        (
            "Mutants",
            mutants
                .iter()
                .filter(|c| !findings.form_kanji.contains(c))
                .filter(no_entry)
                .copied()
                .collect(),
        ),
        (
            "Other components",
            set.characters
                .iter()
                .filter(|c| !findings.form_kanji.contains(c) && !mutants.contains(c))
                .filter(no_entry)
                .copied()
                .collect(),
        ),
    ];
    for (title, characters) in lists {
        let _ = writeln!(r, "\n{title} with no KANJIDIC2 entry: {}", characters.len());
        for c in characters {
            let _ = writeln!(r, "  {}", describe(c));
        }
    }

    let nanori = entries.values().filter(|e| !e.nanori.is_empty()).count();
    let _ = writeln!(r, "\nCharacters with a name reading (<nanori>): {nanori}");

    let no_meaning: Vec<char> = entries
        .iter()
        .filter(|(_, entry)| entry.meanings.is_empty())
        .map(|(&c, _)| c)
        .collect();
    let _ = writeln!(
        r,
        "\nCharacters with a KANJIDIC2 entry and no English meaning: {}",
        no_meaning.len()
    );
    for c in no_meaning {
        let _ = writeln!(r, "  {}", describe(c));
    }
}

/// Adds the findings of stage 7 to the report `r`.
fn report_furigana(r: &mut String, furigana: &furigana::Furigana) {
    let _ = writeln!(r, "\nJmdictFurigana lines: {}", furigana.lines);
    let _ = writeln!(
        r,
        "JmdictFurigana lines that are not a written form and a reading of 1 word: {}",
        furigana.lines_without_word
    );
    let _ = writeln!(
        r,
        "Furigana of 1 kanji that are none of its KANJIDIC2 readings: {}",
        furigana.parts_without_reading
    );
    let _ = writeln!(
        r,
        "KANJIDIC2 readings that 1 or more words use: {}",
        furigana.readings_in_use()
    );
}

/// Adds the findings of stage 8 to the report `r`.
fn report_accents(r: &mut String, accents: &accents::Accents, rows: &[(u32, u32, u32, u32)]) {
    let _ = writeln!(r, "\nKanjium lines: {}", accents.lines);
    let _ = writeln!(
        r,
        "Kanjium lines that give no reading an accent: {}",
        accents.lines_without_word
    );
    let _ = writeln!(
        r,
        "Accents after the last mora of their reading: {}",
        accents.accents_past_the_end
    );
    let readings: std::collections::HashSet<u32> = rows
        .iter()
        .map(|&(_, reading_id, _, _)| reading_id)
        .collect();
    let _ = writeln!(r, "Readings with an accent: {}", readings.len());
    let _ = writeln!(
        r,
        "Readings that take the accents of another reading of their word: {}",
        accents.shared_readings
    );
}

/// Adds the findings of stage 9 to the report `r`.
fn report_frequency(r: &mut String, frequency: &frequency::Frequency, rows: &db::Rows) {
    let _ = writeln!(r, "\nJiten entries: {}", frequency.entries);
    let _ = writeln!(
        r,
        "Jiten entries that are no written form and reading of a word: {}",
        frequency.entries_without_word
    );
    let _ = writeln!(
        r,
        "Jiten entries of 2 or more words that go to the 1 that JMdict marks as common: {}",
        frequency.ties_broken
    );
    let _ = writeln!(
        r,
        "Jiten entries of 2 or more words that go to no word: {}",
        frequency.ambiguous_entries
    );
    let entries = &rows.entries;
    let form_words: HashMap<u32, u32> = entries
        .written_forms
        .iter()
        .map(|f| (f.id, f.word_id))
        .collect();
    let reading_words: HashMap<u32, u32> =
        entries.readings.iter().map(|r| (r.id, r.word_id)).collect();
    let words: HashSet<u32> = rows
        .written_form_frequencies
        .iter()
        .filter_map(|(id, _)| form_words.get(id))
        .chain(
            rows.reading_frequencies
                .iter()
                .filter_map(|(id, _)| reading_words.get(id)),
        )
        .copied()
        .collect();
    let _ = writeln!(r, "Words with a rank: {}", words.len());
}

/// Adds the findings of stage 10 to the report `r`.
fn report_kanji_frequency(
    r: &mut String,
    frequency: &kanji_frequency::KanjiFrequency,
    rows: &db::Rows,
) {
    let _ = writeln!(r, "\nTatoeba sentences: {}", frequency.sentences);
    let _ = writeln!(r, "Kanji in the sentences: {}", frequency.occurrences);
    let _ = writeln!(r, "Kanji with a rank: {}", rows.character_frequencies.len());
    let _ = writeln!(
        r,
        "Kanji of the sentences that are not in the character set: {}",
        frequency.outside_set.len()
    );
    for &c in &frequency.outside_set {
        let _ = writeln!(r, "  {}", describe(c));
    }
}

/// Adds the findings of stage 11 to the report `r`.
fn report_card_frequency(r: &mut String, findings: &Findings, rows: &db::Rows) {
    let tatoeba = &findings.tatoeba_readings;
    let _ = writeln!(
        r,
        "\nTatoeba sentences of the index with checked furigana: {}",
        tatoeba.sentences
    );
    let _ = writeln!(
        r,
        "Words of those sentences that the furigana give a reading: {}",
        tatoeba.words
    );
    let frequency = &findings.card_frequency;
    let _ = writeln!(r, "Cards with a rank: {}", rows.card_frequencies.len());
    let _ = writeln!(
        r,
        "Written forms with a rank and 2 or more readings: {}",
        frequency.shared_forms
    );
    let _ = writeln!(
        r,
        "Of those, the forms that Tatoeba splits: {}",
        frequency.forms_split_by_tatoeba
    );
}

fn main() -> ExitCode {
    let result = parse_args().and_then(|args| {
        let report = run(&args)?;
        let path = args.out.join("build-report.txt");
        fs::write(&path, &report).with_context(|| format!("cannot write {}", path.display()))?;
        print!("{report}");
        Ok(())
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("ingest: {error:#}");
            ExitCode::FAILURE
        }
    }
}
