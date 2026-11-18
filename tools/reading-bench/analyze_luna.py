"""usage: python3 -I analyze_luna.py DEV_ITEMS DEV_RESULTS TEST_ITEMS TEST_RESULTS MODEL ERRORS_OUT"""
import json, sys, math, random, collections, statistics
dev_i, dev_r, test_i, test_r, model, err_out = sys.argv[1:7]

def load(ip, rp):
    items = {json.loads(l)["key"]: json.loads(l) for l in open(ip)}
    res = collections.defaultdict(dict)
    for l in open(rp):
        r = json.loads(l)
        if r["model_requested"] == model and r["run"] == "1" and r["status"] == 200 and "probs" in r and r["key"] in items:
            res[r["variant"]][r["key"]] = r
    return items, res

def norm(p, it):
    q = {o: max(p.get(o, 0.0), 0.0) for o in it["options"]}; s = sum(q.values()) or 1
    return {o: x / s for o, x in q.items()}
def top(p): return max(p, key=lambda o: (p[o], -list(p).index(o)))

def boot(items, hit, n=2000):
    pairs = collections.defaultdict(list)
    for k in items: pairs[items[k]["pair"]].append(k)
    ps = list(pairs); rng = random.Random(0); accs = []
    for _ in range(n):
        ks = [k for p in (rng.choice(ps) for _ in ps) for k in pairs[p]]
        accs.append(sum(hit[k] for k in ks) / len(ks))
    accs.sort(); return accs[int(.025 * n)], accs[int(.975 * n)]

def threshold_for(conf_ok, target):
    s = sorted(conf_ok, key=lambda x: -x[0]); hit = 0; best = None
    for i, (c, ok) in enumerate(s, 1):
        hit += ok
        if hit / i >= target: best = c
    return best

D, DR = load(dev_i, dev_r); T, TR = load(test_i, test_r)
print(f"model {model}")
for v in ("P1", "P2", "P5"):
    rs = TR.get(v, {})
    if not rs: continue
    hit = {}; conf = {}
    for k, it in T.items():
        if k in rs:
            p = norm(rs[k]["probs"], it); hit[k] = top(p) in it["gold"]; conf[k] = max(p.values())
        else:
            hit[k] = False; conf[k] = 0
    n = len(T); acc = sum(hit.values()) / n; lo, hi = boot(T, hit)
    freq = {k: T[k]["freq_pick"] in T[k]["gold"] for k in T}
    w = sum(hit[k] and not freq[k] for k in T); l = sum(freq[k] and not hit[k] for k in T)
    print(f"\n== {v}: test {len(rs)}/{n} answered; accuracy {acc:.1%} (95% CI by pair {lo:.1%}-{hi:.1%}); "
          f"frequency {sum(freq.values())/n:.1%}; against frequency +{w} -{l}")
    for field in ("category", "source"):
        g = collections.defaultdict(list)
        for k in T: g[T[k][field]].append(hit[k])
        print("  by " + field + ": " + "; ".join(f"{c} {sum(x)/len(x):.1%} of {len(x)}" for c, x in sorted(g.items())))
    g = collections.defaultdict(list)
    for k in T: g[min(len(T[k]["options"]), 5)].append(hit[k])
    print("  by options: " + "; ".join(f"{c}{'+' if c == 5 else ''} {sum(x)/len(x):.1%} of {len(x)}" for c, x in sorted(g.items())))
    # thresholds chosen on dev, applied to test
    dv = DR.get(v, {})
    if dv:
        dco = [(max(norm(dv[k]["probs"], D[k]).values()), top(norm(dv[k]["probs"], D[k])) in D[k]["gold"]) for k in D if k in dv]
        for target in (.95, .98, .99):
            t = threshold_for(dco, target)
            if t is None: continue
            sel = [k for k in T if conf[k] >= t]
            print(f"  threshold for {target:.0%} on dev = {t:.2f}: on test labels {len(sel)/n:.1%} at {sum(hit[k] for k in sel)/max(1,len(sel)):.1%}")
    cost = sum((r.get("usage") or {}).get("cost") or 0 for r in rs.values())
    print(f"  cost ${cost:.3f}; median latency {statistics.median(r['latency'] for r in rs.values()):.2f}s")
    # all informative rows: dev + test
    dv_hit = {k: top(norm(dv[k]["probs"], D[k])) in D[k]["gold"] for k in D if k in dv}
    if len(dv_hit) == len(D):
        print(f"  all {len(D)+n} rows (dev and test): {(sum(dv_hit.values()) + sum(hit.values()))/(len(D)+n):.1%}")
    if v == "P1":
        with open(err_out, "w") as f:
            for k in T:
                if not hit[k]:
                    p = norm(rs[k]["probs"], T[k]) if k in rs else {}
                    f.write(json.dumps(dict(key=k, category=T[k]["category"], source=T[k]["source"], sentence=T[k]["sentence"],
                                            gold=T[k]["gold"], chose=top(p) if p else None, conf=round(max(p.values()), 2) if p else None,
                                            probs={o: round(x, 2) for o, x in p.items()}, options=T[k]["options"]), ensure_ascii=False) + "\n")
