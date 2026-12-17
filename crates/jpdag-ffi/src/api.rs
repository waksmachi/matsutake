//! Bridge from Dart to `jpdag::dictionary`, `jpdag::user` and `bundler::pack`: 1 function for each call of the API,
//! and structs that mirror its types. `flutter_rust_bridge` reads this module. It holds no logic.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use flutter_rust_bridge::frb;

use crate::frb_generated::StreamSink;

type Result<T> = std::result::Result<T, CoreError>;

/// An error of a call, as the app names it in its own copy: its kind, and the values that its
/// message names. The conversions from the errors of `jpdag` and `bundler` are in `error.rs`.
#[derive(Debug)]
pub struct CoreError {
    pub kind: CoreErrorKind,
    /// The file, pack, show, or bundle that it is about.
    pub subject: Option<String>,
    /// The name of the service on the web that it is about: Jimaku, OpenRouter, or AniList.
    pub service: Option<String>,
    /// The HTTP status of a request that the service refused.
    pub status: Option<u16>,
    /// What the service or the system said, in its own words, or for an internal error, what it
    /// is, in English.
    pub detail: Option<String>,
}

/// The kinds of [`CoreError`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoreErrorKind {
    /// A failure that the user cannot act on, such as one of SQLite or of the file system.
    Internal,
    /// The user stopped it.
    Cancelled,
    /// A `content.db`, `user.db`, or bundle of another schema version than the build reads.
    SchemaVersion,
    NotABundle,
    DuplicateBundle,
    NoPack,
    NoShow,
    NoJapanese,
    TooManyCaptions,
    /// A subtitle file whose text is neither Unicode nor Shift JIS.
    NotText,
    /// An archive of subtitle files that cannot be read.
    BadArchive,
    Unreachable,
    KeyRefused,
    /// The user's OpenRouter credit ran out.
    NoCredit,
    Refused,
    /// OpenRouter gave no answer.
    NoAnswer,
    /// AniList has no cover of the show.
    NoCover,
    /// The download of the dictionaries of builds failed.
    DownloadFailed,
    /// The downloaded dictionary is not what was expected.
    BadDownload,
}

/// A `content.db`, open read-only. Dart holds a handle, not the data. The `Mutex` is there
/// because 1 SQLite connection serves 1 thread at a time.
#[frb(opaque)]
pub struct Dictionary(Mutex<jpdag::Dictionary>);

impl Dictionary {
    fn lock(&self) -> MutexGuard<'_, jpdag::Dictionary> {
        // A panic in a query leaves the connection usable, so a poisoned lock is not an error.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A `user.db`, open read-write: the cards, the reviews, the decks, and the settings.
#[frb(opaque)]
pub struct UserStore(Mutex<jpdag::User>);

impl UserStore {
    fn lock(&self) -> MutexGuard<'_, jpdag::User> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub struct SearchResults {
    pub characters: Vec<CharacterLink>,
    pub words: Vec<WordSummary>,
}

pub struct WordSummary {
    pub id: u32,
    pub headword: String,
    pub reading: Option<String>,
    pub matched_form: Option<String>,
    pub gloss: String,
    pub kanji: Option<String>,
    pub furigana: Vec<FuriganaPart>,
    pub rank: Option<u32>,
}

pub struct Word {
    pub id: u32,
    pub headword: String,
    pub rank: Option<u32>,
    pub written_forms: Vec<WrittenForm>,
    pub readings: Vec<Reading>,
    pub senses: Vec<Sense>,
}

pub struct WrittenForm {
    pub text: String,
    pub kanji: Vec<CharacterLink>,
    pub tags: Vec<Tag>,
    pub rank: Option<u32>,
    pub readings: Vec<FormReading>,
}

pub struct FormReading {
    pub text: String,
    pub furigana: Vec<FuriganaPart>,
}

pub struct FuriganaPart {
    pub text: String,
    pub kana: Option<String>,
}

pub struct Reading {
    pub text: String,
    pub no_kanji: bool,
    pub restricted_to: Vec<String>,
    pub tags: Vec<Tag>,
    pub morae: Vec<String>,
    pub accents: Vec<Accent>,
    pub rank: Option<u32>,
}

pub struct Accent {
    pub downstep: u32,
    pub parts_of_speech: Vec<Tag>,
}

pub struct Sense {
    pub glosses: Vec<Gloss>,
    pub note: Option<String>,
    pub tags: Vec<Tag>,
    pub written_forms: Vec<String>,
    pub readings: Vec<String>,
}

pub struct Gloss {
    pub text: String,
    pub gloss_type: Option<String>,
}

pub struct Tag {
    pub category: String,
    pub name: String,
    pub description: Option<String>,
}

pub struct Kanji {
    pub character: String,
    pub rank: Option<u32>,
    pub readings: Vec<CharacterReading>,
    pub meanings: Vec<String>,
    pub components: Vec<CharacterLink>,
    pub used_in: Vec<CharacterLink>,
    pub forms: Vec<Form>,
    pub entries: Vec<Word>,
    pub words: KanjiWords,
    pub word_count: u32,
    pub strokes: Vec<Stroke>,
}

/// A stroke of a kanji, in the 109 × 109 box of KanjiVG.
pub struct Stroke {
    /// The start point (x, y), then 6 numbers for each cubic Bézier curve: the 2 control points
    /// and the end point.
    pub path: Vec<f64>,
}

pub struct CharacterReading {
    pub kind: ReadingKind,
    pub text: String,
    pub word_count: u32,
}

pub enum ReadingKind {
    On,
    Kun,
}

pub struct KanjiWords {
    pub starting: Vec<WordSummary>,
    pub ending: Vec<WordSummary>,
    pub inside: Vec<WordSummary>,
}

/// A link to a character. Each character is a `String` of 1 character.
pub struct CharacterLink {
    pub character: String,
    pub base: Option<String>,
}

pub struct Form {
    pub mutant: String,
    pub used_in: Vec<CharacterLink>,
}

pub struct BundleInfo {
    pub id: String,
    pub title: String,
    pub version: String,
    pub licence: String,
    pub attribution: String,
    pub url: Option<String>,
    /// Whether its sentences are those that the user chose to study with, such as a show's, and
    /// not those of every word, such as Tatoeba's: only such a pack can be a goal.
    pub supplementary: bool,
}

pub struct Sentence {
    pub bundle: String,
    pub id: i64,
    pub text: String,
    pub furigana: Vec<FuriganaPart>,
    pub translations: Vec<Translation>,
    pub author: Option<String>,
    pub url: Option<String>,
    pub checked: bool,
    pub word_start: Option<u32>,
    pub word_end: Option<u32>,
    pub words: Vec<SentenceWord>,
    /// The proper names of the sentence, as the characters of `text` that each covers.
    pub names: Vec<NameSpan>,
}

/// The characters `start..end` of a sentence that a proper name covers.
pub struct NameSpan {
    pub start: u32,
    pub end: u32,
}

pub struct SentenceWord {
    pub start: u32,
    pub end: u32,
    pub word: WordSummary,
}

pub struct Translation {
    pub language: String,
    pub text: String,
    pub author: Option<String>,
}

/// The last frequency rank that orders words: the ranks past it are noise.
#[frb(sync)]
pub fn common_rank() -> u32 {
    jpdag::schema::COMMON_RANK
}

/// The last frequency rank of an uncommon word: the words past it are rare.
#[frb(sync)]
pub fn rare_rank() -> u32 {
    jpdag::schema::RARE_RANK
}

pub fn open_dictionary(path: String) -> Result<Dictionary> {
    let dictionary = jpdag::Dictionary::open(Path::new(&path))?;
    Ok(Dictionary(Mutex::new(dictionary)))
}

pub fn search(
    dictionary: &Dictionary,
    query: String,
    offset: u32,
    limit: u32,
) -> Result<SearchResults> {
    let results = dictionary
        .lock()
        .search(&query, offset as usize, limit as usize)?;
    Ok(results.into())
}

pub fn word(dictionary: &Dictionary, id: u32) -> Result<Option<Word>> {
    Ok(dictionary.lock().word(id)?.map(Word::from))
}

/// Gives the page of the first character of `character`.
pub fn character(
    dictionary: &Dictionary,
    character: String,
    word_limit: u32,
) -> Result<Option<Kanji>> {
    let Some(character) = character.chars().next() else {
        return Ok(None);
    };
    let kanji = dictionary
        .lock()
        .character(character, word_limit as usize)?;
    Ok(kanji.map(Kanji::from))
}

/// Attaches the sentence bundle at `path`, and gives its description.
pub fn attach_bundle(dictionary: &Dictionary, path: String) -> Result<BundleInfo> {
    let info = dictionary.lock().attach_bundle(Path::new(&path))?;
    Ok(info.into())
}

/// Detaches the sentence bundle with the id `id`.
pub fn detach_bundle(dictionary: &Dictionary, id: String) -> Result<()> {
    Ok(dictionary.lock().detach_bundle(&id)?)
}

/// What the sentence bundle at `path` is, which stays detached.
pub fn read_bundle(path: String) -> Result<BundleInfo> {
    Ok(jpdag::Dictionary::read_bundle(Path::new(&path))?.into())
}

/// The number of sentences of an attached bundle.
pub fn bundle_size(dictionary: &Dictionary, id: String) -> Result<Option<u32>> {
    Ok(dictionary.lock().bundle_size(&id)?)
}

/// The bundles that the dictionary attached, for the attribution of their sentences.
pub fn bundles(dictionary: &Dictionary) -> Vec<BundleInfo> {
    convert(dictionary.lock().bundles())
}

/// The example sentences of a word, `limit` at most after the first `offset`.
pub fn sentences(
    dictionary: &Dictionary,
    word_id: u32,
    offset: u32,
    limit: u32,
) -> Result<Vec<Sentence>> {
    Ok(convert(dictionary.lock().sentences(
        word_id,
        offset as usize,
        limit as usize,
    )?))
}

/// The number of example sentences of a word in all the bundles.
pub fn sentence_count(dictionary: &Dictionary, word_id: u32) -> Result<u32> {
    Ok(dictionary.lock().sentence_count(word_id)?)
}

/// Opens the `user.db` at `path`, creating it if there is none, with the `content.db` at
/// `content_path`.
pub fn open_user(path: String, content_path: String) -> Result<UserStore> {
    let user = jpdag::User::open(Path::new(&path), Path::new(&content_path))?;
    Ok(UserStore(Mutex::new(user)))
}

/// A card: 1 spelling of 1 entry, read 1 way.
pub struct CardKey {
    pub word_id: u32,
    pub spelling: String,
    pub reading: String,
}

pub enum CardState {
    Learning,
    Review,
    Relearning,
}

/// The cards left today.
pub struct QueueCounts {
    pub learning: u32,
    pub review: u32,
    pub new_cards: u32,
}

/// A card to review, with what the study screen shows.
pub struct ReviewCard {
    pub key: CardKey,
    /// `None` for a new card.
    pub state: Option<CardState>,
    pub deck_id: Option<i64>,
    pub word: Option<Word>,
    pub sentence: Option<Sentence>,
    pub intervals: Intervals,
    pub counts: QueueCounts,
}

/// For each rating, the seconds until the card is due again.
pub struct Intervals {
    pub again: i64,
    pub hard: i64,
    pub good: i64,
    pub easy: i64,
}

pub enum DeckSource {
    Builtin,
    Bundle,
    App,
    Import,
    /// The words of a content pack, the most frequent in it first.
    Pack,
}

pub enum CardOrder {
    Natural,
    Frequency,
}

pub struct Deck {
    pub id: i64,
    pub name: String,
    pub source: DeckSource,
    /// The id of a built-in deck, `frequency`, or the id of the bundle of a pack's deck.
    pub source_id: Option<String>,
    pub card_order: CardOrder,
    /// Whether the deck is the goal, which new cards come from.
    pub is_goal: bool,
    pub size: u32,
}

/// The settings of the reviews.
pub struct Settings {
    pub new_per_day: u32,
    pub review_limit: u32,
    pub desired_retention: f32,
    pub learning_steps: Vec<u32>,
    pub relearning_steps: Vec<u32>,
    pub rollover_hour: u32,
    /// The ids of the sentence bundles that the user turned off.
    pub bundles_off: Vec<String>,
    /// The OpenRouter id of the model of Explain.
    pub explain_model: String,
    /// The reasoning effort that Explain asks of its model, or none for the model's own.
    pub explain_reasoning: Option<String>,
}

fn now(time: i64, utc_offset: i32) -> jpdag::user::Now {
    jpdag::user::Now { time, utc_offset }
}

/// The cards left today. `time` is unix time in seconds, and `utc_offset` the seconds of the
/// user's time zone east of UTC.
pub fn queue_counts(user: &UserStore, time: i64, utc_offset: i32) -> Result<QueueCounts> {
    Ok(user.lock().queue_counts(now(time, utc_offset))?.into())
}

/// The next card of the queue, or `None` if no card is due before the next day.
pub fn next_card(
    user: &UserStore,
    dictionary: &Dictionary,
    time: i64,
    utc_offset: i32,
) -> Result<Option<ReviewCard>> {
    let card = user
        .lock()
        .next_card(&dictionary.lock(), now(time, utc_offset))?;
    Ok(card.map(ReviewCard::from))
}

/// Records a review: `rating` is 1 for Again, 2 for Hard, 3 for Good, and 4 for Easy.
#[allow(clippy::too_many_arguments)]
pub fn answer(
    user: &UserStore,
    key: CardKey,
    deck_id: Option<i64>,
    rating: u32,
    sentence_bundle: Option<String>,
    sentence_id: Option<i64>,
    duration_ms: Option<u32>,
    time: i64,
    utc_offset: i32,
) -> Result<()> {
    let rating = jpdag::user::Rating::from_number(rating)
        .ok_or_else(|| CoreError::internal(format!("no rating {rating}")))?;
    let sentence = sentence_bundle.as_deref().zip(sentence_id);
    user.lock().answer(
        &key.into(),
        deck_id,
        rating,
        sentence,
        duration_ms,
        now(time, utc_offset),
    )?;
    Ok(())
}

/// The number of reviews of each day of a span of days that ends today.
pub struct ReviewDays {
    /// The first day, as days since 1970-01-01: its date in UTC is the user's date of the day.
    pub first_day: i64,
    /// Today, as days since 1970-01-01.
    pub today: i64,
    /// The reviews of each day, from the first day to today.
    pub counts: Vec<u32>,
}

/// The number of reviews of each of the last `days` days, today the last.
pub fn review_days(user: &UserStore, time: i64, utc_offset: i32, days: u32) -> Result<ReviewDays> {
    let found = user.lock().review_days(now(time, utc_offset), days)?;
    Ok(ReviewDays {
        first_day: found.first_day,
        today: found.today,
        counts: found.counts,
    })
}

/// The requests of Explain of each day of a span of days that ends today, and what they cost.
pub struct ExplainDays {
    /// The first day, as days since 1970-01-01: its date in UTC is the user's date of the day.
    pub first_day: i64,
    /// Today, as days since 1970-01-01.
    pub today: i64,
    /// What the requests of each day cost, in US dollars.
    pub costs: Vec<f64>,
}

/// What the builds of a content pack cost.
pub struct PackCost {
    /// The id of the pack, which may be deleted since.
    pub pack: String,
    /// In US dollars.
    pub cost: f64,
    /// The time of its last request, in unix seconds.
    pub last: i64,
}

/// What the builds of each content pack cost, the pack built last first.
pub fn pack_costs(user: &UserStore) -> Result<Vec<PackCost>> {
    Ok(user
        .lock()
        .pack_costs()?
        .into_iter()
        .map(|c| PackCost {
            pack: c.pack,
            cost: c.cost,
            last: c.last,
        })
        .collect())
}

/// What Explain and the builds of content packs have cost in all, in US dollars.
pub fn spent(user: &UserStore) -> Result<f64> {
    Ok(user.lock().spent()?)
}

/// Logs a request of Explain to `model` at `time`, with what OpenRouter said it cost and used.
pub fn log_explain_request(
    user: &UserStore,
    time: i64,
    model: String,
    cost: Option<f64>,
    prompt_tokens: Option<u32>,
    completion_tokens: Option<u32>,
) -> Result<()> {
    Ok(user
        .lock()
        .log_explain_request(time, &model, cost, prompt_tokens, completion_tokens)?)
}

/// The requests of Explain of each of the last `days` days, today the last, and what they cost.
pub fn explain_days(
    user: &UserStore,
    time: i64,
    utc_offset: i32,
    days: u32,
) -> Result<ExplainDays> {
    let found = user.lock().explain_days(now(time, utc_offset), days)?;
    Ok(ExplainDays {
        first_day: found.first_day,
        today: found.today,
        costs: found.costs,
    })
}

/// Marks a card known: it leaves review, and no deck introduces it.
pub fn mark_known(user: &UserStore, key: CardKey) -> Result<()> {
    Ok(user.lock().mark_known(&key.into())?)
}

/// Unmarks a card: it goes back to where it left off.
pub fn unmark(user: &UserStore, key: CardKey) -> Result<()> {
    Ok(user.lock().unmark(&key.into())?)
}

/// Flags a card's sentence with the user's comment on the issue: the card no longer has it as its
/// sentence. The flags are for fixing the bundle or the grammar words.
pub fn flag_sentence(
    user: &UserStore,
    key: CardKey,
    bundle: String,
    sentence_id: i64,
    comment: Option<String>,
) -> Result<()> {
    Ok(user
        .lock()
        .flag_sentence(&key.into(), &bundle, sentence_id, comment.as_deref())?)
}

/// Unflags a sentence that `flag_sentence` flagged for a card.
pub fn unflag_sentence(
    user: &UserStore,
    key: CardKey,
    bundle: String,
    sentence_id: i64,
) -> Result<()> {
    Ok(user
        .lock()
        .unflag_sentence(&key.into(), &bundle, sentence_id)?)
}

/// A card of a word, and what the user did with it.
pub struct CardStatus {
    pub key: CardKey,
    pub rank: Option<u32>,
    pub known: bool,
    /// `None` for a card the user has not studied.
    pub state: Option<CardState>,
    pub due: Option<i64>,
    pub interval_days: Option<f64>,
    pub retrievability: Option<f32>,
    pub reviews: Vec<ReviewEntry>,
    pub in_dictionary: bool,
}

pub struct ReviewEntry {
    pub reviewed_at: i64,
    /// 1 Again, 2 Hard, 3 Good, or 4 Easy.
    pub rating: u32,
}

/// The cards of a word, with their status.
pub fn word_cards(
    user: &UserStore,
    word_id: u32,
    time: i64,
    utc_offset: i32,
) -> Result<Vec<CardStatus>> {
    let cards = user.lock().word_cards(word_id, now(time, utc_offset))?;
    Ok(cards
        .into_iter()
        .map(|card| CardStatus {
            key: card.key.into(),
            rank: card.rank,
            known: card.known,
            state: card.state.map(CardState::from),
            due: card.due,
            interval_days: card.interval_days,
            retrievability: card.retrievability,
            reviews: card
                .reviews
                .into_iter()
                .map(|r| ReviewEntry {
                    reviewed_at: r.reviewed_at,
                    rating: r.rating,
                })
                .collect(),
            in_dictionary: card.in_dictionary,
        })
        .collect())
}

/// Makes an empty deck, and gives its id.
pub fn create_deck(user: &UserStore, name: String) -> Result<i64> {
    Ok(user.lock().create_deck(&name)?)
}

pub fn rename_deck(user: &UserStore, deck: i64, name: String) -> Result<()> {
    Ok(user.lock().rename_deck(deck, &name)?)
}

pub fn delete_deck(user: &UserStore, deck: i64) -> Result<()> {
    Ok(user.lock().delete_deck(deck)?)
}

/// Adds a card to a deck that the user made. Gives `false` if the deck has it already.
pub fn add_to_deck(user: &UserStore, deck: i64, key: CardKey) -> Result<bool> {
    Ok(user.lock().add_to_deck(deck, &key.into())?)
}

pub fn remove_from_deck(user: &UserStore, deck: i64, key: CardKey) -> Result<()> {
    Ok(user.lock().remove_from_deck(deck, &key.into())?)
}

pub enum CardProgress {
    New,
    Learning,
    Young,
    /// Reviewed at an interval of 21 days or more, or marked known.
    Mature,
}

pub struct DeckCard {
    pub key: CardKey,
    pub rank: Option<u32>,
    pub progress: CardProgress,
    pub retrievability: Option<f32>,
}

pub struct DeckStats {
    pub new_cards: u32,
    pub learning: u32,
    pub young: u32,
    pub mature: u32,
    pub due_today: u32,
    pub retrievability: Option<f32>,
    /// For the deck of a content pack: the times that the words of its sentences come, by the
    /// progress of their cards.
    pub occurrences: Option<Occurrences>,
}

/// The times that the words of a content pack's sentences come, by the progress of their cards:
/// a word that comes 5 times counts 5 times.
pub struct Occurrences {
    pub new_cards: u32,
    pub learning: u32,
    pub young: u32,
    pub mature: u32,
}

/// The cards of a deck, in the order that it introduces them.
pub fn deck_cards(
    user: &UserStore,
    deck: i64,
    time: i64,
    utc_offset: i32,
) -> Result<Vec<DeckCard>> {
    let cards = user.lock().deck_cards(deck, now(time, utc_offset))?;
    Ok(cards
        .into_iter()
        .map(|card| DeckCard {
            key: card.key.into(),
            rank: card.rank,
            progress: match card.progress {
                jpdag::user::CardProgress::New => CardProgress::New,
                jpdag::user::CardProgress::Learning => CardProgress::Learning,
                jpdag::user::CardProgress::Young => CardProgress::Young,
                jpdag::user::CardProgress::Mature => CardProgress::Mature,
            },
            retrievability: card.retrievability,
        })
        .collect())
}

/// The cards of a deck by their progress, and the reviews due today.
pub fn deck_stats(user: &UserStore, deck: i64, time: i64, utc_offset: i32) -> Result<DeckStats> {
    Ok(stats_of(
        user.lock().deck_stats(deck, now(time, utc_offset))?,
    ))
}

fn stats_of(stats: jpdag::user::DeckStats) -> DeckStats {
    DeckStats {
        new_cards: stats.new,
        learning: stats.learning,
        young: stats.young,
        mature: stats.mature,
        due_today: stats.due_today,
        retrievability: stats.retrievability,
        occurrences: stats.occurrences.map(|o| Occurrences {
            new_cards: o.new,
            learning: o.learning,
            young: o.young,
            mature: o.mature,
        }),
    }
}

/// The user's progress in the frequency deck, which has no end: the milestone they are on, the
/// first of the most common 1,000, 2,000, 5,000, 10,000, 20,000, and 50,000 cards, or every card,
/// that has a card they have not seen, and its cards by their progress.
pub struct FrequencyProgress {
    /// The number of the most common cards of the milestone.
    pub top: u32,
    /// Whether the milestone is every ranked card.
    pub all: bool,
    /// The cards of the milestone, less the grammar words among them.
    pub stats: DeckStats,
}

pub fn frequency_progress(
    user: &UserStore,
    time: i64,
    utc_offset: i32,
) -> Result<FrequencyProgress> {
    let progress = user.lock().frequency_progress(now(time, utc_offset))?;
    Ok(FrequencyProgress {
        top: progress.top,
        all: progress.all,
        stats: stats_of(progress.stats),
    })
}

/// Undoes the last review, and gives its card, or `None` if there is none.
pub fn undo(user: &UserStore) -> Result<Option<CardKey>> {
    Ok(user.lock().undo()?.map(CardKey::from))
}

/// The decks: the goal first, then the others by name.
pub fn decks(user: &UserStore) -> Result<Vec<Deck>> {
    Ok(convert(user.lock().decks()?))
}

/// Makes the deck of the words of each content pack that the dictionary attached, or makes it
/// again if the pack changed.
pub fn sync_pack_decks(user: &UserStore, dictionary: &Dictionary) -> Result<()> {
    Ok(user.lock().sync_pack_decks(&dictionary.lock())?)
}

/// Deletes the deck of the words of the bundle `bundle`, once its content pack is deleted.
pub fn forget_pack_deck(user: &UserStore, bundle: String) -> Result<()> {
    Ok(user.lock().forget_pack_deck(&bundle)?)
}

/// Makes `deck` the goal, or leaves the user with none.
pub fn set_goal(user: &UserStore, deck: Option<i64>) -> Result<()> {
    Ok(user.lock().set_goal(deck)?)
}

pub fn set_card_order(user: &UserStore, deck: i64, order: CardOrder) -> Result<()> {
    let order = match order {
        CardOrder::Natural => jpdag::user::CardOrder::Natural,
        CardOrder::Frequency => jpdag::user::CardOrder::Frequency,
    };
    Ok(user.lock().set_card_order(deck, order)?)
}

#[frb(sync)]
pub fn settings(user: &UserStore) -> Settings {
    user.lock().settings().clone().into()
}

/// Changes a setting. Steps are seconds, separated by spaces, as are the ids of `bundles_off`.
/// An empty `explain_reasoning` is the model's own effort.
pub fn set_setting(user: &UserStore, key: String, value: String) -> Result<()> {
    Ok(user.lock().set_setting(&key, &value)?)
}

fn convert<T, U: From<T>>(items: Vec<T>) -> Vec<U> {
    items.into_iter().map(U::from).collect()
}

impl From<jpdag::dictionary::SearchResults> for SearchResults {
    fn from(results: jpdag::dictionary::SearchResults) -> Self {
        SearchResults {
            characters: convert(results.characters),
            words: convert(results.words),
        }
    }
}

impl From<jpdag::dictionary::WordSummary> for WordSummary {
    fn from(summary: jpdag::dictionary::WordSummary) -> Self {
        WordSummary {
            id: summary.id,
            headword: summary.headword,
            reading: summary.reading,
            matched_form: summary.matched_form,
            gloss: summary.gloss,
            kanji: summary.kanji.map(String::from),
            furigana: convert(summary.furigana),
            rank: summary.rank,
        }
    }
}

impl From<jpdag::dictionary::Word> for Word {
    fn from(word: jpdag::dictionary::Word) -> Self {
        Word {
            id: word.id,
            headword: word.headword,
            rank: word.rank,
            written_forms: convert(word.written_forms),
            readings: convert(word.readings),
            senses: convert(word.senses),
        }
    }
}

impl From<jpdag::dictionary::WrittenForm> for WrittenForm {
    fn from(form: jpdag::dictionary::WrittenForm) -> Self {
        WrittenForm {
            text: form.text,
            kanji: convert(form.kanji),
            tags: convert(form.tags),
            rank: form.rank,
            readings: convert(form.readings),
        }
    }
}

impl From<jpdag::dictionary::FormReading> for FormReading {
    fn from(reading: jpdag::dictionary::FormReading) -> Self {
        FormReading {
            text: reading.text,
            furigana: convert(reading.furigana),
        }
    }
}

impl From<jpdag::dictionary::FuriganaPart> for FuriganaPart {
    fn from(part: jpdag::dictionary::FuriganaPart) -> Self {
        FuriganaPart {
            text: part.text,
            kana: part.kana,
        }
    }
}

impl From<jpdag::dictionary::Reading> for Reading {
    fn from(reading: jpdag::dictionary::Reading) -> Self {
        Reading {
            text: reading.text,
            no_kanji: reading.no_kanji,
            restricted_to: reading.restricted_to,
            tags: convert(reading.tags),
            morae: reading.morae,
            accents: convert(reading.accents),
            rank: reading.rank,
        }
    }
}

impl From<jpdag::dictionary::Accent> for Accent {
    fn from(accent: jpdag::dictionary::Accent) -> Self {
        Accent {
            downstep: accent.downstep,
            parts_of_speech: convert(accent.parts_of_speech),
        }
    }
}

impl From<jpdag::dictionary::Sense> for Sense {
    fn from(sense: jpdag::dictionary::Sense) -> Self {
        Sense {
            glosses: convert(sense.glosses),
            note: sense.note,
            tags: convert(sense.tags),
            written_forms: sense.written_forms,
            readings: sense.readings,
        }
    }
}

impl From<jpdag::dictionary::Gloss> for Gloss {
    fn from(gloss: jpdag::dictionary::Gloss) -> Self {
        Gloss {
            text: gloss.text,
            gloss_type: gloss.gloss_type,
        }
    }
}

impl From<jpdag::dictionary::Tag> for Tag {
    fn from(tag: jpdag::dictionary::Tag) -> Self {
        Tag {
            category: tag.category,
            name: tag.name,
            description: tag.description,
        }
    }
}

impl From<jpdag::dictionary::Kanji> for Kanji {
    fn from(kanji: jpdag::dictionary::Kanji) -> Self {
        Kanji {
            character: kanji.character.into(),
            rank: kanji.rank,
            readings: convert(kanji.readings),
            meanings: kanji.meanings,
            components: convert(kanji.components),
            used_in: convert(kanji.used_in),
            forms: convert(kanji.forms),
            entries: convert(kanji.entries),
            words: kanji.words.into(),
            word_count: kanji.word_count,
            strokes: convert(kanji.strokes),
        }
    }
}

impl From<jpdag::dictionary::Stroke> for Stroke {
    fn from(stroke: jpdag::dictionary::Stroke) -> Self {
        Stroke { path: stroke.path }
    }
}

impl From<jpdag::dictionary::CharacterReading> for CharacterReading {
    fn from(reading: jpdag::dictionary::CharacterReading) -> Self {
        CharacterReading {
            kind: match reading.kind {
                jpdag::dictionary::ReadingKind::On => ReadingKind::On,
                jpdag::dictionary::ReadingKind::Kun => ReadingKind::Kun,
            },
            text: reading.text,
            word_count: reading.word_count,
        }
    }
}

impl From<jpdag::dictionary::KanjiWords> for KanjiWords {
    fn from(words: jpdag::dictionary::KanjiWords) -> Self {
        KanjiWords {
            starting: convert(words.starting),
            ending: convert(words.ending),
            inside: convert(words.inside),
        }
    }
}

impl From<jpdag::dictionary::CharacterLink> for CharacterLink {
    fn from(link: jpdag::dictionary::CharacterLink) -> Self {
        CharacterLink {
            character: link.character.into(),
            base: link.base.map(String::from),
        }
    }
}

impl From<jpdag::dictionary::Form> for Form {
    fn from(form: jpdag::dictionary::Form) -> Self {
        Form {
            mutant: form.mutant.into(),
            used_in: convert(form.used_in),
        }
    }
}

impl From<jpdag::dictionary::BundleInfo> for BundleInfo {
    fn from(info: jpdag::dictionary::BundleInfo) -> Self {
        BundleInfo {
            id: info.id,
            title: info.title,
            version: info.version,
            licence: info.licence,
            attribution: info.attribution,
            url: info.url,
            supplementary: info.role == jpdag::dictionary::BundleRole::Supplementary,
        }
    }
}

impl From<jpdag::dictionary::Sentence> for Sentence {
    fn from(sentence: jpdag::dictionary::Sentence) -> Self {
        Sentence {
            bundle: sentence.bundle,
            id: sentence.id,
            text: sentence.text,
            furigana: convert(sentence.furigana),
            translations: convert(sentence.translations),
            author: sentence.author,
            url: sentence.url,
            checked: sentence.checked,
            word_start: sentence.word_start,
            word_end: sentence.word_end,
            words: convert(sentence.words),
            names: sentence
                .names
                .into_iter()
                .map(|n| NameSpan {
                    start: n.start,
                    end: n.end,
                })
                .collect(),
        }
    }
}

impl From<jpdag::dictionary::Translation> for Translation {
    fn from(translation: jpdag::dictionary::Translation) -> Self {
        Translation {
            language: translation.language,
            text: translation.text,
            author: translation.author,
        }
    }
}

impl From<jpdag::dictionary::SentenceWord> for SentenceWord {
    fn from(word: jpdag::dictionary::SentenceWord) -> Self {
        SentenceWord {
            start: word.start,
            end: word.end,
            word: word.word.into(),
        }
    }
}

impl From<CardKey> for jpdag::user::CardKey {
    fn from(key: CardKey) -> Self {
        jpdag::user::CardKey {
            word_id: key.word_id,
            spelling: key.spelling,
            reading: key.reading,
        }
    }
}

impl From<jpdag::user::CardKey> for CardKey {
    fn from(key: jpdag::user::CardKey) -> Self {
        CardKey {
            word_id: key.word_id,
            spelling: key.spelling,
            reading: key.reading,
        }
    }
}

impl From<jpdag::user::State> for CardState {
    fn from(state: jpdag::user::State) -> Self {
        match state {
            jpdag::user::State::Learning => CardState::Learning,
            jpdag::user::State::Review => CardState::Review,
            jpdag::user::State::Relearning => CardState::Relearning,
        }
    }
}

impl From<jpdag::user::QueueCounts> for QueueCounts {
    fn from(counts: jpdag::user::QueueCounts) -> Self {
        QueueCounts {
            learning: counts.learning,
            review: counts.review,
            new_cards: counts.new,
        }
    }
}

impl From<jpdag::user::ReviewCard> for ReviewCard {
    fn from(card: jpdag::user::ReviewCard) -> Self {
        ReviewCard {
            key: card.key.into(),
            state: card.state.map(CardState::from),
            deck_id: card.deck_id,
            word: card.word.map(Word::from),
            sentence: card.sentence.map(Sentence::from),
            intervals: Intervals {
                again: card.intervals[0],
                hard: card.intervals[1],
                good: card.intervals[2],
                easy: card.intervals[3],
            },
            counts: card.counts.into(),
        }
    }
}

impl From<jpdag::user::Deck> for Deck {
    fn from(deck: jpdag::user::Deck) -> Self {
        Deck {
            id: deck.id,
            name: deck.name,
            source: match deck.source {
                jpdag::user::DeckSource::Builtin => DeckSource::Builtin,
                jpdag::user::DeckSource::Bundle => DeckSource::Bundle,
                jpdag::user::DeckSource::App => DeckSource::App,
                jpdag::user::DeckSource::Import => DeckSource::Import,
                jpdag::user::DeckSource::Pack => DeckSource::Pack,
            },
            source_id: deck.source_id,
            card_order: match deck.card_order {
                jpdag::user::CardOrder::Natural => CardOrder::Natural,
                jpdag::user::CardOrder::Frequency => CardOrder::Frequency,
            },
            is_goal: deck.is_goal,
            size: deck.size,
        }
    }
}

impl From<jpdag::user::Settings> for Settings {
    fn from(settings: jpdag::user::Settings) -> Self {
        Settings {
            new_per_day: settings.new_per_day,
            review_limit: settings.review_limit,
            desired_retention: settings.desired_retention,
            learning_steps: settings.learning_steps,
            relearning_steps: settings.relearning_steps,
            rollover_hour: settings.rollover_hour,
            bundles_off: settings.bundles_off,
            explain_model: settings.explain_model,
            explain_reasoning: settings.explain_reasoning,
        }
    }
}

// Content packs that the app makes of subtitle files (`bundler::pack`).

/// Stops a download or a build: it sends no more requests, and the next build goes on from there.
#[frb(opaque)]
pub struct BuildCancel(Arc<AtomicBool>);

#[frb(sync)]
pub fn new_build_cancel() -> BuildCancel {
    BuildCancel(Arc::new(AtomicBool::new(false)))
}

#[frb(sync)]
pub fn cancel_build(cancel: &BuildCancel) {
    cancel.0.store(true, Ordering::Relaxed);
}

/// A subtitle file, and the Jimaku entry and file that it came from, if it did, with the entry's
/// show on AniList.
pub struct SubtitleFile {
    pub name: String,
    pub text: String,
    pub jimaku_entry: Option<i64>,
    pub jimaku_file: Option<String>,
    pub anilist_id: Option<i64>,
}

/// What a subtitle file holds.
pub struct InspectedFile {
    pub label: Option<String>,
    pub captions: u32,
    pub hash: String,
}

/// A subtitle file of a pack.
pub struct PackFile {
    pub n: i64,
    pub name: String,
    /// Its season and episode, from its name.
    pub label: Option<String>,
    pub jimaku_entry: Option<i64>,
    pub jimaku_file: Option<String>,
    /// The show on AniList of its Jimaku entry.
    pub anilist_id: Option<i64>,
    pub captions: u32,
    /// How many sentences it came to, once it is done.
    pub sentences: Option<u32>,
    pub hash: String,
}

/// A pack that the app makes.
pub struct Pack {
    pub id: String,
    pub title: String,
    pub jimaku_entry: Option<i64>,
    pub files: Vec<PackFile>,
    /// The posters that are in its folder: the covers of the shows of its files.
    pub posters: Vec<PackPoster>,
    /// The show whose poster it shows, if one was chosen.
    pub poster: Option<i64>,
}

/// The cover of a show on AniList, in the folder of a pack.
pub struct PackPoster {
    pub anilist_id: i64,
    pub path: String,
}

/// A stage of a build, in order: [bundler::bundler::pack::Stage].
pub enum BuildStage {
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

impl From<bundler::pack::Stage> for BuildStage {
    fn from(stage: bundler::pack::Stage) -> Self {
        use bundler::pack::Stage as S;
        match stage {
            S::Joining => Self::Joining,
            S::FindingNames => Self::FindingNames,
            S::IdentifyingNames => Self::IdentifyingNames,
            S::Reading => Self::Reading,
            S::CheckingReadings => Self::CheckingReadings,
            S::ReadingAgain => Self::ReadingAgain,
            S::Translating => Self::Translating,
            S::FindingWords => Self::FindingWords,
            S::ChoosingWords => Self::ChoosingWords,
            S::Done => Self::Done,
        }
    }
}

/// The stage of a build, and how far it has come.
pub struct BuildProgress {
    pub stage: BuildStage,
    pub done: u32,
    pub total: u32,
}

/// How far a download of the data of builds has come, in bytes (`total` 0 if not known).
pub struct DownloadProgress {
    pub file: String,
    pub done: i64,
    pub total: i64,
}

pub struct JimakuEntry {
    pub id: i64,
    pub name: String,
    pub japanese_name: Option<String>,
    pub english_name: Option<String>,
    /// The show on AniList, for the poster of a pack.
    pub anilist_id: Option<i64>,
}

pub struct JimakuFile {
    pub name: String,
    pub url: String,
    pub size: i64,
}

fn new_files(files: Vec<SubtitleFile>) -> Vec<bundler::pack::NewFile> {
    files
        .into_iter()
        .map(|f| bundler::pack::NewFile {
            name: f.name,
            text: f.text,
            source: f
                .jimaku_entry
                .zip(f.jimaku_file)
                .map(|(entry, file)| bundler::pack::Source {
                    entry: entry as u64,
                    file,
                    anilist: f.anilist_id.and_then(|s| u32::try_from(s).ok()),
                }),
        })
        .collect()
}

fn pack_of(root: &Path, pack: bundler::pack::Pack) -> Pack {
    let files = pack
        .files()
        .into_iter()
        .map(|f| PackFile {
            n: f.n,
            name: f.name.clone(),
            label: f.label.clone(),
            jimaku_entry: f.source.as_ref().map(|s| s.entry as i64),
            jimaku_file: f.source.as_ref().map(|s| s.file.clone()),
            anilist_id: f.source.as_ref().and_then(|s| s.anilist).map(i64::from),
            captions: f.captions as u32,
            sentences: f.sentences.map(|n| n as u32),
            hash: f.hash.clone(),
        })
        .collect();
    let posters = bundler::pack::posters(root, &pack)
        .into_iter()
        .map(|(show, path)| PackPoster {
            anilist_id: show.into(),
            path: path.to_string_lossy().into_owned(),
        })
        .collect();
    Pack {
        files,
        posters,
        poster: pack.poster.map(i64::from),
        id: pack.id,
        title: pack.title,
        jimaku_entry: pack.entry.map(|e| e as i64),
    }
}

/// What each subtitle file holds.
pub fn inspect_subtitles(files: Vec<SubtitleFile>) -> Vec<InspectedFile> {
    files
        .iter()
        .map(|f| {
            let i = bundler::pack::inspect(&f.name, &f.text);
            InspectedFile {
                label: i.label,
                captions: i.captions as u32,
                hash: i.hash,
            }
        })
        .collect()
}

/// The subtitle files of a file that the user picked: the file itself, or those in a .zip.
pub fn read_subtitles(name: String, bytes: Vec<u8>) -> Result<Vec<SubtitleFile>> {
    Ok(bundler::jimaku::subtitles(&name, &bytes)?
        .into_iter()
        .map(|(name, text)| SubtitleFile {
            name,
            text,
            jimaku_entry: None,
            jimaku_file: None,
            anilist_id: None,
        })
        .collect())
}

/// Whether the data of builds (SudachiDict) is in the folder `dir`.
#[frb(sync)]
pub fn build_data_ready(dir: String) -> bool {
    bundler::data::ImportData(dir.into()).ready()
}

/// Downloads the data of builds into the folder `dir`: about 131 MB, 315 MB once unpacked.
pub fn download_build_data(
    dir: String,
    cancel: &BuildCancel,
    sink: StreamSink<DownloadProgress>,
) -> Result<()> {
    let result = bundler::data::ImportData(dir.into()).download(&cancel.0, &|d| {
        let _ = sink.add(DownloadProgress {
            file: d.file,
            done: d.done as i64,
            total: d.total as i64,
        });
    });
    if let Err(e) = result {
        let _ = sink.add_error(CoreError::from(e));
    }
    Ok(())
}

/// The packs under `root`, the oldest first.
pub fn packs(root: String) -> Vec<Pack> {
    let root = Path::new(&root);
    bundler::pack::list(root)
        .into_iter()
        .map(|p| pack_of(root, p))
        .collect()
}

/// Makes a pack of the files. [`run_pack`] does them.
pub fn create_pack(
    root: String,
    title: String,
    jimaku_entry: Option<i64>,
    files: Vec<SubtitleFile>,
    now: i64,
) -> Result<Pack> {
    let root = Path::new(&root);
    let entry = jimaku_entry.map(|e| e as u64);
    Ok(pack_of(
        root,
        bundler::pack::create(root, &title, entry, &new_files(files), now)?,
    ))
}

/// Downloads from AniList the cover of each show of a pack's files that it has no poster of.
pub fn fetch_pack_posters(root: String, id: String) -> Result<Pack> {
    let root = Path::new(&root);
    Ok(pack_of(root, bundler::pack::fetch_posters(root, &id)?))
}

/// Makes a pack show the poster of the show `anilist_id`, one of the shows of its files.
pub fn choose_pack_poster(root: String, id: String, anilist_id: i64) -> Result<Pack> {
    let root = Path::new(&root);
    let show = u32::try_from(anilist_id).map_err(CoreError::internal)?;
    Ok(pack_of(
        root,
        bundler::pack::choose_poster(root, &id, show)?,
    ))
}

/// Adds files to a pack. [`run_pack`] does those that were not done before.
pub fn add_pack_files(root: String, id: String, files: Vec<SubtitleFile>) -> Result<Pack> {
    let root = Path::new(&root);
    Ok(pack_of(
        root,
        bundler::pack::add(root, &id, &new_files(files))?,
    ))
}

/// Takes the file `n` out of a pack. What it came to is kept, so it can come back for nothing.
pub fn remove_pack_file(root: String, id: String, n: i64) -> Result<Pack> {
    let root = Path::new(&root);
    Ok(pack_of(root, bundler::pack::remove(root, &id, n)?))
}

pub fn rename_pack(root: String, id: String, title: String) -> Result<Pack> {
    let root = Path::new(&root);
    Ok(pack_of(root, bundler::pack::rename(root, &id, &title)?))
}

/// Deletes the folder of a pack. Its bundle in the folder of bundles stays.
pub fn delete_pack(root: String, id: String) -> Result<()> {
    Ok(bundler::pack::delete(Path::new(&root), &id)?)
}

/// Does the files of a pack that are not done, with the data of builds in `data_dir` and the
/// OpenRouter key `api_key`. What each request costs goes in the user's log. An error of the stream
/// says why it stopped; the next run goes on from there.
#[allow(clippy::too_many_arguments)]
pub fn run_pack(
    user: &UserStore,
    root: String,
    id: String,
    content_db: String,
    data_dir: String,
    api_key: String,
    cancel: &BuildCancel,
    sink: StreamSink<BuildProgress>,
) -> Result<()> {
    let paths = bundler::pack::Paths {
        content_db: content_db.into(),
        data: bundler::data::ImportData(data_dir.into()),
    };
    let client = bundler::llm::Client::new(&api_key);
    let result = bundler::pack::run(
        Path::new(&root),
        &id,
        &paths,
        client,
        cancel.0.clone(),
        &|p| {
            let _ = sink.add(BuildProgress {
                stage: p.stage.into(),
                done: p.done,
                total: p.total,
            });
        },
        &|cost| {
            let time = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs() as i64);
            // The build goes on if the log fails: it only tells the user what was spent.
            let _ = user.lock().log_pack_request(time, &id, cost);
        },
    );
    if let Err(e) = result {
        let _ = sink.add_error(CoreError::from(e));
    }
    Ok(())
}

/// Builds the bundle of the files of a pack that are done, and gives how many sentences it has.
pub fn build_pack(root: String, id: String, now: i64) -> Result<u32> {
    Ok(bundler::pack::build(Path::new(&root), &id, now)?.1 as u32)
}

/// Puts the bundle of a pack in the folder `bundles`, or takes it out if the pack has no sentence,
/// and gives its path. The bundle must be detached.
pub fn install_pack(root: String, id: String, bundles: String) -> Result<String> {
    let path = bundler::pack::install(Path::new(&root), &id, Path::new(&bundles))?;
    Ok(path.to_string_lossy().into_owned())
}

/// The Jimaku entries whose names match `query`.
pub fn jimaku_search(key: String, query: String) -> Result<Vec<JimakuEntry>> {
    Ok(convert(bundler::jimaku::Jimaku::new(&key).search(&query)?))
}

/// The files of a Jimaku entry that can hold subtitles the app reads (.srt, .ass, .ssa, .zip).
pub fn jimaku_files(key: String, entry: i64) -> Result<Vec<JimakuFile>> {
    let mut files = bundler::jimaku::Jimaku::new(&key).files(entry as u64)?;
    files.retain(|f| {
        bundler::jimaku::is_subtitle(&f.name) || f.name.to_lowercase().ends_with(".zip")
    });
    Ok(convert(files))
}

/// How far the download of a file of Jimaku has come.
#[derive(Clone, Copy)]
pub enum DownloadState {
    Queued,
    Active,
    /// It waits for the rate limit of Jimaku.
    Waiting,
    Done,
}

/// How far the download of files of Jimaku has come.
pub struct JimakuProgress {
    /// The state of each file.
    pub states: Vec<DownloadState>,
    /// The bytes of the files so far.
    pub done: i64,
    /// The subtitle files, at the end.
    pub files: Option<Vec<SubtitleFile>>,
}

/// Downloads files of a Jimaku entry, and gives their subtitle files at the end: each file itself,
/// or those in a .zip.
pub fn jimaku_download(
    key: String,
    entry: i64,
    anilist_id: Option<i64>,
    files: Vec<JimakuFile>,
    cancel: &BuildCancel,
    sink: StreamSink<JimakuProgress>,
) -> Result<()> {
    use bundler::jimaku::{Jimaku, Progress};

    let files: Vec<bundler::jimaku::File> = files
        .into_iter()
        .map(|f| bundler::jimaku::File {
            name: f.name,
            url: f.url,
            size: f.size as u64,
        })
        .collect();
    let so_far = std::sync::Mutex::new(vec![(DownloadState::Queued, 0); files.len()]);
    let tell = |so_far: &[(DownloadState, u64)], files| {
        let _ = sink.add(JimakuProgress {
            states: so_far.iter().map(|f| f.0).collect(),
            done: so_far.iter().map(|f| f.1 as i64).sum(),
            files,
        });
    };
    let download = || -> std::result::Result<Vec<SubtitleFile>, bundler::Error> {
        let bodies = Jimaku::new(&key).download(&files, &cancel.0, &|i, p| {
            let mut so_far = so_far.lock().unwrap();
            so_far[i] = match p {
                Progress::Bytes(n) => (DownloadState::Active, n.min(files[i].size)),
                Progress::Waiting => (DownloadState::Waiting, so_far[i].1),
                Progress::Done => (DownloadState::Done, files[i].size),
            };
            tell(&so_far, None);
        })?;
        let mut out = Vec::new();
        for (file, bytes) in files.iter().zip(bodies) {
            for (name, text) in bundler::jimaku::subtitles(&file.name, &bytes)? {
                out.push(SubtitleFile {
                    name,
                    text,
                    jimaku_entry: Some(entry),
                    jimaku_file: Some(file.name.clone()),
                    anilist_id,
                });
            }
        }
        Ok(out)
    };
    match download() {
        Ok(files) => tell(&so_far.lock().unwrap(), Some(files)),
        Err(e) => {
            let _ = sink.add_error(CoreError::from(e));
        }
    }
    Ok(())
}

impl From<bundler::jimaku::Entry> for JimakuEntry {
    fn from(e: bundler::jimaku::Entry) -> Self {
        JimakuEntry {
            id: e.id as i64,
            name: e.name,
            japanese_name: e.japanese_name,
            english_name: e.english_name,
            anilist_id: e.anilist_id.map(i64::from),
        }
    }
}

impl From<bundler::jimaku::File> for JimakuFile {
    fn from(f: bundler::jimaku::File) -> Self {
        JimakuFile {
            name: f.name,
            url: f.url,
            size: f.size as i64,
        }
    }
}
