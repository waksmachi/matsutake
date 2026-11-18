"""Free-response G2P on the whole benchmark, in chunks, through OpenRouter's Batch API.

usage:
  fr_full.py run   ENV WORK     submit chunks as the credit allows, poll until all are done (logs WORK/full/log.txt)
  fr_full.py merge WORK         join the chunks with the 500-row sample runs and score all 13,536 rows

The prompt is read from fr_run.py, so it is the same as the sample runs. The 500 sample rows are not resent.
"""
import ast, json, os, sys, time, glob, subprocess, urllib.request, urllib.error

HERE = os.path.dirname(os.path.abspath(__file__))
PROMPT = next(n.value.value for n in ast.parse(open(os.path.join(HERE, "fr_run.py")).read()).body
              if isinstance(n, ast.Assign) and getattr(n.targets[0], "id", "") == "PROMPT")
CHUNK = 1000
MODELS = [   # priority order: (model, run name, max_tokens, reasoning effort, sample run reused for its 500 rows)
    ("openai/gpt-6.1-terra", "openai_gpt-6.1-terra_default", 1500, None, "openai_gpt-6.1-terra_default"),
    ("openai/gpt-6.1-sol", "openai_gpt-6.1-sol_default", 800, None, "openai_gpt-6.1-sol_default"),   # chunks 00-02 ran at 1500; their longest output was 203
    ("openai/gpt-6-luna", "openai_gpt-6-luna_default", 3000, None, "openai_gpt-6-luna_default_resubmit"),
    ("openai/gpt-6-luna", "openai_gpt-6-luna_high", 3000, "high", "openai_gpt-6-luna_high"),
    ("google/gemini-3.8-flash", "google_gemini-3.8-flash_default", 3000, None, "google_gemini-3.8-flash_default"),
]

def key(env):
    for l in open(env):
        if l.startswith("OPENROUTER_API_KEY="): return l.split("=", 1)[1].strip().strip('"')

def call(k, method, path, body=None):
    req = urllib.request.Request("https://openrouter.ai/api/v1" + path, method=method,
                                 data=json.dumps(body, ensure_ascii=False).encode() if body is not None else None,
                                 headers={"Authorization": "Bearer " + k, "Content-Type": "application/json"})
    try:
        with urllib.request.urlopen(req, timeout=300) as r: return r.status, json.loads(r.read())
    except urllib.error.HTTPError as e: return e.code, {"error": e.read().decode(errors="replace")[:1000]}
    except Exception as e: return 0, {"error": repr(e)[:300]}

def clean(text):
    lines = [l.strip() for l in (text or "").strip().splitlines() if l.strip()]
    if not lines: return ""
    l = lines[0]
    for p in ("読み：", "読み:"):
        if l.startswith(p): l = l[len(p):].strip()
    return l

def rows_left(W):
    sample = {json.loads(l)["key"] for l in open(f"{W}/fr/sample.jsonl")}
    return [json.loads(l) for l in open(f"{W}/hf/data/common_kanji_source.jsonl") if json.loads(l)["key"] not in sample]

def chunks(W):
    rows = rows_left(W)
    return [rows[i:i + CHUNK] for i in range(0, len(rows), CHUNK)]

def log(W, msg):
    line = time.strftime("%m-%d %H:%M ") + msg
    with open(f"{W}/full/log.txt", "a") as f: f.write(line + "\n")

def available(K):
    st, res = call(K, "GET", "/credits")
    if st != 200: return 0.0
    d = res["data"]; return d["total_credits"] - d["total_usage"]

def run(env, W):
    K = key(env); os.makedirs(f"{W}/full", exist_ok=True)
    cs = chunks(W)
    st, res = call(K, "GET", "/models")
    price = {m["id"]: m["pricing"] for m in res["data"]}
    def hold(model, cap, n):   # OpenRouter's worst case: every request uses the full output cap
        p = price[model + ":batch"]; return n * (300 * float(p["prompt"]) + cap * float(p["completion"]))
    log(W, f"start: {len(cs)} chunks per model, {sum(map(len, cs))} rows")
    while True:
        pending = 0
        for model, name, cap, effort, _ in MODELS:
            blocked = False                         # a model waits for credit on its own; cheaper chunks of later models still go in
            for i, rows in enumerate(cs):
                d = f"{W}/full/{name}/chunk_{i:02d}"; mf = f"{d}/batch.json"
                if os.path.exists(f"{d}/results.json"): continue
                pending += 1
                if os.path.exists(mf):
                    meta = json.load(open(mf))
                    st, res = call(K, "GET", f"/batches/{meta['id']}")
                    s = res.get("status") if st == 200 else f"http {st}"
                    if s == "completed":
                        json.dump(res, open(f"{d}/results.json", "w"), ensure_ascii=False)
                        log(W, f"done {name} chunk {i:02d} cost {(res.get('usage') or {}).get('cost')}")
                    elif s in ("failed", "expired", "cancelled"):
                        log(W, f"{s} {name} chunk {i:02d}: {json.dumps(res.get('error'))[:200]}; resubmitting")
                        os.rename(mf, f"{d}/batch_{s}_{int(time.time())}.json")
                    continue
                if blocked: continue
                need, avail = hold(model, cap, len(rows)), available(K)
                if avail < need * 1.02:
                    blocked = True
                    log(W, f"waiting: {name} chunk {i:02d} needs a hold of ${need:.2f}; available ${avail:.2f}")
                    continue
                ids = {f"r{j:04d}": r["key"] for j, r in enumerate(rows)}
                req = {"endpoint": "/v1/chat/completions", "model": model, "completion_window": "24h",
                       "requests": [{"custom_id": f"r{j:04d}",
                                     "body": {"messages": [{"role": "user", "content": PROMPT.format(text=r["text"])}],
                                              "max_tokens": cap, **({"reasoning": {"effort": effort}} if effort else {})}}
                                    for j, r in enumerate(rows)]}
                st, res = call(K, "POST", "/batches", req)
                if st in (200, 202):
                    os.makedirs(d, exist_ok=True)
                    json.dump(dict(id=res["id"], model=model, cap=cap, effort=effort, ids=ids, submitted=time.time()), open(mf, "w"), ensure_ascii=False)
                    log(W, f"submitted {name} chunk {i:02d} ({len(rows)} rows) {res['id']}")
                    time.sleep(30)                          # let OpenRouter record the hold before the next check
                else:
                    blocked = True
                    log(W, f"waiting: {name} chunk {i:02d} refused, http {st}: {res.get('error', '')[:160]}")
        if pending == 0:
            log(W, "ALL DONE"); return
        time.sleep(120)

def merge(W):
    ev = f"{W}/sudachi/.venv/bin/jkyb-eval"
    total = len(chunks(W))
    for model, name, cap, effort, sample_name in MODELS:
        out = f"{W}/full/{name}"; preds = {}; cost = 0.0; done = 0
        for i in range(total):
            d = f"{out}/chunk_{i:02d}"
            if not os.path.exists(f"{d}/results.json"): continue
            done += 1; meta = json.load(open(f"{d}/batch.json")); res = json.load(open(f"{d}/results.json"))
            cost += (res.get("usage") or {}).get("cost") or 0
            for x in res.get("results") or []:
                if x.get("response"):
                    preds[meta["ids"][x["custom_id"]]] = clean(x["response"]["body"]["choices"][0]["message"].get("content"))
        sample_dir = f"{W}/fr/runs/{sample_name}"
        for l in open(f"{sample_dir}/predictions.jsonl"):
            p = json.loads(l); preds[p["key"]] = p["yomi"]
        cost += json.load(open(f"{sample_dir}/results.json"))["usage"]["cost"]
        if done < total:
            print(f"{name}: {done} of {total} chunks done; not scored yet"); continue
        with open(f"{out}/predictions.jsonl", "w") as f:
            for k, y in preds.items(): f.write(json.dumps({"key": k, "yomi": y}, ensure_ascii=False) + "\n")
        subprocess.run([ev, "g2p", f"{out}/predictions.jsonl", "--dataset", f"{W}/hf/data/common_kanji_source.jsonl",
                        "--allow-missing", "--output-dir", f"{out}/eval"], check=True, capture_output=True)
        s = json.load(open(f"{out}/eval/summary.json"))
        print(f"{name}: {len(preds)} predictions, cost ${cost:.2f}")
        print("  ", json.dumps(s, ensure_ascii=False)[:600])

if __name__ == "__main__":
    if sys.argv[1] == "run": run(sys.argv[2], sys.argv[3])
    elif sys.argv[1] == "merge": merge(sys.argv[2])
    else: sys.exit(__doc__)
