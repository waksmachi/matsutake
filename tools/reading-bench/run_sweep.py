"""Run prompt variants of the reading task on decision models.

usage: python3 -I run_sweep.py ENV ITEMS MODELS OUT --variants P1,P2,... [--workers N] [--run TAG]
Each record keeps `probs`: the answer as probabilities over the item's own option keys (kana).
Resumes: (model, key, variant, run) already in OUT with status 200 are skipped.
"""
import json, sys, time, random, urllib.request, urllib.error, threading, argparse, string
from concurrent.futures import ThreadPoolExecutor

ap = argparse.ArgumentParser()
for x in ("env", "items", "models", "out"): ap.add_argument(x)
ap.add_argument("--variants", required=True); ap.add_argument("--workers", type=int, default=16)
ap.add_argument("--run", default="1")
a = ap.parse_args()
key = next(l.split("=", 1)[1].strip().strip('"\'') for l in open(a.env) if l.startswith("OPENROUTER_API_KEY="))
items = [json.loads(l) for l in open(a.items)]
models = [m.strip() for m in open(a.models) if m.strip() and not m.startswith("#")]
variants = a.variants.split(",")

EN = "The reading of the word in 【】 in this sentence"
JA = "【】の語のこの文での読み"

def state(it):
    return {"sentence": it["sentence"], "word": it["word"], "dictionary_form": it["dictionary_form"]}

def order(it, v):
    ks = list(it["options"])
    if v == "P2": random.Random(it["key"]).shuffle(ks)
    return ks

def build(it, v):
    """Returns (questions, decode) where decode(answers) gives probabilities over option keys."""
    ks = order(it, v)
    if v in ("P1", "P2", "P7"):
        crit = {k: it["options"][k] for k in ks}
        q = {"reading": {"type": "choice", "instructions": JA if v == "P7" else EN, "criteria": crit}}
        return q, lambda ans: ans["reading"].get("probabilities") or {ans["reading"]["choice"]: 1.0}
    if v == "P3":
        names = list(string.ascii_lowercase)[: len(ks)]
        crit = {n: f"read {k}: {it['options'][k]}" for n, k in zip(names, ks)}
        back = dict(zip(names, ks))
        q = {"reading": {"type": "choice", "instructions": EN, "criteria": crit}}
        return q, lambda ans: {back[n]: p for n, p in (ans["reading"].get("probabilities") or {ans["reading"]["choice"]: 1.0}).items()}
    if v == "P4":
        q = {"reading": {"type": "choice", "instructions": EN, "criteria": {k: None for k in ks}}}
        return q, lambda ans: ans["reading"].get("probabilities") or {ans["reading"]["choice"]: 1.0}
    if v == "P5":
        q = {"reading": {"type": "choice", "instructions": EN, "criteria": {k: it["options_rich"][k] for k in ks}}}
        return q, lambda ans: ans["reading"].get("probabilities") or {ans["reading"]["choice"]: 1.0}
    if v == "P6":
        qs = {f"q{i}": {"type": "noul", "instructions": f"The word in 【】 in this sentence is read {k}",
                        "criteria": {"true": f"It is read {k}: {it['options'][k]}", "false": f"It is not read {k}"}}
              for i, k in enumerate(ks)}
        def dec(ans):
            raw = {k: ans[f"q{i}"]["noul"] for i, k in enumerate(ks)}
            s = sum(raw.values()) or 1.0
            return {k: x / s for k, x in raw.items()}
        return qs, dec
    raise ValueError(v)

done = set()
try:
    for l in open(a.out):
        r = json.loads(l)
        if r.get("status") == 200 and "probs" in r: done.add((r["model_requested"], r["key"], r["variant"], r["run"]))
except FileNotFoundError:
    pass
lock = threading.Lock()

def call(it, model, v):
    qs, dec = build(it, v)
    body = json.dumps({"model": model, "state": state(it), "questions": qs}, ensure_ascii=False).encode()
    rec = dict(model_requested=model, key=it["key"], variant=v, run=a.run, sent_order=order(it, v))
    for attempt in range(5):
        t0 = time.time()
        req = urllib.request.Request("https://openrouter.ai/api/alpha/decisions", data=body, method="POST",
                                     headers={"Authorization": "Bearer " + key, "Content-Type": "application/json"})
        try:
            with urllib.request.urlopen(req, timeout=120) as resp:
                r = json.loads(resp.read())
            rec.update(status=200, latency=time.time() - t0, model=r.get("model"), usage=r.get("usage"), answers=r.get("answers"))
            try:
                rec["probs"] = dec(r["answers"])
            except Exception as e:
                rec.update(status=-2, error="decode: " + repr(e)[:300])
            break
        except urllib.error.HTTPError as e:
            rec.update(status=e.code, latency=time.time() - t0, error=e.read().decode(errors="replace")[:1000])
            if e.code not in (429, 500, 502, 503, 524, 529): break
        except Exception as e:
            rec.update(status=-1, latency=time.time() - t0, error=repr(e)[:1000])
        time.sleep(2 ** attempt + random.random())
    rec["attempts"] = attempt + 1
    with lock, open(a.out, "a") as f:
        f.write(json.dumps(rec, ensure_ascii=False) + "\n")
    return rec

tasks = [(it, m, v) for v in variants for m in models for it in items if (m, it["key"], v, a.run) not in done]
random.seed(0); random.shuffle(tasks)
print(len(tasks), "requests", file=sys.stderr, flush=True)
fails = 0
with ThreadPoolExecutor(a.workers) as ex:
    for n, r in enumerate(ex.map(lambda t: call(*t), tasks), 1):
        fails += r["status"] != 200
        if n % 1000 == 0: print(n, "done,", fails, "failed", file=sys.stderr, flush=True)
print("finished;", fails, "failed", file=sys.stderr)
