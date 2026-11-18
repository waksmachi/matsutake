"""usage: python3 -I summarize_filter.py ITEMS_JSONL RESULTS_JSONL"""
import json, sys, math, statistics, collections, random
items = {json.loads(l)["key"]: json.loads(l) for l in open(sys.argv[1])}
res = collections.defaultdict(lambda: collections.defaultdict(dict))   # model -> variant -> key -> rec
for l in open(sys.argv[2]):
    r = json.loads(l); res[r["model_requested"]][r.get("variant", "P1")][r["key"]] = r

def probs(r):
    if not r or r["status"] != 200: return None
    a = r["response"].get("answers", {}).get("reading", {})
    return a.get("probabilities") or ({a["choice"]: 1.0} if a.get("choice") else None)

def wilson(k, n, z=1.96):
    if n == 0: return (0, 0)
    p = k / n; d = 1 + z * z / n; c = p + z * z / (2 * n); h = z * math.sqrt(p * (1 - p) / n + z * z / (4 * n * n))
    return ((c - h) / d, (c + h) / d)

freq = {k: it["freq_pick"] in it["gold"] for k, it in items.items()}
out = []
for m, by in res.items():
    row = dict(model=m)
    hits = {}
    for v in ("P1", "P2"):
        ok = acc = first = 0; nll = []; cost = 0; lat = []; h = {}
        for k, it in items.items():
            r = by[v].get(k); p = probs(r)
            if r: lat.append(r["latency"])
            if p is None: h[k] = False; continue
            ok += 1; cost += r["response"].get("usage", {}).get("cost") or 0
            ch = max(p, key=p.get); h[k] = ch in it["gold"]; acc += h[k]
            sent = list(it["options"])
            if v == "P2": random.Random(k).shuffle(sent)
            first += ch == sent[0]
            nll.append(-math.log(max(sum(p.get(g, 0) for g in it["gold"]), 1e-4)))
        row[v] = dict(ok=ok, acc=acc, first=first, nll=statistics.mean(nll) if nll else float("nan"), cost=cost,
                      lat=statistics.median(lat) if lat else float("nan"))
        hits[v] = h
    # order-averaged: mean of P1 and P2 probabilities
    avg = 0; fw = fwn = 0
    for k, it in items.items():
        p1, p2 = probs(by["P1"].get(k)), probs(by["P2"].get(k))
        if not p1 or not p2: continue
        p = {o: (p1.get(o, 0) + p2.get(o, 0)) / 2 for o in it["options"]}
        avg += max(p, key=p.get) in it["gold"]
    # paired against the frequency baseline, on P2 (shuffled)
    b = sum(hits["P2"][k] and not freq[k] for k in items); c = sum(freq[k] and not hits["P2"][k] for k in items)
    row.update(avg=avg, win=b, loss=c,
               fw=sum(hits["P2"][k] for k in items if not freq[k]))
    out.append(row)

n = len(items); nf = sum(not v for v in freq.values())
out.sort(key=lambda r: (-r["P2"]["acc"], r["P2"]["nll"]))
print(f"{n} items; frequency baseline {sum(freq.values())} ({sum(freq.values())/n:.1%}); gold first in "
      f"{sum(next(iter(it['options'])) in it['gold'] for it in items.values())}")
print(f"{'model':46} {'P1':>4} {'P2':>4} {'P2 95% CI':>11} {'avg':>4} {'1st P1/P2':>9} {'NLL P2':>6} {'freq✗':>6} {'vs freq':>8} {'$/1k':>6} {'p50s':>5}")
for r in out:
    lo, hi = wilson(r["P2"]["acc"], n)
    cost_k = (r["P1"]["cost"] + r["P2"]["cost"]) / max(1, r["P1"]["ok"] + r["P2"]["ok"]) * 1000
    print(f"{r['model']:46} {r['P1']['acc']:>4} {r['P2']['acc']:>4} {lo:>5.0%}-{hi:<5.0%} {r['avg']:>4} "
          f"{r['P1']['first']:>4}/{r['P2']['first']:<4} {r['P2']['nll']:>6.2f} {r['fw']:>3}/{nf:<2} {'+'+str(r['win'])+'/-'+str(r['loss']):>8} "
          f"{cost_k:>6.3f} {r['P2']['lat']:>5.1f}")
    for v in ("P1", "P2"):
        if r[v]["ok"] < n: print(f"    {v}: {n - r[v]['ok']} requests failed")
