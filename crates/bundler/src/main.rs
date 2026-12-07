//! usage: bundler STAGE WORK [options]
//!
//! Stages, in order. Each reads and writes files in the folder WORK, so a stage can run again.
//!
//!   prepare WORK --source tatoeba|text|srt PATH [--min-words N]
//!                          the sentences (WORK/sentences.jsonl), without those of fewer than N
//!                          content words (not particles, auxiliaries, interjections, affixes or
//!                          symbols); for srt, the captions (WORK/captions.jsonl); for tatoeba, the
//!                          lines of its Japanese index too (WORK/index.jsonl)
//!   join    WORK [--min-words N]
//!                          a model makes the captions sentences of written Japanese
//!                          (WORK/sentences.jsonl), without repeats or those of fewer than N
//!                          content words, through the live API
//!   read    WORK [--all] [--live]
//!                          the first model reads each sentence with no reading, or every sentence
//!                          with --all
//!   names   WORK [--live]  a model marks the proper names of each sentence, in the context of the
//!                          lines around it (WORK/names.jsonl)
//!   check   WORK           the dictionary checks each reading, but not of the names of names.jsonl
//!                          (WORK/checks.jsonl)
//!   reread  WORK [--live]  the second model reads the sentences that fail again
//!   cast    WORK           a model says whether each proper name is female, male, a person, or
//!                          other, from its lines (WORK/cast.jsonl), through the live API
//!   translate WORK [--live]
//!                          a model translates each sentence into literal English, with its proper
//!                          names marked and their genders; --live: what the batches left, through
//!                          the live API
//!   link    WORK [--drop-failed]
//!                          the words of each sentence (WORK/links.jsonl), and the homographs to ask
//!                          about; the links of the index of Tatoeba (WORK/index.jsonl) serve for the
//!                          entries that the bundler never links; --drop-failed: leave out the
//!                          sentences whose readings all fail
//!   choose  WORK [--live]  a model chooses the entry of each homograph
//!   build   WORK --id ID --title T --version V --licence L --attribution A [--url U]
//!           [--sentence-url U] [--role core|supplementary]
//!                          the bundle (WORK/bundle.db) and WORK/report.txt
//!   pack    ROOT new FILE... --title T | add FILE... --id ID | remove N --id ID | run --id ID
//!                          a pack of the app under ROOT: makes it, adds and removes subtitle files
//!                          (.srt, .ass, .zip), and does those that are not done, every stage live
//!   data    DIR            downloads the data of imports (SudachiDict) into DIR
//!   jimaku  ENTRY MATCH [--out DIR]
//!                          the subtitle files of a Jimaku entry whose names match MATCH
//!
//! Without --live, the paid stages send prompts through OpenRouter's Batch API, and wait for credit.
//!
//! Options: --env PATH (OPENROUTER_API_KEY and JIMAKU_API_KEY; the .env of the repository),
//! --budget DOLLARS (stop sending batches past this spend), --content, --sudachi
//! (system_full.dic), --index-words (the table built into the bundler), --api
//! URL (another server than OpenRouter, to test with).

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use bundler::adapters::{self, Counts};
use bundler::dictcheck::Dictionary;
use bundler::entries::Entries;
use bundler::furigana::Furigana;
use bundler::llm::{self, Batch, Client, Model};
use bundler::prompts::{self, fill};
use bundler::sentences::{self as S, Sentence};
use bundler::stages::{self, Work};
use bundler::sudachi::Sudachi;
use bundler::words::{Lexicon, LexiconData};
use bundler::{Error, jimaku, join, pack};
use rusqlite::Connection;

const REPO: &str = env!("CARGO_MANIFEST_DIR");

struct Args {
    stage: String,
    work: Work,
    rest: Vec<String>,
    flags: HashMap<String, String>,
}

impl Args {
    fn parse() -> Args {
        let mut it = std::env::args().skip(1);
        let stage = it.next().unwrap_or_default();
        let work = it.next().unwrap_or_default();
        let mut flags = HashMap::new();
        let mut rest = Vec::new();
        let mut args: Vec<String> = it.collect();
        args.reverse();
        while let Some(a) = args.pop() {
            if let Some(name) = a.strip_prefix("--") {
                let boolean = ["all", "live", "drop-failed"].contains(&name);
                let value = if boolean {
                    String::new()
                } else {
                    args.pop().unwrap_or_default()
                };
                if name == "source" {
                    flags.insert("source-path".into(), args.pop().unwrap_or_default());
                }
                flags.insert(name.to_owned(), value);
            } else {
                rest.push(a);
            }
        }
        Args {
            stage,
            work: Work(PathBuf::from(work)),
            rest,
            flags,
        }
    }

    fn get(&self, name: &str) -> Option<&str> {
        self.flags.get(name).map(String::as_str)
    }

    fn has(&self, name: &str) -> bool {
        self.flags.contains_key(name)
    }

    fn path(&self, name: &str, default: &str) -> PathBuf {
        self.get(name)
            .map(PathBuf::from)
            .unwrap_or_else(|| Path::new(REPO).join("../..").join(default))
    }

    fn budget(&self) -> Option<f64> {
        self.get("budget").and_then(|b| b.parse().ok())
    }
}

fn env_value(env: &Path, key: &str) -> Result<String, Error> {
    let text = std::fs::read_to_string(env)?;
    text.lines()
        .find_map(|l| {
            l.strip_prefix(&format!("{key}="))
                .map(|v| v.trim().trim_matches('"').trim_matches('\'').to_owned())
        })
        .filter(|v| !v.is_empty())
        .ok_or_else(|| Error::Data(format!("no {key} in {}", env.display())))
}

/// The dictionaries of the check and the link stages, with a lexicon for each thread.
struct Loaded {
    content: Connection,
    lexicons: Vec<Lexicon>,
}

fn sudachi(a: &Args) -> Result<Sudachi, Error> {
    Sudachi::open(
        &a.path("sudachi", "tools/bundler/sources/system_full.dic"),
        &Path::new(REPO).join("resources/sudachi"),
    )
}

fn load(a: &Args) -> Result<Loaded, Error> {
    let t = Instant::now();
    let content = Connection::open_with_flags(
        a.path("content", "app/assets/content.db"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?;
    let kd = Arc::new(Dictionary::load(&content)?);
    let data = Arc::new(LexiconData::load(&content)?);
    let sd = sudachi(a)?;
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let lexicons = (0..threads)
        .map(|_| Lexicon::new(kd.clone(), sd.fork(), data.clone()))
        .collect();
    println!("dictionaries loaded in {:.0}s", t.elapsed().as_secs_f64());
    Ok(Loaded { content, lexicons })
}

fn print_counts(counts: &Counts) {
    for (k, v) in counts {
        println!("{k:80} {v}");
    }
}

/// The answers of `items` from `model`, live or through batches.
fn ask(
    client: &Client,
    a: &Args,
    folder: &Path,
    model: Model,
    items: &BTreeMap<String, String>,
    live: bool,
) -> Result<BTreeMap<String, String>, Error> {
    if live {
        let got = llm::live(client, folder, model, items, 12, &|_, _| {})?;
        println!(
            "{} of {} answered; cost ${:.4} for the new answers",
            got.answers.len(),
            items.len(),
            got.cost
        );
        Ok(got.answers)
    } else {
        let b = Batch::new(client, folder, model, items, a.budget())?;
        b.run(Duration::from_secs(120))?;
        Ok(b.answers())
    }
}

fn main() {
    if let Err(e) = run() {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), Error> {
    let a = Args::parse();
    let work = &a.work;
    let env = a.path("env", ".env");
    let client = || -> Result<Client, Error> {
        let client = Client::new(&env_value(&env, "OPENROUTER_API_KEY")?);
        Ok(match a.get("api") {
            Some(url) => client.with_api(url),
            None => client,
        })
    };
    if a.stage != "jimaku" {
        std::fs::create_dir_all(&work.0)?;
    }
    match a.stage.as_str() {
        "prepare" => {
            let (kind, src) = (
                a.get("source").unwrap_or(""),
                PathBuf::from(a.get("source-path").unwrap_or("")),
            );
            let mut counts = Counts::new();
            match kind {
                "srt" | "subtitles" => S::write(
                    &work.path("captions.jsonl"),
                    &adapters::subtitles(&src, &mut counts)?,
                )?,
                "tatoeba" | "text" => {
                    let mut rows = if kind == "tatoeba" {
                        adapters::tatoeba(&src, &mut counts)?
                    } else {
                        adapters::text(&src, &mut counts)?
                    };
                    if let Some(n) = a.get("min-words").and_then(|n| n.parse().ok()) {
                        rows = adapters::at_least(rows, n, &mut sudachi(&a)?, &mut counts)?;
                    }
                    S::write(&work.path("sentences.jsonl"), &rows)?;
                    if kind == "tatoeba" {
                        let index = adapters::tatoeba_index(&src, &rows)?;
                        S::write(&work.path("index.jsonl"), &index)?;
                    }
                }
                _ => return Err(Error::Data(format!("unknown source {kind}"))),
            }
            print_counts(&counts);
        }
        "join" => {
            let client = client()?;
            let mut counts = Counts::new();
            let captions: Vec<Sentence> = S::read(&work.path("captions.jsonl"))?;
            let folder = work.path("join-live");
            let rows = join::join(
                &captions,
                &mut |todo| {
                    let got = llm::live(&client, &folder, llm::JOINER, todo, 12, &|_, _| {})?;
                    println!(
                        "{} of {} answered; cost ${:.4} for the new answers",
                        got.answers.len(),
                        todo.len(),
                        got.cost
                    );
                    Ok(got.answers)
                },
                &mut counts,
            )?;
            let mut rows = adapters::unrepeated(rows, &mut counts);
            if let Some(n) = a.get("min-words").and_then(|n| n.parse().ok()) {
                rows = adapters::at_least(rows, n, &mut sudachi(&a)?, &mut counts)?;
            }
            S::write(&work.path("sentences.jsonl"), &rows)?;
            print_counts(&counts);
        }
        "read" | "reread" | "choose" => {
            let (items, model, folder): (BTreeMap<String, String>, Model, &str) =
                match a.stage.as_str() {
                    "read" => (
                        work.sentences()?
                            .iter()
                            .filter(|r| a.has("all") || r.reading.is_none())
                            .map(|r| {
                                (
                                    r.id.to_string(),
                                    fill(prompts::READING, &[("text", &r.text)]),
                                )
                            })
                            .collect(),
                        llm::FIRST,
                        "read-first",
                    ),
                    "reread" => {
                        let rows: HashMap<i64, Sentence> =
                            work.sentences()?.into_iter().map(|r| (r.id, r)).collect();
                        (
                            stages::rejected(work)?
                                .iter()
                                .map(|k| {
                                    (
                                        k.to_string(),
                                        fill(prompts::READING, &[("text", &rows[k].text)]),
                                    )
                                })
                                .collect(),
                            llm::SECOND,
                            "read-second",
                        )
                    }
                    _ => (stages::homograph_prompts(work)?, llm::FIRST, "choose"),
                };
            if items.is_empty() {
                println!("nothing to send");
                return Ok(());
            }
            ask(
                &client()?,
                &a,
                &work.path(folder),
                model,
                &items,
                a.has("live"),
            )?;
        }
        "check" => {
            let mut l = load(&a)?;
            let rows = work.sentences()?;
            println!("{} sentences", rows.len());
            let t = Instant::now();
            let checked = stages::check(work, &mut |todo| {
                println!("{} readings to check", todo.len());
                stages::verdicts_on_threads(&mut l.lexicons, todo)
            })?;
            println!("checked in {:.0}s", t.elapsed().as_secs_f64());
            for (k, v) in &checked.counts {
                println!("{k:20} {v}");
            }
            println!("escalate.jsonl: {} sentences", checked.escalate.len());
        }
        "names" => {
            let client = client()?;
            let rows = work.sentences()?;
            let texts: HashMap<String, &str> = rows
                .iter()
                .map(|r| (r.id.to_string(), r.text.as_str()))
                .collect();
            let items = stages::name_prompts(&rows, 8, 2);
            let live = a.has("live");
            let suffix = if live { "-live" } else { "" };
            let got = ask(
                &client,
                &a,
                &work.path(&format!("names{suffix}")),
                llm::NAMER,
                &items,
                live,
            )?;
            let mut spans: BTreeMap<i64, Option<Vec<_>>> = items
                .keys()
                .map(|k| {
                    (
                        k.parse().unwrap_or(0),
                        got.get(k).and_then(|v| stages::name_spans(texts[k], v)),
                    )
                })
                .collect();
            let again: BTreeMap<String, String> = items
                .iter()
                .filter(|(k, _)| {
                    spans
                        .get(&k.parse().unwrap_or(0))
                        .is_none_or(|s| s.is_none())
                })
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            println!(
                "{} answers missing, cut off or not a copy of the sentence; asking again with a cap of {}",
                again.len(),
                llm::NAMER.cap * 4
            );
            if !again.is_empty() {
                let model = Model {
                    cap: llm::NAMER.cap * 4,
                    ..llm::NAMER
                };
                for (k, v) in ask(
                    &client,
                    &a,
                    &work.path(&format!("names-again{suffix}")),
                    model,
                    &again,
                    live,
                )? {
                    spans.insert(k.parse().unwrap_or(0), stages::name_spans(texts[&k], &v));
                }
            }
            let out: Vec<serde_json::Value> = spans
                .iter()
                .filter_map(|(id, v)| Some(serde_json::json!({"id": id, "names": v.as_ref()?})))
                .collect();
            S::write(&work.path("names.jsonl"), &out)?;
            println!(
                "{} of {} sentences marked, {} with a name",
                out.len(),
                items.len(),
                out.iter()
                    .filter(|x| x["names"].as_array().is_some_and(|n| !n.is_empty()))
                    .count()
            );
        }
        "cast" => {
            let client = client()?;
            let rows = work.sentences()?;
            let by_id: HashMap<i64, &Sentence> = rows.iter().map(|r| (r.id, r)).collect();
            let names: BTreeMap<i64, Vec<_>> = stages::names(work)?
                .into_iter()
                .filter(|(_, n)| !n.is_empty())
                .collect();
            let prompts = stages::cast_prompts(&by_id, &names);
            let items: BTreeMap<String, String> = prompts
                .iter()
                .map(|(n, p)| (stages::cast_key(n), p.clone()))
                .collect();
            let got = ask(
                &client,
                &a,
                &work.path("cast-live"),
                llm::NAMER,
                &items,
                true,
            )?;
            let out: Vec<serde_json::Value> = prompts
                .keys()
                .map(|n| serde_json::json!({"name": n, "gender": stages::cast_gender(got.get(&stages::cast_key(n)).map(String::as_str))}))
                .collect();
            S::write(&work.path("cast.jsonl"), &out)?;
        }
        "translate" => {
            let client = client()?;
            let items = stages::translation_prompts(work)?;
            if a.has("live") {
                // what the batches left, now
                let done = stages::model_translations(work);
                let todo: BTreeMap<String, String> = items
                    .iter()
                    .filter(|(k, _)| !done.contains_key(&k.parse().unwrap_or(0)))
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect();
                let model = Model {
                    cap: llm::TRANSLATOR.cap * if done.is_empty() { 1 } else { 4 },
                    ..llm::TRANSLATOR
                };
                ask(
                    &client,
                    &a,
                    &work.path(stages::TRANSLATION_ROUNDS[3]),
                    model,
                    &todo,
                    true,
                )?;
            } else {
                let mut done: BTreeMap<String, String> = BTreeMap::new();
                for (n, folder) in stages::TRANSLATION_ROUNDS[..3].iter().enumerate() {
                    let todo: BTreeMap<String, String> = items
                        .iter()
                        .filter(|(k, _)| !done.contains_key(*k))
                        .map(|(k, v)| (k.clone(), v.clone()))
                        .collect();
                    if todo.is_empty() {
                        break;
                    }
                    if n > 0 {
                        println!(
                            "{} translations missing or cut off; sending them again with a cap of {}",
                            todo.len(),
                            llm::TRANSLATOR.cap * 4
                        );
                    }
                    let model = Model {
                        cap: llm::TRANSLATOR.cap * if n > 0 { 4 } else { 1 },
                        ..llm::TRANSLATOR
                    };
                    done.extend(ask(&client, &a, &work.path(folder), model, &todo, false)?);
                }
            }
            println!(
                "{} of {} sentences translated",
                stages::model_translations(work).len(),
                items.len()
            );
        }
        "link" => {
            let mut l = load(&a)?;
            let index_words = match a.get("index-words") {
                Some(p) => std::fs::read_to_string(p)?,
                None => bundler::data::INDEX_WORDS.to_owned(),
            };
            let entries = Entries::load(&l.content, &index_words)?;
            let furigana = Furigana::load(&l.content)?;
            let t = Instant::now();
            let report = stages::link_stage(
                work,
                stages::Linker {
                    lexicons: &mut l.lexicons,
                    entries: &entries,
                    furigana: &furigana,
                    content: &l.content,
                },
                !a.has("drop-failed"),
            )?;
            println!("linked in {:.0}s", t.elapsed().as_secs_f64());
            if report.index_added > 0 {
                println!(
                    "index links of the entries the bundler does not link: {} added, {} left out as they cross a word or a name",
                    report.index_added, report.index_left_out
                );
            }
            println!("readings: {:?}", report.sources);
            println!("no cut: {}", report.no_cut);
            println!("homographs: {}", report.homographs);
        }
        "build" => {
            let need = |k: &str| {
                a.get(k)
                    .map(String::from)
                    .ok_or_else(|| Error::Data(format!("build needs --{k}")))
            };
            let info = stages::BundleInfo {
                id: need("id")?,
                title: need("title")?,
                version: need("version")?,
                licence: need("licence")?,
                attribution: need("attribution")?,
                url: a.get("url").map(String::from),
                sentence_url: a.get("sentence-url").map(String::from),
                role: a.get("role").unwrap_or("supplementary").to_owned(),
            };
            print!("{}", stages::build(work, &info)?);
        }
        "data" => {
            let cancel = std::sync::atomic::AtomicBool::new(false);
            bundler::data::ImportData(work.0.clone()).download(&cancel, &|d| {
                if d.done == d.total || d.done % (16 << 20) < (1 << 16) {
                    println!("{}: {} of {} MB", d.file, d.done >> 20, d.total >> 20);
                }
            })?;
        }
        "pack" => {
            let root = &work.0;
            let what = a.rest.first().map(String::as_str).unwrap_or("");
            let id = || {
                a.get("id")
                    .ok_or_else(|| Error::Data("pack needs --id".into()))
            };
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs() as i64);
            let files = || -> Result<Vec<pack::NewFile>, Error> {
                let mut out = Vec::new();
                for p in &a.rest[1..] {
                    let name = Path::new(p)
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned();
                    for (name, text) in jimaku::subtitles(&name, &std::fs::read(p)?)? {
                        out.push(pack::NewFile {
                            name,
                            text,
                            source: None,
                        });
                    }
                }
                Ok(out)
            };
            match what {
                "new" => {
                    let p =
                        pack::create(root, a.get("title").unwrap_or("Show"), None, &files()?, now)?;
                    println!("{}", p.id);
                }
                "add" => {
                    pack::add(root, id()?, &files()?)?;
                }
                "remove" => {
                    let n = a.rest.get(1).and_then(|n| n.parse().ok());
                    pack::remove(
                        root,
                        id()?,
                        n.ok_or_else(|| Error::Data("remove needs N".into()))?,
                    )?;
                }
                "run" => {
                    let paths = pack::Paths {
                        content_db: a.path("content", "app/assets/content.db"),
                        data: bundler::data::ImportData(a.path("data", "tools/bundler/sources")),
                    };
                    let last = std::sync::Mutex::new(None);
                    pack::run(
                        root,
                        id()?,
                        &paths,
                        client()?,
                        Arc::default(),
                        &|p| {
                            let mut l = last.lock().unwrap();
                            if *l != Some(p.stage) || p.done == p.total {
                                let name = p.stage.name();
                                println!("{name}: {} of {}, ${:.4}", p.done, p.total, p.cost);
                                *l = Some(p.stage);
                            }
                        },
                        &|_| {},
                    )?;
                }
                _ => {}
            }
            if what != "new" {
                let (path, n) = pack::build(root, id()?, now)?;
                println!("{}: {n} sentences", path.display());
                for f in pack::get(root, id()?)?.files() {
                    println!(
                        "{:3} {:8} {:?} {}",
                        f.n,
                        f.label.as_deref().unwrap_or(""),
                        f.sentences,
                        f.name
                    );
                }
            }
        }
        "jimaku" => {
            let entry: u64 = work
                .0
                .to_string_lossy()
                .parse()
                .map_err(|_| Error::Data("jimaku needs an entry id".into()))?;
            let matching = a
                .rest
                .first()
                .ok_or_else(|| Error::Data("jimaku needs a pattern of file names".into()))?;
            let out = a.get("out").map(PathBuf::from).unwrap_or_else(|| {
                Path::new(REPO)
                    .join("../../tools/bundler/sources/jimaku")
                    .join(entry.to_string())
            });
            let client = jimaku::Jimaku::new(&env_value(&env, "JIMAKU_API_KEY")?);
            jimaku::fetch(&client, entry, &out, matching)?;
        }
        _ => {
            eprintln!(
                "{}",
                include_str!("main.rs")
                    .lines()
                    .take_while(|l| l.starts_with("//!"))
                    .map(|l| l.trim_start_matches("//!").strip_prefix(' ').unwrap_or(""))
                    .collect::<Vec<_>>()
                    .join("\n")
            );
            std::process::exit(2);
        }
    }
    Ok(())
}
