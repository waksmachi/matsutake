"""Send probe items to decision models (variant P1).

usage: python3 -I run_probe.py ENV_FILE ITEMS_JSONL MODELS_TXT OUT_JSONL [--limit N] [--workers N]
Resumes: (model, key) pairs already in OUT_JSONL with status 200 are skipped.
"""
import json, sys, time, random, urllib.request, urllib.error, threading, argparse
from concurrent.futures import ThreadPoolExecutor

ap = argparse.ArgumentParser()
ap.add_argument("env"); ap.add_argument("items"); ap.add_argument("models"); ap.add_argument("out")
ap.add_argument("--state-string", action="store_true", help="send the state as 1 string, for models that reject objects")
ap.add_argument("--shuffle", action="store_true", help="shuffle the options with a fixed seed per item (variant P2)")
ap.add_argument("--extra", default="", help="JSON merged into the request body")
ap.add_argument("--variant", default="", help="label for the records; defaults to P1 or P2")
ap.add_argument("--limit", type=int, default=0); ap.add_argument("--workers", type=int, default=12)
a = ap.parse_args()
key = next(l.split("=", 1)[1].strip().strip('"\'') for l in open(a.env) if l.startswith("OPENROUTER_API_KEY="))
items = [json.loads(l) for l in open(a.items)][: a.limit or None]
models = [m.strip() for m in open(a.models) if m.strip() and not m.startswith("#")]
done = set()
try:
    for l in open(a.out):
        r = json.loads(l)
        if r.get("status") == 200: done.add((r["model_requested"], r["key"], r.get("variant", "P1")))
except FileNotFoundError:
    pass
lock = threading.Lock()
VARIANT = a.variant or ("P2" if a.shuffle else "P1")
EXTRA = json.loads(a.extra) if a.extra else {}

def request(item, model):
    state = {"sentence": item["sentence"], "word": item["word"], "dictionary_form": item["dictionary_form"]}
    if a.state_string:
        state = f"Sentence: {state['sentence']}\nWord: {state['word']}\nDictionary form: {state['dictionary_form']}"
    return {"model": model,
            "state": state,
            "questions": {"reading": {"type": "choice",
                                      "instructions": "The reading of the word in 【】 in this sentence",
                                      "criteria": options(item)}}}

def options(item):
    if not a.shuffle: return item["options"]
    ks = list(item["options"]); random.Random(item["key"]).shuffle(ks)
    return {k: item["options"][k] for k in ks}

def call(item, model):
    body = json.dumps({**request(item, model), **EXTRA}, ensure_ascii=False).encode()
    rec = dict(model_requested=model, key=item["key"], variant=VARIANT)
    for attempt in range(4):
        t0 = time.time()
        req = urllib.request.Request("https://openrouter.ai/api/alpha/decisions", data=body, method="POST",
                                     headers={"Authorization": "Bearer " + key, "Content-Type": "application/json"})
        try:
            with urllib.request.urlopen(req, timeout=90) as resp:
                rec.update(status=resp.status, latency=time.time() - t0, response=json.loads(resp.read()))
            break
        except urllib.error.HTTPError as e:
            rec.update(status=e.code, latency=time.time() - t0, error=e.read().decode(errors="replace")[:2000])
            if e.code not in (429, 500, 502, 503, 524, 529): break
        except Exception as e:
            rec.update(status=-1, latency=time.time() - t0, error=repr(e)[:2000])
        time.sleep(2 ** attempt + random.random())
    rec["attempts"] = attempt + 1
    with lock, open(a.out, "a") as f:
        f.write(json.dumps(rec, ensure_ascii=False) + "\n")
    return rec

tasks = [(i, m) for m in models for i in items if (m, i["key"], VARIANT) not in done]
random.seed(0); random.shuffle(tasks)
print(len(tasks), "requests", file=sys.stderr)
with ThreadPoolExecutor(a.workers) as ex:
    for n, r in enumerate(ex.map(lambda t: call(*t), tasks), 1):
        if n % 50 == 0 or len(tasks) < 10:
            print(n, r["model_requested"], r["status"], file=sys.stderr)
