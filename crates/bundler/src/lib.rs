//! The bundler: Japanese text into a sentence bundle.

pub mod adapters;
pub mod anilist;
pub mod ass;
pub mod data;
pub mod dictcheck;
pub mod entries;
pub mod furigana;
pub mod jimaku;
pub mod join;
pub mod link;
pub mod llm;
pub mod numbers;
pub mod pack;
pub mod prompts;
pub mod sentences;
pub mod stages;
pub mod sudachi;
pub mod text;
pub mod verdict;
pub mod words;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("sudachi: {0}")]
    Sudachi(#[from] ::sudachi::error::SudachiError),
    #[error("sudachi config: {0}")]
    SudachiConfig(#[from] ::sudachi::config::ConfigError),
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Json(#[from] serde_json::Error),
    /// Data of the bundler that is not as it should be, or a mistake of the command line.
    #[error("{0}")]
    Data(String),
    #[error("cancelled")]
    Cancelled,
    #[error("sqlite: {0}")]
    Sql(#[from] rusqlite::Error),

    // The errors that a user meets in the app, which names each in its own copy. These messages
    // are those of the command line.
    #[error("There is no content pack {0}")]
    NoPack(String),
    #[error("This pack has no show {0}")]
    NoShow(u32),
    #[error("{0} has no Japanese captions")]
    NoJapanese(String),
    #[error("{0} has too many captions")]
    TooManyCaptions(String),
    /// A subtitle file whose text is neither Unicode nor Shift JIS.
    #[error("{0}: its text is neither Unicode nor Shift JIS")]
    NotText(String),
    #[error("{file}: {detail}")]
    BadArchive { file: String, detail: String },
    #[error("Could not reach {service}: {detail}")]
    Unreachable { service: Service, detail: String },
    #[error("{0} did not accept your key")]
    KeyRefused(Service),
    #[error("Your OpenRouter credit ran out")]
    NoCredit,
    /// A request that the service refused, with what it said.
    #[error("{service}: {detail} ({status})")]
    Refused {
        service: Service,
        status: u16,
        detail: String,
    },
    #[error("OpenRouter gave no answer")]
    NoAnswer,
    #[error("AniList has no cover of {0}")]
    NoCover(u32),
    /// The download of the dictionaries of builds failed.
    #[error("Could not download the dictionary: {0}")]
    DownloadFailed(String),
    #[error("The downloaded dictionary is not what was expected: {0}")]
    BadDownload(String),
}

/// A service on the web that the bundler asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Service {
    Jimaku,
    OpenRouter,
    AniList,
}

impl std::fmt::Display for Service {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(match self {
            Service::Jimaku => "Jimaku",
            Service::OpenRouter => "OpenRouter",
            Service::AniList => "AniList",
        })
    }
}

/// Locks the file, which need not exist, once nothing else has it locked, in this process or another.
/// The lock ends with the file.
pub(crate) fn lock(
    path: &std::path::Path,
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<std::fs::File, Error> {
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(std::fs::TryLockError::Error(e)) => return Err(e.into()),
            Err(std::fs::TryLockError::WouldBlock) => {}
        }
        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}
