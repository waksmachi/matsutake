"""Free-response G2P on JKYB-Parakeet rows, through OpenRouter, with Parakeet's own LLM prompt.

usage:
  fr_run.py probe  ENV SAMPLE MODEL OUT.jsonl [--n 3] [--effort E]     sync calls, logs usage and reasoning tokens
  fr_run.py submit ENV SAMPLE MODEL RUN_DIR [--effort E]               submits 1 batch, writes RUN_DIR/batch.json
  fr_run.py fetch  ENV RUN_DIR                                         polls once; when done writes results and predictions
  fr_run.py live   ENV SAMPLE MODEL RUN_DIR [--effort E] [--workers 8]  regular (not batch) calls for each row;
                                                                       writes the same results and predictions
"""
import json, sys, os, time, argparse, urllib.request, urllib.error

PROMPT = """次の日本語の文章について、文脈に合う読みを文全体にわたってカタカナで出力してください。
- 入力の内容を省略、要約、言い換えしないでください。
- 数字や英字も、文脈に合う読みへ変換してください。
- 助詞の「は」と「へ」は、発音どおり「ワ」と「エ」にしてください。
- 読み以外の説明や注釈は出力しないでください。
例：
文章：今日は、晴れです。
読み：キョウワ、ハレデス。
文章：{text}
読み："""

def key(env):
    for l in open(env):
        if l.startswith("OPENROUTER_API_KEY="): return l.split("=", 1)[1].strip().strip('"')
    sys.exit("no OPENROUTER_API_KEY in " + env)

def call(k, method, path, body=None, timeout=300):
    req = urllib.request.Request("https://openrouter.ai/api/v1" + path, method=method,
                                 data=json.dumps(body, ensure_ascii=False).encode() if body is not None else None,
                                 headers={"Authorization": "Bearer " + k, "Content-Type": "application/json"})
    try:
        with urllib.request.urlopen(req, timeout=timeout) as r: return r.status, json.loads(r.read())
    except urllib.error.HTTPError as e:
        return e.code, {"error": e.read().decode(errors="replace")[:2000]}

def body(row, effort):
    b = {"messages": [{"role": "user", "content": PROMPT.format(text=row["text"])}], "max_tokens": a.max_tokens}
    if effort: b["reasoning"] = {"effort": effort}
    return b

def clean(text):
    lines = [l.strip() for l in (text or "").strip().splitlines() if l.strip()]
    if not lines: return ""
    l = lines[0]
    for p in ("読み：", "読み:"):
        if l.startswith(p): l = l[len(p):].strip()
    return l

def usage_row(u):
    d = (u or {}).get("completion_tokens_details") or {}
    return dict(prompt=u.get("prompt_tokens"), completion=u.get("completion_tokens"),
                reasoning=d.get("reasoning_tokens"), cost=u.get("cost"))

ap = argparse.ArgumentParser(); ap.add_argument("cmd"); ap.add_argument("env"); ap.add_argument("rest", nargs="*")
ap.add_argument("--n", type=int, default=3); ap.add_argument("--effort", default="")
ap.add_argument("--workers", type=int, default=8)
ap.add_argument("--max-tokens", type=int, default=3000, help="guards against runaway reasoning; the probe peaked near 1,100")
a = ap.parse_args(); K = key(a.env)

if a.cmd == "probe":
    sample, model, out = a.rest
    rows = [json.loads(l) for l in open(sample)]
    strata = json.load(open(os.path.join(os.path.dirname(sample), "strata.json")))["strata"]
    rows = [r for r in rows if strata[r["key"]] == "ambiguous"][: a.n]
    with open(out, "a") as f:
        for r in rows:
            t = time.time(); st, res = call(K, "POST", "/chat/completions", {"model": model, **body(r, a.effort)})
            rec = dict(model=model, effort=a.effort or "default", key=r["key"], status=st, latency=round(time.time() - t, 1))
            if st == 200:
                m = res["choices"][0]["message"]
                rec |= dict(yomi=clean(m.get("content")), gold=r["yomi"], served=res.get("model"),
                            provider=res.get("provider"), **usage_row(res.get("usage")))
            else: rec["error"] = res.get("error", "")[:500]
            f.write(json.dumps(rec, ensure_ascii=False) + "\n"); f.flush()
            print(json.dumps({k: rec.get(k) for k in ("model", "status", "reasoning", "completion", "cost", "latency", "yomi")}, ensure_ascii=False))

elif a.cmd == "submit":
    sample, model, run = a.rest
    os.makedirs(run, exist_ok=True)
    rows = [json.loads(l) for l in open(sample)]
    req = {"endpoint": "/v1/chat/completions", "model": model, "completion_window": "24h",
           "requests": [{"custom_id": f"r{i:04d}", "body": body(r, a.effort)} for i, r in enumerate(rows)]}
    st, res = call(K, "POST", "/batches", req)
    json.dump(dict(model=model, effort=a.effort or "default", submitted=time.time(), status=st, response=res,
                   ids={f"r{i:04d}": r["key"] for i, r in enumerate(rows)}),
              open(os.path.join(run, "batch.json"), "w"), ensure_ascii=False, indent=1)
    print(st, json.dumps(res, ensure_ascii=False)[:400])

elif a.cmd == "fetch":
    (run,) = a.rest
    meta = json.load(open(os.path.join(run, "batch.json")))
    bid = meta["response"]["id"]
    st, res = call(K, "GET", f"/batches/{bid}")
    print(run, st, res.get("status"), json.dumps(res.get("request_counts") or {}), json.dumps(res.get("usage") or {}))
    if st == 200 and res.get("status") == "completed":
        json.dump(res, open(os.path.join(run, "results.json"), "w"), ensure_ascii=False)
        with open(os.path.join(run, "predictions.jsonl"), "w") as f:
            for x in res.get("results") or []:
                if x.get("response"):
                    m = x["response"]["body"]["choices"][0]["message"]
                    f.write(json.dumps({"key": meta.get("ids", {}).get(x["custom_id"], x["custom_id"]), "yomi": clean(m.get("content"))}, ensure_ascii=False) + "\n")
elif a.cmd == "live":
    from concurrent.futures import ThreadPoolExecutor
    sample, model, run = a.rest
    os.makedirs(run, exist_ok=True)
    rows = [json.loads(l) for l in open(sample)]

    def one(r):
        for attempt in range(6):
            st, res = call(K, "POST", "/chat/completions", {"model": model, "usage": {"include": True}, **body(r, a.effort)})
            if st == 200 and res.get("choices"):
                m = res["choices"][0]["message"]
                return dict(key=r["key"], status=st, yomi=clean(m.get("content")),
                            finish=res["choices"][0].get("finish_reason"), **usage_row(res.get("usage")))
            if st not in (408, 429, 500, 502, 503, 504) and st != 200:
                return dict(key=r["key"], status=st, error=str(res.get("error", ""))[:500])
            time.sleep(2 ** attempt)
        return dict(key=r["key"], status=st, error=str(res.get("error", res))[:500])

    with ThreadPoolExecutor(a.workers) as pool:
        recs = list(pool.map(one, rows))
    ok = [r for r in recs if "yomi" in r]
    cost = sum(r.get("cost") or 0 for r in ok)
    json.dump(dict(model=model, effort=a.effort or "default", live=True, results=recs,
                   usage=dict(cost=cost, completion=sum(r.get("completion") or 0 for r in ok),
                              reasoning=sum(r.get("reasoning") or 0 for r in ok))),
              open(os.path.join(run, "results.json"), "w"), ensure_ascii=False, indent=1)
    with open(os.path.join(run, "predictions.jsonl"), "w") as f:
        for r in ok:
            f.write(json.dumps({"key": r["key"], "yomi": r["yomi"]}, ensure_ascii=False) + "\n")
    print(f"{len(ok)} of {len(rows)} read, {len(rows) - len(ok)} failed, cost ${cost:.4f}")
    for r in recs:
        if "error" in r: print("  failed", r["key"], r["status"], r["error"][:200])
else:
    sys.exit(__doc__)
