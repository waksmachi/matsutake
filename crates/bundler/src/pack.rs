//! Content packs that the app makes: a sentence bundle of the subtitle files of a show, which the
//! user can add to and take from.
//!
//! Each file is a unit: its sentences have ids of their own, and each is joined, read, translated and
//! linked by itself, so a file that is added costs only its own sentences, and one that is removed
//! costs nothing. What a file came to is kept when it is removed, so it can come back for nothing.
//! The bundle is the sentences of the files that the pack has, each text once.
//!
//! The stages are those of the command line, each through the live API; the sentences whose readings
//! both models fail are left out, as no one reviews them by hand. Every answer is kept as it comes,
//! so a build that stops (cancelled, a failed request, a crash) goes on where it stopped.
//!
//! The folder of a pack:
//!   pack.json           what the pack is, and its files
//!   files/N.txt         the text of the file N, as it came
//!   captions/N.jsonl    its captions
//!   joined/N.jsonl      its sentences, once they are joined: they do not change after that
//!   finished/N.jsonl    its sentences as a bundle has them, once they are done
//!   work/               the work folder of the files that are not done ([`crate::stages`]), and
//!                       the answers of the models
//!   cost.log            what each response of a model cost, in dollars
//!   bundle.db           the bundle, as it was last built
//!   posters/N           the cover on AniList of the show N of its files ([`fetch_posters`])

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::adapters::{self, Counts};
use crate::data::ImportData;
use crate::dictcheck::Dictionary;
use crate::entries::Entries;
use crate::furigana::Furigana;
use crate::llm::{self, Client, Model};
use crate::prompts::{self, fill};
use crate::sentences::{self as S, Sentence};
use crate::stages::{self, BundleInfo, Finished, Work};
use crate::sudachi::Sudachi;
use crate::words::{Lexicon, LexiconData};
use crate::{Error, join};

/// The least content words of a sentence: a word alone (はい, 何？) teaches nothing.
pub const MIN_WORDS: usize = 2;
/// What a caption costs, about: an estimate, not a measurement. a season of 12 episodes (5,578
/// captions) cost $1.43 with its readings ($0.25) through batches, at half the live price.
pub const COST_PER_CAPTION: f64 = 0.000_3;
/// The ids that a file has for its captions.
const IDS: i64 = 100_000;

/// The files that a build reads, besides the folder of the pack.
pub struct Paths {
    pub content_db: PathBuf,
    pub data: ImportData,
}

/// Where a subtitle file came from on Jimaku.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    pub entry: u64,
    /// The file of the entry: the subtitle file, or the archive that holds it.
    pub file: String,
    /// The show of the entry on AniList, if it has one.
    pub anilist: Option<u32>,
}

/// A subtitle file to add to a pack.
#[derive(Clone, Debug)]
pub struct NewFile {
    pub name: String,
    pub text: String,
    pub source: Option<Source>,
}

/// A subtitle file of a pack.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct File {
    /// Its number in the pack, which no other file ever has.
    pub n: i64,
    pub name: String,
    /// Its season and episode, from its name.
    pub label: Option<String>,
    pub source: Option<Source>,
    /// The SHA-1 of its text.
    pub hash: String,
    pub captions: usize,
    /// How many sentences it came to, once it is done.
    pub sentences: Option<usize>,
    /// Taken out of the pack, and kept to come back.
    #[serde(default)]
    pub removed: bool,
}

/// A pack, as its folder keeps it (pack.json).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pack {
    pub id: String,
    pub title: String,
    /// The Jimaku entry that its files come from, if they do.
    pub entry: Option<u64>,
    /// The show whose poster the pack shows, of the shows of its files: the first if none.
    pub poster: Option<u32>,
    pub created: i64,
    files: Vec<File>,
}

impl Pack {
    /// The files that the pack has, by season and episode, and then by name.
    pub fn files(&self) -> Vec<&File> {
        let mut files: Vec<&File> = self.files.iter().filter(|f| !f.removed).collect();
        files.sort_by_key(|f| {
            (
                natural(f.label.as_deref().unwrap_or(&f.name)),
                f.name.clone(),
            )
        });
        files
    }

    /// The shows on AniList of its files, each once, in the order of the files.
    pub fn shows(&self) -> Vec<u32> {
        let mut shows = Vec::new();
        for f in self.files() {
            if let Some(show) = f.source.as_ref().and_then(|s| s.anilist)
                && !shows.contains(&show)
            {
                shows.push(show);
            }
        }
        shows
    }

    /// The files that are not done.
    pub fn pending(&self) -> Vec<&File> {
        let files = self.files().into_iter();
        files.filter(|f| f.sentences.is_none()).collect()
    }
}

/// A text as its runs of digits and of other characters, so that 2 comes before 10.
fn natural(s: &str) -> Vec<(u64, String)> {
    let mut out: Vec<(u64, String)> = Vec::new();
    let mut digits = false;
    for c in s.chars() {
        if c.is_ascii_digit() != digits || out.is_empty() {
            digits = c.is_ascii_digit();
            out.push((0, String::new()));
        }
        let last = out.last_mut().expect("a run was pushed");
        match c.to_digit(10) {
            Some(d) if digits => last.0 = last.0.saturating_mul(10).saturating_add(d as u64),
            _ => last.1.push(c),
        }
    }
    out
}

/// What a subtitle file holds.
#[derive(Clone, Debug, PartialEq)]
pub struct Inspected {
    pub label: Option<String>,
    pub captions: usize,
    /// What it should cost to add, in dollars, about.
    pub estimate: f64,
    pub hash: String,
}

pub fn hash(text: &str) -> String {
    sha1_smol::Sha1::from(text.as_bytes()).digest().to_string()
}

pub fn inspect(name: &str, text: &str) -> Inspected {
    let captions = adapters::subtitle_text(text, 0, &mut Counts::new()).len();
    Inspected {
        label: adapters::episode_label(name),
        captions,
        estimate: captions as f64 * COST_PER_CAPTION,
        hash: hash(text),
    }
}

/// A stage of a build, in order. The app has its own names for them, as UI copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Joining,
    FindingNames,
    IdentifyingNames,
    Reading,
    CheckingReadings,
    ReadingAgain,
    Translating,
    FindingWords,
    ChoosingWords,
    Done,
}

impl Stage {
    /// Its name on the command line.
    pub fn name(self) -> &'static str {
        match self {
            Stage::Joining => "Joining captions into sentences",
            Stage::FindingNames => "Finding names",
            Stage::IdentifyingNames => "Identifying names",
            Stage::Reading => "Reading sentences",
            Stage::CheckingReadings => "Checking readings",
            Stage::ReadingAgain => "Reading hard sentences again",
            Stage::Translating => "Translating",
            Stage::FindingWords => "Finding words",
            Stage::ChoosingWords => "Choosing between words spelled alike",
            Stage::Done => "Done",
        }
    }
}

/// The stage that a build is at, and how far it has come.
#[derive(Clone, Debug, PartialEq)]
pub struct Progress {
    pub stage: Stage,
    pub done: u32,
    pub total: u32,
    /// What the pack has cost so far, in dollars.
    pub cost: f64,
}

/// A change of pack.json at a time: a build and the user can change a pack at once.
static CHANGE: Mutex<()> = Mutex::new(());

fn folder(root: &Path, id: &str) -> Result<PathBuf, Error> {
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '-';
    if id.is_empty() || !id.chars().all(plain) {
        return Err(Error::NoPack(id.into()));
    }
    Ok(root.join(id))
}

fn read(dir: &Path) -> Result<Pack, Error> {
    Ok(serde_json::from_str(&std::fs::read_to_string(
        dir.join("pack.json"),
    )?)?)
}

fn write(dir: &Path, pack: &Pack) -> Result<(), Error> {
    let tmp = dir.join("pack.json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(pack)?)?;
    std::fs::rename(tmp, dir.join("pack.json"))?;
    Ok(())
}

fn change(
    root: &Path,
    id: &str,
    f: impl FnOnce(&Path, &mut Pack) -> Result<(), Error>,
) -> Result<Pack, Error> {
    let _lock = CHANGE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = folder(root, id)?;
    let mut pack = read(&dir)?;
    f(&dir, &mut pack)?;
    write(&dir, &pack)?;
    Ok(pack)
}

/// The pack `id` under `root`.
pub fn get(root: &Path, id: &str) -> Result<Pack, Error> {
    read(&folder(root, id)?)
}

/// The packs under `root`, the oldest first.
pub fn list(root: &Path) -> Vec<Pack> {
    let mut out: Vec<Pack> = std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .filter_map(|e| read(&e.ok()?.path()).ok())
        .collect();
    out.sort_by(|a, b| (a.created, &a.id).cmp(&(b.created, &b.id)));
    out
}

/// What the pack has cost so far, in dollars.
pub fn cost(root: &Path, id: &str) -> f64 {
    let Ok(dir) = folder(root, id) else {
        return 0.0;
    };
    std::fs::read_to_string(dir.join("cost.log"))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.parse::<f64>().ok())
        .fold(0.0, |a, b| a + b)
}

/// Makes a pack of the files, which are not built yet.
pub fn create(
    root: &Path,
    title: &str,
    entry: Option<u64>,
    files: &[NewFile],
    now: i64,
) -> Result<Pack, Error> {
    let mut n = 0;
    let id = loop {
        let id = if n == 0 {
            format!("pack-{now}")
        } else {
            format!("pack-{now}-{n}")
        };
        if !root.join(&id).exists() {
            break id;
        }
        n += 1;
    };
    let dir = root.join(&id);
    std::fs::create_dir_all(&dir)?;
    let pack = Pack {
        id: id.clone(),
        title: title.to_owned(),
        entry,
        poster: None,
        created: now,
        files: Vec::new(),
    };
    let made = write(&dir, &pack).and_then(|()| add(root, &id, files));
    if made.is_err() {
        let _ = std::fs::remove_dir_all(&dir);
    }
    made
}

/// The posters of the pack that are in its folder, as (show, path), in the order of its shows.
pub fn posters(root: &Path, pack: &Pack) -> Vec<(u32, PathBuf)> {
    let Ok(dir) = folder(root, &pack.id) else {
        return Vec::new();
    };
    pack.shows()
        .into_iter()
        .map(|show| (show, dir.join(format!("posters/{show}"))))
        .filter(|(_, path)| path.exists())
        .collect()
}

/// Downloads the cover on AniList of each show of the pack's files that it has no poster of.
pub fn fetch_posters(root: &Path, id: &str) -> Result<Pack, Error> {
    let dir = folder(root, id)?;
    let pack = read(&dir)?;
    std::fs::create_dir_all(dir.join("posters"))?;
    for show in pack.shows() {
        let path = dir.join(format!("posters/{show}"));
        if path.exists() {
            continue;
        }
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, crate::anilist::cover(show)?)?;
        std::fs::rename(tmp, &path)?;
    }
    Ok(pack)
}

/// Makes the pack show the poster of `show`, one of the shows of its files.
pub fn choose_poster(root: &Path, id: &str, show: u32) -> Result<Pack, Error> {
    change(root, id, |_, pack| {
        if !pack.shows().contains(&show) {
            return Err(Error::NoShow(show));
        }
        pack.poster = Some(show);
        Ok(())
    })
}

/// Adds the files to the pack. A file that the pack has is left alone, and one that was removed
/// comes back as it was. A file with no Japanese captions gives an error, and nothing is added.
pub fn add(root: &Path, id: &str, files: &[NewFile]) -> Result<Pack, Error> {
    change(root, id, |dir, pack| {
        for sub in ["files", "captions"] {
            std::fs::create_dir_all(dir.join(sub))?;
        }
        for f in files {
            let h = hash(&f.text);
            if let Some(old) = pack.files.iter_mut().find(|o| o.hash == h) {
                old.removed = false;
                continue;
            }
            let n = pack.files.iter().map(|o| o.n).max().unwrap_or(0) + 1;
            let mut rows = adapters::subtitle_text(&f.text, n, &mut Counts::new());
            if rows.is_empty() {
                return Err(Error::NoJapanese(f.name.clone()));
            }
            if rows.len() as i64 >= IDS {
                return Err(Error::TooManyCaptions(f.name.clone()));
            }
            for (i, r) in rows.iter_mut().enumerate() {
                r.id = n * IDS + i as i64;
            }
            std::fs::write(dir.join(format!("files/{n}.txt")), &f.text)?;
            S::write(&dir.join(format!("captions/{n}.jsonl")), &rows)?;
            pack.files.push(File {
                n,
                name: f.name.clone(),
                label: adapters::episode_label(&f.name),
                source: f.source.clone(),
                hash: h,
                captions: rows.len(),
                sentences: None,
                removed: false,
            });
        }
        Ok(())
    })
}

/// Takes the file `n` out of the pack. What it came to is kept.
pub fn remove(root: &Path, id: &str, n: i64) -> Result<Pack, Error> {
    change(root, id, |_, pack| {
        for f in pack.files.iter_mut().filter(|f| f.n == n) {
            f.removed = true;
        }
        Ok(())
    })
}

pub fn rename(root: &Path, id: &str, title: &str) -> Result<Pack, Error> {
    change(root, id, |_, pack| {
        pack.title = title.to_owned();
        Ok(())
    })
}

/// Deletes the folder of the pack. Its bundle in the folder of bundles stays.
pub fn delete(root: &Path, id: &str) -> Result<(), Error> {
    let _lock = CHANGE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = folder(root, id)?;
    if dir.join("pack.json").exists() {
        std::fs::remove_dir_all(dir)?;
    }
    Ok(())
}

/// Builds the bundle of the files that are done, and gives its path and how many sentences it has.
/// With no sentence, there is no bundle.
pub fn build(root: &Path, id: &str, now: i64) -> Result<(PathBuf, usize), Error> {
    let dir = folder(root, id)?;
    let pack = read(&dir)?;
    let mut seen = HashSet::new();
    let mut rows: Vec<Finished> = Vec::new();
    for f in pack.files().iter().filter(|f| f.sentences.is_some()) {
        for r in S::read::<Finished>(&dir.join(format!("finished/{}.jsonl", f.n)))? {
            if seen.insert(r.text.clone()) {
                rows.push(r);
            }
        }
    }
    let path = dir.join("bundle.db");
    if rows.is_empty() {
        let _ = std::fs::remove_file(&path);
        return Ok((path, 0));
    }
    let url = pack.entry.map(|e| format!("https://jimaku.cc/entry/{e}"));
    let info = BundleInfo {
        id: pack.id.clone(),
        title: pack.title.clone(),
        version: date_of(now),
        licence: "All rights reserved; for personal study".into(),
        attribution: format!(
            "Japanese subtitles of {}{}. Proper names marked, readings by GPT-6 Luna and GPT-6.1 \
             Sol, checked against JMdict and SudachiDict. Literal English translations by GPT-6 \
             Luna.",
            pack.title,
            url.as_ref()
                .map(|u| format!(", from Jimaku ({u})"))
                .unwrap_or_default()
        ),
        url,
        sentence_url: None,
        role: "supplementary".into(),
    };
    stages::write_bundle(&path, &info, &rows)?;
    Ok((path, rows.len()))
}

/// Puts the bundle of the pack in the folder of bundles, or takes it out if the pack has none, and
/// gives its path. No one may have the bundle open: Windows does not replace an open file.
pub fn install(root: &Path, id: &str, bundles: &Path) -> Result<PathBuf, Error> {
    let from = folder(root, id)?.join("bundle.db");
    let to = bundles.join(format!("{id}.db"));
    if from.exists() {
        std::fs::create_dir_all(bundles)?;
        let tmp = bundles.join(format!("{id}.db.tmp"));
        std::fs::copy(from, &tmp)?;
        std::fs::rename(tmp, &to)?;
    } else if to.exists() {
        std::fs::remove_file(&to)?;
    }
    Ok(to)
}

struct Run<'a> {
    client: Client,
    work: Work,
    spent: Mutex<(f64, std::fs::File)>,
    progress: &'a (dyn Fn(Progress) + Sync),
    /// Hears of what each response of a model cost, in dollars.
    on_spend: &'a (dyn Fn(f64) + Sync),
}

impl Run<'_> {
    fn report(&self, stage: Stage, done: usize, total: usize) {
        let cost = self.spent.lock().unwrap().0;
        (self.progress)(Progress {
            stage,
            done: done as u32,
            total: total as u32,
            cost,
        });
    }

    fn spend(&self, cost: f64) {
        let mut s = self.spent.lock().unwrap();
        s.0 += cost;
        // In 1 write, so that the line stays whole.
        let _ = s.1.write_all(format!("{cost}\n").as_bytes());
        drop(s);
        (self.on_spend)(cost);
    }

    fn check_cancel(&self) -> Result<(), Error> {
        if self.client.cancelled() {
            Err(Error::Cancelled)
        } else {
            Ok(())
        }
    }

    /// The answers of items from the model, kept in the folder of the work folder.
    fn ask(
        &self,
        stage: Stage,
        folder: &str,
        model: Model,
        items: &BTreeMap<String, String>,
    ) -> Result<BTreeMap<String, String>, Error> {
        self.check_cancel()?;
        let path = self.work.path(folder);
        let total = items.len();
        let done = std::sync::atomic::AtomicUsize::new(
            items.keys().filter(|k| llm::answered(&path, k)).count(),
        );
        self.report(stage, done.load(Ordering::Relaxed), total);
        let got = llm::live(&self.client, &path, model, items, 12, &|_, cost| {
            self.spend(cost);
            let d = done.fetch_add(1, Ordering::Relaxed) + 1;
            self.report(stage, d.min(total), total);
        })?;
        self.check_cancel()?;
        Ok(got.answers)
    }
}

/// The run of each pack folder in this process, by what cancels it.
static RUNS: Mutex<BTreeMap<PathBuf, Arc<AtomicBool>>> = Mutex::new(BTreeMap::new());

/// The only run of a pack.
struct Turn {
    dir: PathBuf,
    cancel: Arc<AtomicBool>,
    _lock: std::fs::File,
}

impl Turn {
    /// Waits until no other run of the pack goes on. One of this process is cancelled: it is of an
    /// app that was restarted within its process, which no longer hears of it.
    fn take(dir: &Path, cancel: &Arc<AtomicBool>) -> Result<Turn, Error> {
        let before = RUNS.lock().unwrap().insert(dir.to_owned(), cancel.clone());
        if let Some(before) = before {
            before.store(true, Ordering::Relaxed);
        }
        Ok(Turn {
            dir: dir.to_owned(),
            cancel: cancel.clone(),
            _lock: crate::lock(&dir.join("lock"), cancel)?,
        })
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        let mut runs = RUNS.lock().unwrap();
        if runs
            .get(&self.dir)
            .is_some_and(|run| Arc::ptr_eq(run, &self.cancel))
        {
            runs.remove(&self.dir);
        }
    }
}

/// Does the files of the pack that are not done. Then [`build`] makes its bundle. `on_spend` hears
/// of what each response of a model cost.
pub fn run(
    root: &Path,
    id: &str,
    paths: &Paths,
    client: Client,
    cancel: Arc<AtomicBool>,
    progress: &(dyn Fn(Progress) + Sync),
    on_spend: &(dyn Fn(f64) + Sync),
) -> Result<(), Error> {
    let dir = folder(root, id)?;
    let _turn = Turn::take(&dir, &cancel)?;
    let pack = read(&dir)?;
    let pending: Vec<i64> = pack.pending().iter().map(|f| f.n).collect();
    if pending.is_empty() {
        return Ok(());
    }
    let work = Work(dir.join("work"));
    for d in ["work", "joined", "finished"] {
        std::fs::create_dir_all(dir.join(d))?;
    }
    let log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("cost.log"))?;
    let r = Run {
        client: client.with_cancel(cancel),
        work: work.clone(),
        spent: Mutex::new((cost(root, id), log)),
        progress,
        on_spend,
    };
    let content = Connection::open_with_flags(
        &paths.content_db,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?;
    let sd = Sudachi::open(&paths.data.sudachi(), &paths.data.sudachi_resources()?)?;

    let rows = joined(&r, &dir, &pending, &sd)?;
    S::write(&work.path("sentences.jsonl"), &rows)?;

    // read
    let items: BTreeMap<String, String> = rows
        .iter()
        .map(|x| {
            (
                x.id.to_string(),
                fill(prompts::READING, &[("text", &x.text)]),
            )
        })
        .collect();
    r.ask(Stage::Reading, "read-first", llm::FIRST, &items)?;
    mark_names(&r, &rows)?;

    r.report(Stage::CheckingReadings, 0, 1);
    let kd = Arc::new(Dictionary::load(&content)?);
    let data = Arc::new(LexiconData::load(&content)?);
    let threads = std::thread::available_parallelism()
        .map_or(2, |n| n.get())
        .min(8);
    let mut lexicons: Vec<Lexicon> = (0..threads)
        .map(|_| Lexicon::new(kd.clone(), sd.fork(), data.clone()))
        .collect();
    let mut check = || -> Result<(), Error> {
        stages::check(&work, &mut |todo| {
            stages::verdicts_on_threads(&mut lexicons, todo)
        })?;
        Ok(())
    };
    check()?;

    // reread
    let by_id: HashMap<i64, &Sentence> = rows.iter().map(|x| (x.id, x)).collect();
    let items: BTreeMap<String, String> = stages::rejected(&work)?
        .iter()
        .map(|k| {
            (
                k.to_string(),
                fill(prompts::READING, &[("text", &by_id[k].text)]),
            )
        })
        .collect();
    if !items.is_empty() {
        r.ask(
            Stage::ReadingAgain,
            "read-second",
            llm::SECOND,
            &items,
        )?;
        check()?;
    }

    cast(&r, &by_id)?;

    // translate: once, then what the cap cut off again with a bigger cap
    let items = stages::translation_prompts(&work)?;
    r.ask(Stage::Translating, "translate-live", llm::TRANSLATOR, &items)?;
    let done = stages::model_translations(&work);
    let todo: BTreeMap<String, String> = items
        .into_iter()
        .filter(|(k, _)| !done.contains_key(&k.parse().unwrap_or(0)))
        .collect();
    if !todo.is_empty() {
        let model = Model {
            cap: llm::TRANSLATOR.cap * 4,
            ..llm::TRANSLATOR
        };
        r.ask(Stage::Translating, "translate-again-2", model, &todo)?;
    }

    // link
    r.report(Stage::FindingWords, 0, 1);
    let entries = Entries::load(&content, crate::data::INDEX_WORDS)?;
    let furigana = Furigana::load(&content)?;
    stages::link_stage(
        &work,
        stages::Linker {
            lexicons: &mut lexicons,
            entries: &entries,
            furigana: &furigana,
            content: &content,
        },
        false,
    )?;
    drop(lexicons);

    // choose
    let items = stages::homograph_prompts(&work)?;
    if !items.is_empty() {
        r.ask(
            Stage::ChoosingWords,
            "choose",
            llm::FIRST,
            &items,
        )?;
    }
    r.check_cancel()?;

    let mut by_file: BTreeMap<i64, Vec<Finished>> =
        pending.iter().map(|n| (*n, Vec::new())).collect();
    for f in stages::finish(&work, &mut Counts::new())? {
        by_file.entry(f.id / IDS).or_default().push(f);
    }
    for (n, rows) in &by_file {
        S::write(&dir.join(format!("finished/{n}.jsonl")), rows)?;
    }
    change(root, id, |_, pack| {
        for f in &mut pack.files {
            if let Some(rows) = by_file.get(&f.n) {
                f.sentences = Some(rows.len());
            }
        }
        Ok(())
    })?;
    r.report(Stage::Done, 1, 1);
    Ok(())
}

/// The sentences of the files: those joined before, as they were, and the others joined now.
fn joined(r: &Run, dir: &Path, pending: &[i64], sd: &Sudachi) -> Result<Vec<Sentence>, Error> {
    let path = |n: i64| dir.join(format!("joined/{n}.jsonl"));
    let mut captions = Vec::new();
    for n in pending.iter().filter(|n| !path(**n).exists()) {
        captions.extend(S::read::<Sentence>(
            &dir.join(format!("captions/{n}.jsonl")),
        )?);
    }
    if !captions.is_empty() {
        let windows = join::windows(&captions);
        let done = std::sync::atomic::AtomicUsize::new(0);
        let folder = r.work.path("join-live");
        r.report(Stage::Joining, 0, windows);
        let rows = join::join(
            &captions,
            &mut |todo| {
                r.check_cancel()?;
                let got = llm::live(&r.client, &folder, llm::JOINER, todo, 12, &|_, c| {
                    r.spend(c)
                })?;
                let d = done.fetch_add(todo.len(), Ordering::Relaxed) + todo.len();
                r.report(Stage::Joining, d.min(windows), windows);
                Ok(got.answers)
            },
            &mut Counts::new(),
        )?;
        let mut by_file: BTreeMap<i64, Vec<Sentence>> = BTreeMap::new();
        for row in rows {
            by_file.entry(row.id / IDS).or_default().push(row);
        }
        let mut sd = sd.fork();
        for (n, rows) in by_file {
            let mut c = Counts::new();
            let rows = adapters::unrepeated(rows, &mut c);
            S::write(
                &path(n),
                &adapters::at_least(rows, MIN_WORDS, &mut sd, &mut c)?,
            )?;
        }
    }
    let mut out = Vec::new();
    for n in pending {
        out.extend(S::read_or_empty::<Sentence>(&path(*n))?);
    }
    Ok(out)
}

/// Marks the proper names of each sentence (names.jsonl).
fn mark_names(r: &Run, rows: &[Sentence]) -> Result<(), Error> {
    let texts: HashMap<String, &str> = rows
        .iter()
        .map(|x| (x.id.to_string(), x.text.as_str()))
        .collect();
    let items = stages::name_prompts(rows, 8, 2);
    let got = r.ask(Stage::FindingNames, "names-live", llm::NAMER, &items)?;
    let span = |k: &str, got: &BTreeMap<String, String>| {
        got.get(k).and_then(|v| stages::name_spans(texts[k], v))
    };
    let mut spans: BTreeMap<String, _> = items.keys().map(|k| (k.clone(), span(k, &got))).collect();
    let again: BTreeMap<String, String> = items
        .into_iter()
        .filter(|(k, _)| spans[k].is_none())
        .collect();
    if !again.is_empty() {
        let model = Model {
            cap: llm::NAMER.cap * 4,
            ..llm::NAMER
        };
        let got = r.ask(Stage::FindingNames, "names-again-live", model, &again)?;
        for k in again.keys() {
            spans.insert(k.clone(), span(k, &got));
        }
    }
    let out: Vec<serde_json::Value> = spans
        .iter()
        .filter_map(|(k, v)| {
            Some(serde_json::json!({"id": k.parse::<i64>().ok()?, "names": v.as_ref()?}))
        })
        .collect();
    S::write(&r.work.path("names.jsonl"), &out)
}

/// Says who each proper name is (cast.jsonl). A name that another file had is not asked about again.
fn cast(r: &Run, by_id: &HashMap<i64, &Sentence>) -> Result<(), Error> {
    let names: BTreeMap<i64, Vec<_>> = stages::names(&r.work)?
        .into_iter()
        .filter(|(_, n)| !n.is_empty())
        .collect();
    let prompts = stages::cast_prompts(by_id, &names);
    let items: BTreeMap<String, String> = prompts
        .iter()
        .map(|(n, p)| (stages::cast_key(n), p.clone()))
        .collect();
    let got = r.ask(Stage::IdentifyingNames, "cast-live", llm::NAMER, &items)?;
    let gender = |n: &str| stages::cast_gender(got.get(&stages::cast_key(n)).map(String::as_str));
    let out: Vec<serde_json::Value> = prompts
        .keys()
        .map(|n| serde_json::json!({"name": n, "gender": gender(n)}))
        .collect();
    S::write(&r.work.path("cast.jsonl"), &out)
}

/// The date of a unix time, as YYYY-MM-DD (UTC).
fn date_of(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    // civil from days (Howard Hinnant's algorithm)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:04}-{:02}-{:02}", if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn srt(lines: &[&str]) -> String {
        let cue = |(i, l): (usize, &&str)| {
            format!(
                "{}\n00:00:{:02},000 --> 00:00:{:02},500\n{l}\n",
                i + 1,
                i * 2,
                i * 2
            )
        };
        lines
            .iter()
            .enumerate()
            .map(cue)
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn file(name: &str, lines: &[&str]) -> NewFile {
        NewFile {
            name: name.into(),
            text: srt(lines),
            source: Some(Source {
                entry: 7,
                file: name.into(),
                anilist: None,
            }),
        }
    }

    /// Does the file n by hand, with the sentences of the texts.
    fn finish(root: &Path, id: &str, n: i64, texts: &[&str]) {
        let dir = root.join(id);
        std::fs::create_dir_all(dir.join("finished")).unwrap();
        let rows: Vec<Finished> = texts
            .iter()
            .enumerate()
            .map(|(i, t)| Finished {
                id: n * IDS + i as i64,
                text: (*t).into(),
                furigana: None,
                author: None,
                translations: Vec::new(),
                words: vec![(1, Some(0), Some(1), false)],
                names: Vec::new(),
            })
            .collect();
        S::write(&dir.join(format!("finished/{n}.jsonl")), &rows).unwrap();
        change(root, id, |_, p| {
            for f in p.files.iter_mut().filter(|f| f.n == n) {
                f.sentences = Some(rows.len());
            }
            Ok(())
        })
        .unwrap();
    }

    fn texts(path: &Path) -> Vec<(i64, String)> {
        let con = Connection::open(path).unwrap();
        let mut q = con
            .prepare("SELECT id, text FROM sentence ORDER BY id")
            .unwrap();
        let rows = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        rows.map(|r| r.unwrap()).collect()
    }

    #[test]
    fn a_pack_keeps_its_files_and_where_they_came_from() {
        let root = tempfile::tempdir().unwrap();
        let a = file("Show S01E10.srt", &["猫が好き", "犬もいる"]);
        let b = file("Show S01E02.srt", &["雨だ"]);
        let pack = create(root.path(), "Show", Some(7), &[a.clone(), b], 5).unwrap();
        let files: Vec<_> = pack
            .files()
            .iter()
            .map(|f| (f.label.clone().unwrap(), f.captions))
            .collect();
        assert_eq!(files, [("S01E02".into(), 1), ("S01E10".into(), 2)]);
        assert_eq!(pack.files()[1].source, a.source);
        assert_eq!(list(root.path()), std::slice::from_ref(&pack));
        // A file that the pack has is not added again.
        assert_eq!(add(root.path(), &pack.id, &[a]).unwrap(), pack);
    }

    #[test]
    fn a_file_that_is_removed_comes_back_as_it_was_and_numbers_are_not_used_again() {
        let root = tempfile::tempdir().unwrap();
        let (a, b, c) = (
            file("1.srt", &["猫"]),
            file("2.srt", &["犬"]),
            file("3.srt", &["雨"]),
        );
        let id = create(root.path(), "Show", None, &[a, b.clone()], 5)
            .unwrap()
            .id;
        finish(root.path(), &id, 2, &["犬"]);
        let pack = remove(root.path(), &id, 2).unwrap();
        assert_eq!(pack.files().iter().map(|f| f.n).collect::<Vec<_>>(), [1]);
        let pack = add(root.path(), &id, &[c]).unwrap();
        assert_eq!(pack.files().iter().map(|f| f.n).collect::<Vec<_>>(), [1, 3]);
        let pack = add(root.path(), &id, &[b]).unwrap();
        let files: Vec<_> = pack.files().iter().map(|f| (f.n, f.sentences)).collect();
        assert_eq!(files, [(1, None), (2, Some(1)), (3, None)]);
        assert_eq!(pack.pending().len(), 2);
    }

    #[test]
    fn the_bundle_is_the_sentences_of_the_files_each_once() {
        let root = tempfile::tempdir().unwrap();
        let bundles = root.path().join("bundles");
        let (a, b) = (file("1.srt", &["猫"]), file("2.srt", &["犬"]));
        let id = create(root.path(), "Show", None, &[a, b], 5).unwrap().id;
        assert_eq!(build(root.path(), &id, 0).unwrap().1, 0);
        finish(root.path(), &id, 1, &["猫が好き。", "おはよう。"]);
        finish(root.path(), &id, 2, &["おはよう。", "犬もいる。"]);
        let (path, n) = build(root.path(), &id, 0).unwrap();
        assert_eq!(n, 3);
        assert_eq!(
            texts(&path).iter().map(|t| t.0).collect::<Vec<_>>(),
            [100_000, 100_001, 200_001]
        );
        // The repeat of a file that is removed comes from the other, and no other id changes.
        remove(root.path(), &id, 1).unwrap();
        let (path, _) = build(root.path(), &id, 0).unwrap();
        let want = [
            (200_000, "おはよう。".to_owned()),
            (200_001, "犬もいる。".into()),
        ];
        assert_eq!(texts(&path), want);
        let installed = install(root.path(), &id, &bundles).unwrap();
        assert_eq!(texts(&installed), want);
        // The dictionary takes it.
        remove(root.path(), &id, 2).unwrap();
        assert_eq!(build(root.path(), &id, 0).unwrap().1, 0);
        install(root.path(), &id, &bundles).unwrap();
        assert!(!installed.exists());
    }

    #[test]
    fn a_file_with_no_captions_adds_nothing() {
        let root = tempfile::tempdir().unwrap();
        let (good, bad) = (file("1.srt", &["猫"]), file("2.srt", &["hello"]));
        assert!(create(root.path(), "Show", None, &[good.clone(), bad.clone()], 5).is_err());
        assert!(list(root.path()).is_empty());
        let pack = create(root.path(), "Show", None, &[good], 5).unwrap();
        assert!(add(root.path(), &pack.id, &[file("3.srt", &["犬"]), bad]).is_err());
        assert_eq!(get(root.path(), &pack.id).unwrap(), pack);
    }

    #[test]
    fn the_posters_are_those_of_the_shows_of_the_files() {
        let root = tempfile::tempdir().unwrap();
        // Each file has a text of its own: a pack keeps a text once.
        let of = |name: &str, text: &str, show: Option<u32>| {
            let mut f = file(name, &[text]);
            f.source.as_mut().unwrap().anilist = show;
            f
        };
        let files = [
            of("S01E01.srt", "猫が好き", Some(6)),
            of("S01E02.srt", "犬もいる", None),
            of("S02E01.srt", "雨だ", Some(5)),
            of("S02E02.srt", "晴れた", Some(6)),
        ];
        let pack = create(root.path(), "Show", None, &files, 5).unwrap();
        assert_eq!(pack.shows(), [6, 5]);
        assert!(posters(root.path(), &pack).is_empty());
        // The posters that are there, as fetch_posters leaves them.
        let dir = root.path().join(&pack.id).join("posters");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("5"), b"jpeg").unwrap();
        assert_eq!(posters(root.path(), &pack), [(5, dir.join("5"))]);
        let chosen = choose_poster(root.path(), &pack.id, 5).unwrap();
        assert_eq!(chosen.poster, Some(5));
        assert!(choose_poster(root.path(), &pack.id, 7).is_err());
    }

    #[test]
    fn an_id_is_no_path() {
        let root = tempfile::tempdir().unwrap();
        assert!(delete(root.path(), "../x").is_err());
        assert!(get(root.path(), "").is_err());
    }

    #[test]
    fn a_date_of_a_unix_time() {
        assert_eq!(date_of(0), "1970-01-01");
        assert_eq!(date_of(1_795_651_200), "2026-11-26");
    }

    #[test]
    fn a_run_of_a_pack_takes_over_from_the_one_before() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().to_owned();
        let first = Arc::new(AtomicBool::new(false));
        let turn = Turn::take(&dir, &first).unwrap();
        let second = Arc::new(AtomicBool::new(false));
        std::thread::scope(|s| {
            let next = s.spawn(|| Turn::take(&dir, &second).map(drop));
            while !first.load(Ordering::Relaxed) {
                std::thread::yield_now();
            }
            std::thread::sleep(std::time::Duration::from_millis(150));
            assert!(!next.is_finished());
            drop(turn);
            next.join().unwrap().unwrap();
        });
        assert!(!second.load(Ordering::Relaxed));
        assert!(!RUNS.lock().unwrap().contains_key(&dir));
    }

    #[test]
    fn a_run_that_waits_for_another_can_be_cancelled() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("lock");
        let _held = crate::lock(&path, &AtomicBool::new(false)).unwrap();
        let cancelled = crate::lock(&path, &AtomicBool::new(true));
        assert!(matches!(cancelled, Err(Error::Cancelled)));
    }
}
