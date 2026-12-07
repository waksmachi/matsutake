//! Subtitle files from Jimaku (https://jimaku.cc): its entries, their files, and the files
//! themselves. A request needs the user's Jimaku API key.

use std::io::Read;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{Error, Service};

const API: &str = "https://jimaku.cc/api";
/// The most bytes that a response can have.
const MAX_BODY: u64 = 64 * 1024 * 1024;
/// The most files that download at a time.
const PARALLEL: usize = 6;

/// An entry of Jimaku: a show, or a film.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub id: u64,
    pub name: String,
    #[serde(default)]
    pub japanese_name: Option<String>,
    #[serde(default)]
    pub english_name: Option<String>,
    /// The show on AniList, whose poster the pack shows.
    #[serde(default)]
    pub anilist_id: Option<u32>,
}

/// A file of an entry.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct File {
    pub name: String,
    pub url: String,
    pub size: u64,
}

/// How far the download of a file has come.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    /// The bytes so far: 0 when it starts.
    Bytes(u64),
    /// Jimaku's rate limit is reached, so the file waits.
    Waiting,
    Done,
}

/// What a request tells, and what stops it.
struct Watch<'a> {
    cancel: &'a AtomicBool,
    /// Whether another file of the download failed.
    failed: &'a AtomicBool,
    progress: &'a dyn Fn(Progress),
}

impl Watch<'_> {
    fn check(&self) -> Result<(), Error> {
        if self.cancel.load(Ordering::Relaxed) || self.failed.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        Ok(())
    }

    fn sleep(&self, seconds: f64) -> Result<(), Error> {
        (self.progress)(Progress::Waiting);
        let end = Instant::now() + Duration::from_secs_f64(seconds.clamp(0.0, 300.0));
        while Instant::now() < end {
            self.check()?;
            std::thread::sleep(Duration::from_millis(100));
        }
        Ok(())
    }
}

pub struct Jimaku {
    key: String,
    agent: ureq::Agent,
}

impl Jimaku {
    pub fn new(key: &str) -> Jimaku {
        let agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(120)))
            .user_agent("matsutake-bundler")
            .max_idle_connections_per_host(PARALLEL)
            .build()
            .into();
        Jimaku {
            key: key.to_owned(),
            agent,
        }
    }

    /// The body of a GET, waiting out the rate limit.
    fn get(&self, url: &str, watch: &Watch) -> Result<Vec<u8>, Error> {
        loop {
            watch.check()?;
            let mut res = self
                .agent
                .get(url)
                .header("Authorization", &self.key)
                .call()
                .map_err(|e| Error::Unreachable {
                    service: Service::Jimaku,
                    detail: e.to_string(),
                })?;
            let header = |n: &str| {
                res.headers()
                    .get(n)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.parse::<f64>().ok())
            };
            let status = res.status().as_u16();
            if status == 429 {
                let wait = header("x-ratelimit-reset-after")
                    .or(header("retry-after"))
                    .unwrap_or(5.0);
                watch.sleep(wait + 0.5)?;
                continue;
            }
            let remaining_zero = res
                .headers()
                .get("x-ratelimit-remaining")
                .and_then(|v| v.to_str().ok())
                == Some("0");
            let reset = header("x-ratelimit-reset-after").unwrap_or(1.0);
            let mut reader = res.body_mut().with_config().limit(MAX_BODY).reader();
            let mut body = Vec::new();
            let mut chunk = [0; 16 * 1024];
            loop {
                watch.check()?;
                let n = reader
                    .read(&mut chunk)
                    .map_err(|e| Error::Unreachable {
                    service: Service::Jimaku,
                    detail: e.to_string(),
                })?;
                if n == 0 {
                    break;
                }
                body.extend_from_slice(&chunk[..n]);
                if status == 200 {
                    (watch.progress)(Progress::Bytes(body.len() as u64));
                }
            }
            if status == 401 {
                return Err(Error::KeyRefused(Service::Jimaku));
            }
            if status != 200 {
                return Err(Error::Refused {
                    service: Service::Jimaku,
                    status,
                    detail: String::from_utf8_lossy(&body).chars().take(300).collect(),
                });
            }
            if remaining_zero {
                watch.sleep(reset + 0.5)?;
            }
            return Ok(body);
        }
    }

    fn json(&self, path: &str) -> Result<Value, Error> {
        let watch = Watch {
            cancel: &AtomicBool::new(false),
            failed: &AtomicBool::new(false),
            progress: &|_| {},
        };
        Ok(serde_json::from_slice(
            &self.get(&format!("{API}{path}"), &watch)?,
        )?)
    }

    /// The entries whose names match `query`.
    pub fn search(&self, query: &str) -> Result<Vec<Entry>, Error> {
        let q: String = url_escape(query);
        Ok(serde_json::from_value(
            self.json(&format!("/entries/search?anime=true&query={q}"))?,
        )?)
    }

    pub fn entry(&self, id: u64) -> Result<Value, Error> {
        self.json(&format!("/entries/{id}"))
    }

    pub fn files(&self, id: u64) -> Result<Vec<File>, Error> {
        Ok(serde_json::from_value(
            self.json(&format!("/entries/{id}/files"))?,
        )?)
    }

    /// The bytes of each file, some files at a time. `progress` hears of each file by its place in
    /// `files`. The first file that fails stops the others.
    pub fn download(
        &self,
        files: &[File],
        cancel: &AtomicBool,
        progress: &(dyn Fn(usize, Progress) + Sync),
    ) -> Result<Vec<Vec<u8>>, Error> {
        let next = AtomicUsize::new(0);
        let failed = AtomicBool::new(false);
        let first_error = Mutex::new(None);
        let bodies = Mutex::new(vec![Vec::new(); files.len()]);
        std::thread::scope(|s| {
            for _ in 0..files.len().min(PARALLEL) {
                s.spawn(|| {
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some(file) = files.get(i) else { break };
                        let watch = Watch {
                            cancel,
                            failed: &failed,
                            progress: &|p| progress(i, p),
                        };
                        let got = watch.check().and_then(|()| {
                            progress(i, Progress::Bytes(0));
                            self.get(&quote_path(&file.url), &watch)
                        });
                        match got {
                            Ok(body) => {
                                bodies.lock().unwrap()[i] = body;
                                progress(i, Progress::Done);
                            }
                            Err(e) => {
                                first_error.lock().unwrap().get_or_insert(e);
                                failed.store(true, Ordering::Relaxed);
                                break;
                            }
                        }
                    }
                });
            }
        });
        match first_error.into_inner().unwrap() {
            Some(e) => Err(e),
            None => Ok(bodies.into_inner().unwrap()),
        }
    }
}

/// The URL with its path percent-escaped anew: a file's URL may hold its name as it is.
fn quote_path(url: &str) -> String {
    let Some(scheme_end) = url.find("://") else {
        return url.to_owned();
    };
    let host_end = url[scheme_end + 3..]
        .find('/')
        .map_or(url.len(), |i| scheme_end + 3 + i);
    let (head, rest) = url.split_at(host_end);
    let (path, query) = rest
        .split_once('?')
        .map_or((rest, None), |(p, q)| (p, Some(q)));
    let bytes = path.as_bytes();
    let mut raw = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(h), Some(l)) = (hex(bytes[i + 1]), hex(bytes[i + 2]))
        {
            raw.push((h * 16 + l) as u8);
            i += 3;
            continue;
        }
        raw.push(bytes[i]);
        i += 1;
    }
    let quoted: String = raw
        .iter()
        .map(|&b| {
            if b.is_ascii_alphanumeric() || b"-_.~/".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect();
    format!(
        "{head}{quoted}{}",
        query.map(|q| format!("?{q}")).unwrap_or_default()
    )
}

/// A query string value, percent-escaped.
fn url_escape(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

/// Downloads the files of the entry whose names match the regular expression `matching` into
/// `out`, with entry.json and files.json beside them; a file already there with its size is not
/// downloaded again.
pub fn fetch(client: &Jimaku, entry: u64, out: &Path, matching: &str) -> Result<(), Error> {
    std::fs::create_dir_all(out)?;
    let meta = client.entry(entry)?;
    let files = client.files(entry)?;
    std::fs::write(out.join("entry.json"), serde_json::to_string_pretty(&meta)?)?;
    std::fs::write(
        out.join("files.json"),
        serde_json::to_string_pretty(&files)?,
    )?;
    let re = Regex::new(matching).map_err(|e| Error::Data(format!("{matching}: {e}")))?;
    let wanted: Vec<&File> = files.iter().filter(|f| re.is_match(&f.name)).collect();
    println!(
        "{} of {} files match {matching:?}:",
        wanted.len(),
        files.len()
    );
    let (mut got, mut skipped) = (0, 0);
    for f in wanted {
        let name = Path::new(&f.name)
            .file_name()
            .map(|n| n.to_owned())
            .unwrap_or_default();
        let dest = out.join(name);
        if dest.metadata().is_ok_and(|m| m.len() == f.size) {
            skipped += 1;
            continue;
        }
        let data = client
            .download(std::slice::from_ref(f), &AtomicBool::new(false), &|_, _| {})?
            .concat();
        std::fs::write(&dest, &data)?;
        got += 1;
        if data.len() as u64 != f.size {
            println!(
                "size differs: {} ({} bytes, listed {})",
                f.name,
                data.len(),
                f.size
            );
        }
    }
    println!(
        "{}: {got} downloaded, {skipped} already there, in {}",
        meta["name"].as_str().unwrap_or(""),
        out.display()
    );
    Ok(())
}

/// The text of a subtitle file: UTF-8 or UTF-16 (with its byte order mark), else Shift JIS, as old
/// Japanese files are. Bytes that are none of these give none.
pub fn decode(bytes: &[u8]) -> Option<String> {
    let utf16 = |rest: &[u8], unit: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = rest.as_chunks::<2>().0.iter().map(|c| unit(*c)).collect();
        String::from_utf16_lossy(&units)
    };
    Some(match bytes {
        [0xFF, 0xFE, rest @ ..] => utf16(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => utf16(rest, u16::from_be_bytes),
        _ => {
            let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
            match std::str::from_utf8(bytes) {
                Ok(s) => s.to_owned(),
                Err(_) => {
                    let (s, _, bad) = encoding_rs::SHIFT_JIS.decode(bytes);
                    if bad {
                        return None;
                    }
                    s.into_owned()
                }
            }
        }
    })
}

/// Whether the name is of a subtitle file that the bundler reads.
pub fn is_subtitle(name: &str) -> bool {
    let name = name.to_lowercase();
    [".srt", ".ass", ".ssa"].iter().any(|e| name.ends_with(e))
}

/// The most bytes of a subtitle file in an archive: a file that says more is no subtitle file.
const MAX_SUBTITLE: u64 = 32 << 20;

/// The subtitle files of a file, each as (name, text): the file itself, or those in a .zip.
pub fn subtitles(name: &str, bytes: &[u8]) -> Result<Vec<(String, String)>, Error> {
    let bad = |e: &dyn std::fmt::Display| Error::BadArchive {
        file: name.into(),
        detail: e.to_string(),
    };
    if is_subtitle(name) {
        let text = decode(bytes).ok_or_else(|| Error::NotText(base_name(name)))?;
        return Ok(vec![(base_name(name), text)]);
    }
    if !name.to_lowercase().ends_with(".zip") {
        return Ok(Vec::new());
    }
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| bad(&e))?;
    let mut out = Vec::new();
    for i in 0..archive.len() {
        let f = archive.by_index(i).map_err(|e| bad(&e))?;
        let inner = f.name().map_err(|e| bad(&e))?.into_owned();
        if !is_subtitle(&inner) || f.is_dir() {
            continue;
        }
        let mut data = Vec::new();
        std::io::Read::read_to_end(&mut std::io::Read::take(f, MAX_SUBTITLE), &mut data)?;
        out.push((
            base_name(&inner),
            decode(&data).ok_or_else(|| Error::NotText(base_name(&inner)))?,
        ));
    }
    out.sort();
    Ok(out)
}

fn base_name(path: &str) -> String {
    path.rsplit(['/', '\\']).next().unwrap_or(path).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_unicode_or_shift_jis() {
        let (sjis, _, _) = encoding_rs::SHIFT_JIS.encode("こんにちは");
        assert_eq!(decode(&sjis).unwrap(), "こんにちは");
        assert_eq!(decode("\u{feff}猫".as_bytes()).unwrap(), "猫");
        assert_eq!(decode(&[0xFF, 0xFE, 0x2B, 0x73]).unwrap(), "猫");
        assert!(decode(&[0x81, 0xFF, 0xFF]).is_none());
    }

    /// A server that answers the request of a path with the next of the responses for it, each after
    /// as many requests as `together` are there, and its address.
    fn serve(responses: Vec<(&'static str, Vec<Vec<u8>>)>, together: usize) -> String {
        use std::io::{BufRead, BufReader, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            let mut responses: std::collections::HashMap<_, _> = responses
                .into_iter()
                .map(|(path, r)| (path, r.into_iter()))
                .collect();
            let mut held = Vec::new();
            let mut open = false;
            for stream in listener.incoming() {
                let stream = stream.unwrap();
                let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
                let first = lines.next().unwrap().unwrap();
                while lines.next().is_some_and(|l| !l.unwrap().is_empty()) {}
                let path = first.split(' ').nth(1).unwrap().to_owned();
                let Some(response) = responses.get_mut(path.as_str()).and_then(|r| r.next()) else {
                    continue;
                };
                held.push((stream, response));
                open |= held.len() >= together;
                if open {
                    for (mut stream, response) in held.drain(..) {
                        let _ = stream.write_all(&response);
                    }
                }
            }
        });
        format!("http://{address}")
    }

    fn response(head: &str, body: &[u8]) -> Vec<u8> {
        let length = body.len();
        let mut out =
            format!("HTTP/1.1 {head}\r\nconnection: close\r\ncontent-length: {length}\r\n\r\n")
                .into_bytes();
        out.extend(body);
        out
    }

    fn file(server: &str, path: &str) -> File {
        File {
            name: path.into(),
            url: format!("{server}{path}"),
            size: 100_000,
        }
    }

    #[test]
    fn files_download_together_and_each_tells_how_far_it_has_come() {
        let body = |c| vec![c; 100_000];
        let limited = "429 Too Many Requests\r\nx-ratelimit-reset-after: 0";
        let server = serve(
            vec![
                (
                    "/a",
                    vec![response(limited, b""), response("200 OK", &body(b'a'))],
                ),
                ("/b", vec![response("200 OK", &body(b'b'))]),
                ("/c", vec![response("200 OK", &body(b'c'))]),
            ],
            3,
        );
        let heard = Mutex::new(Vec::new());
        let got = Jimaku::new("key")
            .download(
                &["/a", "/b", "/c"].map(|p| file(&server, p)),
                &AtomicBool::new(false),
                &|i, p| heard.lock().unwrap().push((i, p)),
            )
            .unwrap();
        assert_eq!(got, (*b"abc").map(body));
        let heard = heard.into_inner().unwrap();
        for i in 0..3 {
            let of: Vec<Progress> = heard.iter().filter(|h| h.0 == i).map(|h| h.1).collect();
            assert_eq!(of[0], Progress::Bytes(0));
            assert_eq!(of.last(), Some(&Progress::Done));
            assert_eq!(of[of.len() - 2], Progress::Bytes(100_000));
            assert_eq!(of.contains(&Progress::Waiting), i == 0);
        }
    }

    #[test]
    fn a_download_stops_when_it_is_cancelled_and_when_a_file_fails() {
        let server = serve(vec![("/a", vec![response("200 OK", &[b'a'; 100_000])])], 1);
        let cancel = AtomicBool::new(false);
        let stopped = Jimaku::new("key").download(&[file(&server, "/a")], &cancel, &|_, _| {
            cancel.store(true, Ordering::Relaxed)
        });
        assert!(matches!(stopped, Err(Error::Cancelled)));

        let server = serve(
            vec![("/a", vec![response("404 Not Found", b"gone"); 20])],
            1,
        );
        let files: Vec<File> = (0..20).map(|_| file(&server, "/a")).collect();
        let started = AtomicUsize::new(0);
        let error = Jimaku::new("key")
            .download(&files, &AtomicBool::new(false), &|_, _| {
                started.fetch_add(1, Ordering::Relaxed);
            })
            .unwrap_err();
        assert!(error.to_string().contains("404"), "{error}");
        assert!(started.into_inner() <= PARALLEL);
    }
}
