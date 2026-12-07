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
    #[error("{0}")]
    Data(String),
    /// A request that failed, as the user can read it.
    #[error("{0}")]
    Request(String),
    #[error("cancelled")]
    Cancelled,
    #[error("sqlite: {0}")]
    Sql(#[from] rusqlite::Error),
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
