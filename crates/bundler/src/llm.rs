//! Prompts to a model through OpenRouter: the live API, a few prompts at once ([`live`]), or the
//! Batch API, in chunks, as the credit allows ([`Batch`]).
//!
//! A live run keeps each answer in `folder/KEY.json`, and a key with an answer there is not sent
//! again. A batch lives in a folder: `chunk_NNN/batch.json` once a chunk is submitted,
//! `results.json` once it is done, and `log.txt`. Running it again resumes it: a chunk with results
//! is not sent again. OpenRouter holds the cost of a batch as if every request used its whole output
//! cap, so a chunk waits until the credit covers its hold.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};

use crate::{Error, Service};

pub const API: &str = "https://openrouter.ai/api/v1";
const CHUNK: usize = 1000;
const USER_AGENT: &str = "matsutake-bundler";

/// A model, its output cap, and its reasoning effort.
#[derive(Clone, Copy, Debug)]
pub struct Model {
    pub id: &'static str,
    pub cap: u32,
    pub effort: Option<&'static str>,
}

pub const FIRST: Model = Model {
    id: "openai/gpt-6-luna",
    cap: 750,
    effort: None,
};
pub const SECOND: Model = Model {
    id: "openai/gpt-6.1-sol",
    cap: 300,
    effort: None,
};
pub const TRANSLATOR: Model = Model {
    id: "openai/gpt-6-luna",
    cap: 750,
    effort: None,
};
pub const NAMER: Model = Model {
    id: "openai/gpt-6-luna",
    cap: 1000,
    effort: None,
};
/// It reasons at length over 40 captions.
pub const JOINER: Model = Model {
    id: "openai/gpt-6-luna",
    cap: 12000,
    effort: None,
};

/// The answer of a model's response, unless the output cap cut it off (or keep_cut).
fn answer_of(choice: &Value, keep_cut: bool) -> Option<String> {
    let text = choice["message"]["content"]
        .as_str()
        .unwrap_or("")
        .to_owned();
    (keep_cut || (!text.trim().is_empty() && choice["finish_reason"].as_str() != Some("length")))
        .then_some(text)
}

/// A client of OpenRouter with the key `key`.
pub struct Client {
    key: String,
    agent: ureq::Agent,
    cancel: Arc<AtomicBool>,
    api: String,
}

impl Client {
    pub fn new(key: &str) -> Client {
        let agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(600)))
            .user_agent(USER_AGENT)
            .build()
            .into();
        Client {
            key: key.to_owned(),
            agent,
            cancel: Arc::new(AtomicBool::new(false)),
            api: API.to_owned(),
        }
    }

    /// The client of another server than OpenRouter, for tests.
    pub fn with_api(self, api: &str) -> Client {
        Client {
            api: api.to_owned(),
            ..self
        }
    }

    /// The client, which sends no more requests once `cancel` is set.
    pub fn with_cancel(self, cancel: Arc<AtomicBool>) -> Client {
        Client { cancel, ..self }
    }

    /// A tenth of a second, the unit of the waits (a moment in tests).
    fn tick(&self) -> Duration {
        Duration::from_millis(if cfg!(test) { 1 } else { 100 })
    }

    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    /// (status, body) of a request; status 0 for trouble on the network, which is worth trying again.
    pub fn call(&self, method: &str, path: &str, body: Option<&Value>) -> (u16, Value) {
        let url = format!("{}{path}", self.api);
        let auth = format!("Bearer {}", self.key);
        let res = match (method, body) {
            ("POST", Some(b)) => self
                .agent
                .post(&url)
                .header("Authorization", &auth)
                .send_json(b),
            _ => self.agent.get(&url).header("Authorization", &auth).call(),
        };
        match res {
            Ok(mut r) => {
                let status = r.status().as_u16();
                let text = r.body_mut().read_to_string().unwrap_or_default();
                let v = serde_json::from_str(&text).unwrap_or_else(
                    |_| json!({"error": text.chars().take(1000).collect::<String>()}),
                );
                (status, v)
            }
            Err(e) => (0, json!({"error": e.to_string()})),
        }
    }

    /// The credit left, in dollars.
    pub fn credit(&self) -> Option<f64> {
        let (st, v) = self.call("GET", "/credits", None);
        (st == 200).then(|| {
            v["data"]["total_credits"].as_f64().unwrap_or(0.0)
                - v["data"]["total_usage"].as_f64().unwrap_or(0.0)
        })
    }
}

/// The name of the file of a key's answer. A key can have a colon, which Windows does not allow.
fn file_name(key: &str) -> String {
    let key = if cfg!(windows) {
        key.replace(':', "~")
    } else {
        key.to_owned()
    };
    format!("{key}.json")
}

fn file_key(name: &str) -> Option<String> {
    let key = name.strip_suffix(".json")?;
    Some(if cfg!(windows) {
        key.replace('~', ":")
    } else {
        key.to_owned()
    })
}

/// What a live run got: each key's answer, and what the new responses cost.
pub struct Answers {
    pub answers: BTreeMap<String, String>,
    pub cost: f64,
    pub asked: usize,
}

/// How often a request that failed on the way is sent, in all, and the seconds before each repeat.
const WAITS: [u64; 3] = [2, 6, 15];

/// What a response of the live API means.
enum Response {
    /// An answer, to keep.
    Answer,
    /// No answer to this prompt, and asking again gives none: the output cap cut it off, it is
    /// empty, or the provider refused the prompt.
    None,
    /// Trouble that can pass: the network, the rate limit, or the provider.
    Trouble(Error),
    /// Every request would fail the same way: the key, the credit, or the model.
    Fatal(Error),
}

fn response(status: u16, res: &Value) -> Response {
    let message = || {
        res["error"]["message"]
            .as_str()
            .or(res["error"].as_str())
            .map(|m| m.chars().take(300).collect::<String>())
            .unwrap_or_default()
    };
    let refused = || Error::Refused {
        service: Service::OpenRouter,
        status,
        detail: message(),
    };
    match status {
        200 if res["error"].is_null() => {
            let choice = &res["choices"][0];
            let content = choice["message"]["content"].as_str().unwrap_or("");
            if choice.is_null() {
                Response::Trouble(Error::NoAnswer)
            } else if choice["finish_reason"].as_str() == Some("length")
                || content.trim().is_empty()
            {
                Response::None
            } else {
                Response::Answer
            }
        }
        // moderation says which of its rules the prompt broke
        403 if !res["error"]["metadata"]["reasons"].is_null() => Response::None,
        401 => Response::Fatal(Error::KeyRefused(Service::OpenRouter)),
        402 => Response::Fatal(Error::NoCredit),
        0 => Response::Trouble(Error::Unreachable {
            service: Service::OpenRouter,
            detail: message(),
        }),
        200 | 408 | 429 | 500.. => Response::Trouble(refused()),
        _ => Response::Fatal(refused()),
    }
}

/// The answers of `items` ({key: prompt}) from `model` through the live API, a few at once. Each
/// answer is kept in folder/KEY.json, and a key with an answer there is not sent again. An answer
/// that the output cap cut off is not kept, so a run with a bigger cap asks again. `progress` hears
/// what each response cost, with its key: a response that is no answer costs too. A request that
/// fails stops the run with an error, once the requests on their way are done; what was answered
/// is kept.
pub fn live(
    client: &Client,
    folder: &Path,
    model: Model,
    items: &BTreeMap<String, String>,
    workers: usize,
    progress: &(dyn Fn(&str, f64) + Sync),
) -> Result<Answers, Error> {
    std::fs::create_dir_all(folder)?;
    let keys: Vec<&String> = items.keys().collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let stop = AtomicBool::new(false);
    let failed: Mutex<Option<Error>> = Mutex::new(None);
    let got: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());
    let spent: Mutex<(f64, usize)> = Mutex::new((0.0, 0));
    let halted = || stop.load(Ordering::Relaxed) || client.cancelled();
    let ask = |k: &str| -> Result<Option<String>, Error> {
        let path = folder.join(file_name(k));
        if let Ok(text) = std::fs::read_to_string(&path)
            && let Ok(v) = serde_json::from_str::<Value>(&text)
        {
            return Ok(answer_of(&v["choices"][0], false));
        }
        let mut body = json!({
            "model": model.id,
            "messages": [{"role": "user", "content": items[k]}],
            "max_tokens": model.cap,
            "usage": {"include": true},
        });
        if let Some(e) = model.effort {
            body["reasoning"] = json!({"effort": e});
        }
        let mut waits = WAITS.iter();
        loop {
            let (status, res) = client.call("POST", "/chat/completions", Some(&body));
            let cost = res["usage"]["cost"].as_f64().unwrap_or(0.0);
            if cost > 0.0 || status == 200 {
                let mut s = spent.lock().unwrap();
                *s = (s.0 + cost, s.1 + 1);
                drop(s);
                progress(k, cost);
            }
            match response(status, &res) {
                Response::Answer => {
                    let tmp = path.with_extension("json.tmp");
                    std::fs::write(&tmp, serde_json::to_string(&res)?)?;
                    std::fs::rename(tmp, &path)?;
                    return Ok(answer_of(&res["choices"][0], false));
                }
                Response::None => return Ok(None),
                Response::Fatal(e) => return Err(e),
                Response::Trouble(e) => {
                    let Some(wait) = waits.next() else {
                        return Err(e);
                    };
                    for _ in 0..wait * 10 {
                        if halted() {
                            return Ok(None);
                        }
                        std::thread::sleep(client.tick());
                    }
                }
            }
        }
    };
    std::thread::scope(|s| {
        for _ in 0..workers.max(1).min(keys.len().max(1)) {
            s.spawn(|| {
                while !halted() {
                    let Some(k) = keys.get(next.fetch_add(1, Ordering::Relaxed)) else {
                        break;
                    };
                    match ask(k) {
                        Ok(Some(a)) => {
                            got.lock().unwrap().insert((*k).clone(), a);
                        }
                        Ok(None) => {}
                        Err(e) => {
                            stop.store(true, Ordering::Relaxed);
                            failed.lock().unwrap().get_or_insert(e);
                        }
                    }
                }
            });
        }
    });
    if client.cancelled() {
        return Err(Error::Cancelled);
    }
    if let Some(e) = failed.into_inner().unwrap() {
        return Err(e);
    }
    let (cost, asked) = spent.into_inner().unwrap();
    Ok(Answers {
        answers: got.into_inner().unwrap(),
        cost,
        asked,
    })
}

/// Whether the folder has an answer of the key.
pub fn answered(folder: &Path, key: &str) -> bool {
    folder.join(file_name(key)).exists()
}

/// {key: the text of the answer} of a folder: the live answers in it (KEY.json) and the done
/// chunks of its batches. An answer that the output cap cut off is no answer, unless keep_cut.
pub fn folder_answers(folder: &Path, keep_cut: bool) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let Ok(dir) = std::fs::read_dir(folder) else {
        return out;
    };
    let mut names: Vec<String> = dir
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .collect();
    names.sort();
    let read = |p: PathBuf| -> Option<Value> {
        serde_json::from_str(&std::fs::read_to_string(p).ok()?).ok()
    };
    for name in names {
        let d = folder.join(&name);
        if let Some(key) = file_key(&name) {
            if let Some(v) = read(d)
                && let Some(a) = answer_of(&v["choices"][0], keep_cut)
            {
                out.insert(key, a);
            }
        } else if name.starts_with("chunk_")
            && let (Some(meta), Some(results)) =
                (read(d.join("batch.json")), read(d.join("results.json")))
        {
            for x in results["results"].as_array().into_iter().flatten() {
                let Some(key) = x["custom_id"]
                    .as_str()
                    .and_then(|c| meta["ids"][c].as_str())
                else {
                    continue;
                };
                if let Some(a) = answer_of(&x["response"]["body"]["choices"][0], keep_cut) {
                    out.insert(key.to_owned(), a);
                }
            }
        }
    }
    out
}

/// The prompts `items` ({key: prompt}) to `model` through the Batch API, in `folder`.
pub struct Batch<'a> {
    client: &'a Client,
    folder: PathBuf,
    model: Model,
    chunks: Vec<BTreeMap<String, String>>,
    /// Stop submitting past this spend, in dollars.
    budget: Option<f64>,
}

impl<'a> Batch<'a> {
    pub fn new(
        client: &'a Client,
        folder: &Path,
        model: Model,
        items: &BTreeMap<String, String>,
        budget: Option<f64>,
    ) -> Result<Batch<'a>, Error> {
        std::fs::create_dir_all(folder)?;
        let keys: Vec<&String> = items.keys().collect();
        let chunks = keys
            .chunks(CHUNK)
            .map(|c| {
                c.iter()
                    .map(|k| ((*k).clone(), items[*k].clone()))
                    .collect()
            })
            .collect();
        Ok(Batch {
            client,
            folder: folder.to_owned(),
            model,
            chunks,
            budget,
        })
    }

    fn log(&self, msg: &str) {
        let line = format!("{} {msg}", time_label());
        println!("{line}");
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.folder.join("log.txt"))
        {
            let _ = writeln!(f, "{line}");
        }
    }

    fn chunk_dir(&self, i: usize) -> PathBuf {
        self.folder.join(format!("chunk_{i:03}"))
    }

    /// What the done chunks cost.
    pub fn spent(&self) -> f64 {
        (0..self.chunks.len())
            .filter_map(|i| {
                serde_json::from_str::<Value>(
                    &std::fs::read_to_string(self.chunk_dir(i).join("results.json")).ok()?,
                )
                .ok()
            })
            .map(|v| v["usage"]["cost"].as_f64().unwrap_or(0.0))
            .sum()
    }

    /// Submits the chunks as the credit and the budget allow, and waits until each is done.
    pub fn run(&self, poll: Duration) -> Result<(), Error> {
        let (_, models) = self.client.call("GET", "/models", None);
        let batch_id = format!("{}:batch", self.model.id);
        let price = models["data"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|m| m["id"].as_str() == Some(&batch_id))
            .map(|m| m["pricing"].clone())
            .ok_or_else(|| Error::Data(format!("no batch price of {}", self.model.id)))?;
        let num = |v: &Value| {
            v.as_str()
                .and_then(|s| s.parse::<f64>().ok())
                .or(v.as_f64())
                .unwrap_or(0.0)
        };
        let per_row =
            300.0 * num(&price["prompt"]) + self.model.cap as f64 * num(&price["completion"]);
        self.log(&format!(
            "start: {}, {} prompts in {} chunks",
            self.model.id,
            self.chunks.iter().map(|c| c.len()).sum::<usize>(),
            self.chunks.len()
        ));
        loop {
            let (mut pending, mut blocked) = (0, false);
            for (i, items) in self.chunks.iter().enumerate() {
                let d = self.chunk_dir(i);
                let meta_path = d.join("batch.json");
                if d.join("results.json").exists() {
                    continue;
                }
                pending += 1;
                if let Ok(text) = std::fs::read_to_string(&meta_path) {
                    let meta: Value = serde_json::from_str(&text)?;
                    let (st, res) = self.client.call(
                        "GET",
                        &format!("/batches/{}", meta["id"].as_str().unwrap_or("")),
                        None,
                    );
                    let status = if st == 200 {
                        res["status"].as_str().unwrap_or("").to_owned()
                    } else {
                        format!("http {st}")
                    };
                    match status.as_str() {
                        "completed" => {
                            std::fs::write(d.join("results.json"), serde_json::to_string(&res)?)?;
                            self.log(&format!("done chunk {i:03}, cost {}", res["usage"]["cost"]));
                        }
                        "failed" | "expired" | "cancelled" => {
                            self.log(&format!(
                                "{status} chunk {i:03}: {}; sending again",
                                res["error"]
                            ));
                            let now = std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .map_or(0, |d| d.as_secs());
                            std::fs::rename(
                                &meta_path,
                                d.join(format!("batch_{status}_{now}.json")),
                            )?;
                        }
                        _ => {}
                    }
                    continue;
                }
                if blocked {
                    continue;
                }
                if let Some(b) = self.budget
                    && self.spent() >= b
                {
                    blocked = true;
                    self.log(&format!(
                        "budget of ${b:.2} reached; not sending chunk {i:03}"
                    ));
                    continue;
                }
                let avail = self.client.credit().unwrap_or(0.0);
                let need = per_row * items.len() as f64;
                if avail < need * 1.02 {
                    blocked = true;
                    self.log(&format!(
                        "waiting: chunk {i:03} needs a hold of ${need:.2}; available ${avail:.2}"
                    ));
                    continue;
                }
                let ids: BTreeMap<String, String> = items
                    .keys()
                    .enumerate()
                    .map(|(j, k)| (format!("r{j:04}"), k.clone()))
                    .collect();
                let requests: Vec<Value> = ids
                    .iter()
                    .map(|(cid, k)| {
                        let mut body = json!({"messages": [{"role": "user", "content": items[k]}], "max_tokens": self.model.cap});
                        if let Some(e) = self.model.effort {
                            body["reasoning"] = json!({"effort": e});
                        }
                        json!({"custom_id": cid, "body": body})
                    })
                    .collect();
                let body = json!({"endpoint": "/v1/chat/completions", "model": self.model.id, "completion_window": "24h", "requests": requests});
                let (st, res) = self.client.call("POST", "/batches", Some(&body));
                if st == 200 || st == 202 {
                    std::fs::create_dir_all(&d)?;
                    let now = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map_or(0.0, |d| d.as_secs_f64());
                    let meta = json!({"id": res["id"], "model": self.model.id, "cap": self.model.cap, "effort": self.model.effort, "ids": ids, "submitted": now});
                    std::fs::write(&meta_path, serde_json::to_string(&meta)?)?;
                    self.log(&format!(
                        "submitted chunk {i:03} ({} prompts) {}",
                        items.len(),
                        res["id"]
                    ));
                    std::thread::sleep(Duration::from_secs(2)); // let OpenRouter record the hold
                } else {
                    blocked = true;
                    self.log(&format!(
                        "waiting: chunk {i:03} refused, http {st}: {}",
                        res["error"]
                            .to_string()
                            .chars()
                            .take(160)
                            .collect::<String>()
                    ));
                }
            }
            if pending == 0 {
                self.log(&format!("all done, cost ${:.4}", self.spent()));
                return Ok(());
            }
            std::thread::sleep(poll);
        }
    }

    /// {key: the text of the answer} of the chunks that are done.
    pub fn answers(&self) -> BTreeMap<String, String> {
        folder_answers(&self.folder, false)
    }
}

fn time_label() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    format!("t+{secs}")
}

/// The first line of a model's answer, without a 読み： label.
pub fn clean_reading(text: &str) -> String {
    let Some(line) = text.trim().lines().map(str::trim).find(|l| !l.is_empty()) else {
        return String::new();
    };
    for label in ["読み：", "読み:"] {
        if let Some(rest) = line.strip_prefix(label) {
            return rest.trim().to_owned();
        }
    }
    line.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::sync::atomic::AtomicUsize;

    /// A server that gives the responses in turn, the last one for ever, and counts the requests.
    fn server(responses: Vec<(u16, Value)>) -> (String, Arc<AtomicUsize>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let count = Arc::new(AtomicUsize::new(0));
        let seen = count.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut head = Vec::new();
                let mut byte = [0u8; 1];
                while !head.ends_with(b"\r\n\r\n") && stream.read(&mut byte).unwrap_or(0) == 1 {
                    head.push(byte[0]);
                }
                let head = String::from_utf8_lossy(&head).to_lowercase();
                let length = head
                    .lines()
                    .find_map(|l| l.strip_prefix("content-length:")?.trim().parse().ok())
                    .unwrap_or(0);
                let mut body = vec![0u8; length];
                let _ = stream.read_exact(&mut body);
                let n = seen.fetch_add(1, Ordering::SeqCst);
                let (status, v) = &responses[n.min(responses.len() - 1)];
                let text = v.to_string();
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
                    text.len()
                );
            }
        });
        (url, count)
    }

    fn answer(text: &str, finish: &str) -> Value {
        json!({"choices": [{"message": {"content": text}, "finish_reason": finish}], "usage": {"cost": 0.5}})
    }

    struct Run {
        result: Result<Answers, Error>,
        requests: usize,
        cost: f64,
        dir: tempfile::TempDir,
    }

    fn run(responses: Vec<(u16, Value)>, keys: &[&str]) -> Run {
        let (url, count) = server(responses);
        let dir = tempfile::tempdir().unwrap();
        let client = Client::new("k").with_api(&url);
        let items = keys
            .iter()
            .map(|k| ((*k).to_owned(), "p".to_owned()))
            .collect();
        let cost = Mutex::new(0.0);
        let result = live(&client, dir.path(), FIRST, &items, 1, &|_, c| {
            *cost.lock().unwrap() += c
        });
        Run {
            result,
            requests: count.load(Ordering::SeqCst),
            cost: cost.into_inner().unwrap(),
            dir,
        }
    }

    #[test]
    fn a_bad_key_or_no_credit_stops_at_once() {
        for status in [401, 402, 404] {
            let r = run(
                vec![(status, json!({"error": {"message": "no"}}))],
                &["a", "b", "c"],
            );
            assert!(matches!(
                r.result,
                Err(Error::KeyRefused(_) | Error::NoCredit | Error::Refused { .. })
            ));
            assert_eq!(r.requests, 1);
        }
    }

    #[test]
    fn trouble_is_tried_again_and_then_stops_with_what_was_answered_kept() {
        let r = run(vec![(503, json!({})), (200, answer("x", "stop"))], &["a"]);
        assert_eq!(r.result.unwrap().answers["a"], "x");
        let r = run(
            vec![(200, answer("x", "stop")), (500, json!({}))],
            &["a", "b", "c"],
        );
        assert!(matches!(r.result, Err(Error::Refused { .. })));
        assert_eq!(r.requests, 1 + 1 + WAITS.len());
        assert!(r.dir.path().join("a.json").exists());
    }

    #[test]
    fn a_prompt_with_no_answer_does_not_stop_the_others_and_its_cost_counts() {
        let refused = json!({"error": {"message": "flagged", "metadata": {"reasons": ["x"]}}});
        let r = run(
            vec![
                (200, answer("cut", "length")),
                (403, refused),
                (200, answer("x", "stop")),
            ],
            &["a", "b", "c"],
        );
        let got = r.result.unwrap();
        assert_eq!(got.answers.keys().collect::<Vec<_>>(), ["c"]);
        assert_eq!((r.cost, got.cost), (1.0, 1.0));
        assert!(!r.dir.path().join("a.json").exists());
    }

    #[test]
    fn a_key_past_its_limit_stops() {
        let r = run(
            vec![(403, json!({"error": {"message": "Key limit exceeded"}}))],
            &["a", "b"],
        );
        assert!(matches!(r.result, Err(Error::Refused { .. })));
        assert_eq!(r.requests, 1);
    }
}
