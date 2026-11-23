"""Prompts to a model through OpenRouter: the Batch API, in chunks, as the credit allows, or
the live API for a few prompts (`live`).

A run lives in a folder: `chunk_NNN/batch.json` once a chunk is submitted, `results.json` once it
is done, and `log.txt`. Running it again resumes it: a chunk with results is not sent again.
OpenRouter holds the cost of a batch as if every request used its whole output cap, so a chunk
waits until the credit covers its hold.
"""
import json
import os
import time
import urllib.error
import urllib.request

API = "https://openrouter.ai/api/v1"
CHUNK = 1000

READING_PROMPT = """次の日本語の文章について、文脈に合う読みを文全体にわたってカタカナで出力してください。
- 入力の内容を省略、要約、言い換えしないでください。
- 数字や英字も、文脈に合う読みへ変換してください。
- 助詞の「は」と「へ」は、発音どおり「ワ」と「エ」にしてください。
- 読み以外の説明や注釈は出力しないでください。
例：
文章：今日は、晴れです。
読み：キョウワ、ハレデス。
文章：{text}
読み："""


TRANSLATION_PROMPT = """Translate this Japanese sentence into English for a learner who reads the two side by side and wants to see what the Japanese actually says.

- Stay as close to the Japanese as natural English allows. Keep the meanings of its words, its subject and object, its tense and negation, and how certain or polite it sounds where English can show it. Follow the Japanese order of ideas when English can.
- Add nothing the Japanese does not say, and leave nothing out. Where English needs a word that the Japanese leaves unsaid, such as a subject or object, supply the most likely one.
- Where a word-for-word rendering of an idiom, set phrase or proverb would mislead or make no sense, translate its meaning instead.
- Write English, not a gloss: no slashes, notes or alternatives.
{names}- Output only the translation, on one line.

Japanese: {sentence}
{genders}English:"""

# The rule of the translation prompt for a sentence with its proper names marked.
NAMES_RULE = "- Words between ［ and ］ are proper names: what a person, place, group or work is called. Translate each as a name, never as what its words mean: use its usual English form where it has one (［イギリス］ → Britain, ［日本］ → Japan, ［ジョン］ → John), and romanize it otherwise (［ひとり］ → Hitori). Leave out the brackets. Where English needs a pronoun for a person named in the sentence, use the one that fits the gender given for them.\n"

CAST_PROMPT = """Below are lines from the Japanese subtitles of a show, each with the proper name ［{name}］ marked, and who says the line where the subtitles say.

{lines}

What is ［{name}］? Answer with one word: female or male, for a person or animal whose sex the lines or the name make clear; person, for a person whose sex they do not make clear; other, for anything else (a place, group, work, or product)."""

NAMES_PROMPT = """Mark the proper names in a line of the Japanese subtitles of a show.

A proper name is what something is called, not what it is. It was given to one particular person, animal, group, place, organization, product or work, and it refers to that one bearer whatever its words might mean. Ordinary words describe or classify: they say what a thing is like, and would fit anything else like it, even when the line uses them about one thing.

The lines around it show who and what is being talked about.

Before:
{before}

Line:
{line}

After:
{after}

Output only the line, copied exactly, with each proper name in it between ［ and ］."""


def api_key(env):
    with open(env) as f:
        for line in f:
            if line.startswith("OPENROUTER_API_KEY="):
                return line.split("=", 1)[1].strip().strip('"')
    raise SystemExit(f"no OPENROUTER_API_KEY in {env}")


def call(key, method, path, body=None, timeout=300):
    req = urllib.request.Request(
        API + path, method=method,
        data=json.dumps(body, ensure_ascii=False).encode() if body is not None else None,
        headers={"Authorization": "Bearer " + key, "Content-Type": "application/json"})
    try:
        with urllib.request.urlopen(req, timeout=timeout) as r:
            return r.status, json.loads(r.read())
    except urllib.error.HTTPError as e:
        return e.code, {"error": e.read().decode(errors="replace")[:1000]}
    except Exception as e:                                  # network trouble: try again later
        return 0, {"error": repr(e)[:300]}


def clean_reading(text):
    """The first line of a model's answer, without a 読み： label."""
    lines = [line.strip() for line in (text or "").strip().splitlines() if line.strip()]
    if not lines:
        return ""
    line = lines[0]
    for label in ("読み：", "読み:"):
        if line.startswith(label):
            line = line[len(label):].strip()
    return line


def live(env, folder, model, items, cap, effort=None, workers=12):
    """{key: answer} of prompts sent to the live API at once, not through a batch: for a few
    prompts whose answers are wanted now. Each answer is kept in folder/KEY.json, and a key
    with an answer there is not sent again."""
    from concurrent.futures import ThreadPoolExecutor
    os.makedirs(folder, exist_ok=True)
    key = api_key(env)
    path = lambda k: os.path.join(folder, f"{k}.json")

    def ask(k):
        if os.path.exists(path(k)):
            return k, dict(json.load(open(path(k))), cached=True)
        body = {"model": model, "messages": [{"role": "user", "content": items[k]}], "max_tokens": cap,
                "usage": {"include": True}, **({"reasoning": {"effort": effort}} if effort else {})}
        for attempt in range(3):
            st, res = call(key, "POST", "/chat/completions", body)
            choice = (res.get("choices") or [{}])[0] if st == 200 else {}
            if choice.get("finish_reason") == "length":
                break                                       # the cap ran out: asking again won't help,
                                                            # and a cut answer is not kept, so a run
                                                            # with a bigger cap asks again
            if (choice.get("message") or {}).get("content"):
                json.dump(res, open(path(k), "w"), ensure_ascii=False)
                return k, res
            time.sleep(5 * (attempt + 1))
        print(f"{k}: no answer ({st}): {str(res)[:200]}")
        return k, None

    with ThreadPoolExecutor(workers) as pool:
        got = dict(pool.map(ask, items))
    cost = sum(((r or {}).get("usage") or {}).get("cost") or 0 for r in got.values() if r and not r.get("cached"))
    print(f"{sum(r is not None for r in got.values())} of {len(items)} answered; cost ${cost:.4f} for the new answers")
    return {k: (r["choices"][0].get("message") or {}).get("content") or "" for k, r in got.items() if r}


class Batch:
    """The prompts `items` ({key: prompt}) to `model`, in `folder`."""

    def __init__(self, env, folder, model, items, cap, effort=None, budget=None):
        self.env, self.folder, self.model, self.cap, self.effort = env, folder, model, cap, effort
        self.budget = budget                                # stop submitting past this spend, in $
        keys = sorted(items)
        self.chunks = [{k: items[k] for k in keys[i:i + CHUNK]} for i in range(0, len(keys), CHUNK)]
        os.makedirs(folder, exist_ok=True)

    def log(self, msg):
        line = time.strftime("%m-%d %H:%M ") + msg
        print(line, flush=True)
        with open(os.path.join(self.folder, "log.txt"), "a") as f:
            f.write(line + "\n")

    def spent(self):
        total = 0.0
        for i in range(len(self.chunks)):
            p = os.path.join(self.folder, f"chunk_{i:03d}", "results.json")
            if os.path.exists(p):
                total += (json.load(open(p)).get("usage") or {}).get("cost") or 0
        return total

    def run(self, poll=120):
        key = api_key(self.env)
        st, res = call(key, "GET", "/models")
        price = next(m["pricing"] for m in res["data"] if m["id"] == self.model + ":batch")
        per_row = 300 * float(price["prompt"]) + self.cap * float(price["completion"])
        self.log(f"start: {self.model}, {sum(map(len, self.chunks))} prompts in {len(self.chunks)} chunks")
        while True:
            pending, blocked = 0, False
            for i, items in enumerate(self.chunks):
                d = os.path.join(self.folder, f"chunk_{i:03d}")
                meta_path = os.path.join(d, "batch.json")
                if os.path.exists(os.path.join(d, "results.json")):
                    continue
                pending += 1
                if os.path.exists(meta_path):
                    meta = json.load(open(meta_path))
                    st, res = call(key, "GET", f"/batches/{meta['id']}")
                    status = res.get("status") if st == 200 else f"http {st}"
                    if status == "completed":
                        json.dump(res, open(os.path.join(d, "results.json"), "w"), ensure_ascii=False)
                        self.log(f"done chunk {i:03d}, cost {(res.get('usage') or {}).get('cost')}")
                    elif status in ("failed", "expired", "cancelled"):
                        self.log(f"{status} chunk {i:03d}: {json.dumps(res.get('error'))[:200]}; sending again")
                        os.rename(meta_path, os.path.join(d, f"batch_{status}_{int(time.time())}.json"))
                    continue
                if blocked:
                    continue
                if self.budget is not None and self.spent() >= self.budget:
                    blocked = True
                    self.log(f"budget of ${self.budget:.2f} reached; not sending chunk {i:03d}")
                    continue
                st, res = call(key, "GET", "/credits")
                avail = res["data"]["total_credits"] - res["data"]["total_usage"] if st == 200 else 0.0
                need = per_row * len(items)
                if avail < need * 1.02:
                    blocked = True
                    self.log(f"waiting: chunk {i:03d} needs a hold of ${need:.2f}; available ${avail:.2f}")
                    continue
                ids = {f"r{j:04d}": k for j, k in enumerate(items)}
                body = {"endpoint": "/v1/chat/completions", "model": self.model, "completion_window": "24h",
                        "requests": [{"custom_id": cid,
                                      "body": {"messages": [{"role": "user", "content": items[k]}],
                                               "max_tokens": self.cap,
                                               **({"reasoning": {"effort": self.effort}} if self.effort else {})}}
                                     for cid, k in ids.items()]}
                st, res = call(key, "POST", "/batches", body)
                if st in (200, 202):
                    os.makedirs(d, exist_ok=True)
                    json.dump(dict(id=res["id"], model=self.model, cap=self.cap, effort=self.effort, ids=ids,
                                   submitted=time.time()), open(meta_path, "w"), ensure_ascii=False)
                    self.log(f"submitted chunk {i:03d} ({len(items)} prompts) {res['id']}")
                    time.sleep(2)                           # let OpenRouter record the hold
                else:
                    blocked = True
                    self.log(f"waiting: chunk {i:03d} refused, http {st}: {str(res.get('error', ''))[:160]}")
            if pending == 0:
                self.log(f"all done, cost ${self.spent():.4f}")
                return
            time.sleep(poll)

    def answers(self):
        """{key: the text of the answer} of the chunks that are done."""
        return folder_answers(self.folder)


def folder_answers(folder, keep_cut=False):
    """{key: the text of the answer} of the done chunks of a batch folder. An answer that the
    output cap cut off is no answer, unless keep_cut."""
    out = {}

    def take(key, choice):
        text = (choice.get("message") or {}).get("content") or ""
        if keep_cut or (text.strip() and choice.get("finish_reason") != "length"):
            out[key] = text

    for name in sorted(os.listdir(folder)) if os.path.isdir(folder) else []:
        d = os.path.join(folder, name)
        if name.endswith(".json"):                          # an answer of the live API (`live`)
            take(name[:-5], (json.load(open(d)).get("choices") or [{}])[0])
        elif name.startswith("chunk_") and os.path.exists(os.path.join(d, "results.json")):
            ids = json.load(open(os.path.join(d, "batch.json")))["ids"]
            for x in json.load(open(os.path.join(d, "results.json"))).get("results") or []:
                take(ids.get(x["custom_id"]), ((x.get("response") or {}).get("body", {}).get("choices") or [{}])[0])
    return out
