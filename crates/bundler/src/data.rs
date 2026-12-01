//! The data that a build needs and the app does not ship: SudachiDict (full), whose parse the
//! check and the cut are made for. The app downloads it on the first build.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use sha2::{Digest, Sha256};

use crate::Error;

/// SudachiDict full 20261015, the dictionary that the check and the cut are made with: the release
/// on GitHub; the archive on the CDN holds another build.
pub const SUDACHI_URL: &str = "https://github.com/WorksApplications/SudachiDict/releases/download/v20261015/sudachi-dictionary-20261015-full.zip";
pub const SUDACHI_SHA256: &str = "b38318ca26a444cd713a5a377a353308ef38c733c64cc0be905122527516c793";
const SUDACHI_ENTRY: &str = "sudachi-dictionary-20261015/system_full.dic";
pub const SUDACHI_FILE: &str = "system_full.dic";

/// The entries that the Tanaka index gives the words of Sudachi's parse (the index word table of
/// [`crate::entries`]).
pub const INDEX_WORDS: &str = include_str!("../data/index_words.tsv");

/// SudachiPy's configuration and resources.
const SUDACHI_RESOURCES: [(&str, &str); 4] = [
    (
        "sudachi.json",
        include_str!("../resources/sudachi/sudachi.json"),
    ),
    ("char.def", include_str!("../resources/sudachi/char.def")),
    ("unk.def", include_str!("../resources/sudachi/unk.def")),
    (
        "rewrite.def",
        include_str!("../resources/sudachi/rewrite.def"),
    ),
];

/// The folder of the data of imports.
pub struct ImportData(pub PathBuf);

/// How far a download has come: the file, and its bytes so far of how many (0 if not known).
#[derive(Clone, Debug)]
pub struct Download {
    pub file: String,
    pub done: u64,
    pub total: u64,
}

impl ImportData {
    pub fn sudachi(&self) -> PathBuf {
        self.0.join(SUDACHI_FILE)
    }

    /// The folder of Sudachi's configuration and resources, written there from the library.
    pub fn sudachi_resources(&self) -> Result<PathBuf, Error> {
        let dir = self.0.join("sudachi");
        std::fs::create_dir_all(&dir)?;
        for (name, text) in SUDACHI_RESOURCES {
            let path = dir.join(name);
            if std::fs::read_to_string(&path).ok().as_deref() != Some(text) {
                std::fs::write(path, text)?;
            }
        }
        Ok(dir)
    }

    /// Whether the data is there.
    pub fn ready(&self) -> bool {
        self.sudachi().exists()
    }

    /// Downloads what is not there. A download that stops leaves no file, so the next one starts
    /// again.
    pub fn download(&self, cancel: &AtomicBool, progress: &dyn Fn(Download)) -> Result<(), Error> {
        std::fs::create_dir_all(&self.0)?;
        let _lock = crate::lock(&self.0.join("lock"), cancel)?;
        if !self.sudachi().exists() {
            let zip = self.0.join("sudachi.zip.part");
            let hash = fetch(SUDACHI_URL, &zip, SUDACHI_FILE, cancel, progress)?;
            if hash != SUDACHI_SHA256 {
                let _ = std::fs::remove_file(&zip);
                return Err(Error::Data(format!(
                    "Downloaded dictionary is not what was expected (sha256 {hash})"
                )));
            }
            let tmp = self.0.join(format!("{SUDACHI_FILE}.part"));
            {
                let mut archive = zip::ZipArchive::new(std::fs::File::open(&zip)?)
                    .map_err(|e| Error::Data(format!("{e}")))?;
                let mut entry = archive
                    .by_name(SUDACHI_ENTRY)
                    .map_err(|e| Error::Data(format!("{e}")))?;
                let mut out = std::fs::File::create(&tmp)?;
                std::io::copy(&mut entry, &mut out)?;
                out.sync_all()?;
            }
            std::fs::rename(&tmp, self.sudachi())?;
            std::fs::remove_file(&zip)?;
        }
        Ok(())
    }
}

/// Downloads url to path, and gives its sha256.
fn fetch(
    url: &str,
    path: &Path,
    name: &str,
    cancel: &AtomicBool,
    progress: &dyn Fn(Download),
) -> Result<String, Error> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(30)))
        .user_agent("matsutake-bundler")
        .build()
        .into();
    let mut res = agent
        .get(url)
        .call()
        .map_err(|e| Error::Data(format!("{url}: {e}")))?;
    let total = res
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok()?.parse().ok())
        .unwrap_or(0);
    let mut body = res.body_mut().with_config().limit(u64::MAX).reader();
    let mut out = std::io::BufWriter::new(std::fs::File::create(path)?);
    let mut hash = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    let mut done = 0u64;
    let mut last = 0u64;
    loop {
        if cancel.load(Ordering::Relaxed) {
            drop(out);
            let _ = std::fs::remove_file(path);
            return Err(Error::Cancelled);
        }
        let n = body.read(&mut buf)?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n])?;
        hash.update(&buf[..n]);
        done += n as u64;
        if done - last >= 1 << 20 {
            last = done;
            progress(Download {
                file: name.to_owned(),
                done,
                total,
            });
        }
    }
    out.flush()?;
    progress(Download {
        file: name.to_owned(),
        done,
        total,
    });
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}
