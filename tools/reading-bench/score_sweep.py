"""Score a sweep. usage: python3 -I score_sweep.py ITEMS RESULTS [--json OUT]"""
import json, sys, math, statistics, collections, random
items = {json.loads(l)["key"]: json.loads(l) for l in open(sys.argv[1])}
R = collections.defaultdict(dict)          # (model, variant, run) -> key -> rec
for l in open(sys.argv[2]):
    r = json.loads(l)
    if r["key"] in items and r["status"] == 200 and "probs" in r:
        R[(r["model_requested"], r["variant"], r["run"])][r["key"]] = r
keys = sorted(items)
pairs = sorted({items[k]["pair"] for k in keys})
fold = {p: i % 5 for i, p in enumerate(random.Random(1).sample(pairs, len(pairs)))}
freq_ok = {k: items[k]["freq_pick"] in items[k]["gold"] for k in keys}

def top(p): return max(p, key=lambda o: (p[o], -list(p).index(o)))
def wilson(k, n, z=1.96):
    p = k / n; d = 1 + z * z / n; c = p + z * z / (2 * n); h = z * math.sqrt(p * (1 - p) / n + z * z / (4 * n * n))
    return (c - h) / d, (c + h) / d
def mcnemar(b, c):
    n = b + c
    return 1.0 if n == 0 else min(1.0, 2 * sum(math.comb(n, i) for i in range(min(b, c) + 1)) / 2 ** n)
def coverage(conf_ok, target):
    s = sorted(conf_ok, key=lambda x: -x[0]); best = 0; hit = 0
    for i, (c, ok) in enumerate(s, 1):
        hit += ok
        if hit / i >= target: best = i
    return best / len(s)
def ece(conf_ok, bins=10):
    e = 0
    for b in range(bins):
        xs = [(c, ok) for c, ok in conf_ok if b / bins <= c < (b + 1) / bins or (b == bins - 1 and c == 1)]
        if xs: e += len(xs) / len(conf_ok) * abs(statistics.mean(c for c, _ in xs) - statistics.mean(ok for _, ok in xs))
    return e

def norm(p, it):
    q = {o: max(p.get(o, 0.0), 0.0) for o in it["options"]}; s = sum(q.values())
    return {o: (x / s if s else 1 / len(q)) for o, x in q.items()}

def prior(it, beta):
    return {o: (it["ranks"][o] if it["ranks"][o] is not None else 10 ** 6) ** -beta for o in it["options"]}

def cv(model_probs, rule, grid):
    """5-fold CV by pair: pick the grid value best on 4 folds, score the 5th."""
    hits = 0
    for f in range(5):
        train = [k for k in keys if fold[items[k]["pair"]] != f]; testk = [k for k in keys if fold[items[k]["pair"]] == f]
        g = max(grid, key=lambda g: sum(rule(model_probs[k], items[k], g) in items[k]["gold"] for k in train))
        hits += sum(rule(model_probs[k], items[k], g) in items[k]["gold"] for k in testk)
    return hits

def rule_prior(p, it, beta):
    pr = prior(it, beta); return max(p, key=lambda o: math.log(max(p[o], 1e-6)) + math.log(pr[o]))
def rule_fallback(p, it, t):
    return top(p) if max(p.values()) >= t or it["freq_pick"] is None else it["freq_pick"]

models = sorted({m for m, _, _ in R})
variants = sorted({v for _, v, _ in R})
n = len(keys)
print(f"{n} items; frequency {sum(freq_ok.values())} ({sum(freq_ok.values())/n:.1%}); random "
      f"{sum(len(items[k]['gold'])/len(items[k]['options']) for k in keys)/n:.1%}")
out = {}
for m in models:
    print(f"\n== {m}")
    print(f"  {'var':4} {'n':>4} {'acc':>6} {'95% CI':>13} {'vs P1':>9} {'vs freq':>9} {'p':>6} {'NLL':>5} {'ECE':>5} {'cov95':>6} {'cov98':>6} {'1st':>5} {'$/1k':>6}")
    base = R.get((m, "P1", "1"), {})
    for v in variants:
        rs = R.get((m, v, "1"), {})
        if not rs: continue
        hit = {}; nll = []; co = []; first = 0; gfirst = 0; cost = 0
        for k in keys:
            it = items[k]
            if k not in rs: hit[k] = False; continue
            p = norm(rs[k]["probs"], it); t = top(p); hit[k] = t in it["gold"]
            nll.append(-math.log(max(sum(p[g] for g in it["gold"]), 1e-4)))
            co.append((max(p.values()), hit[k]))
            first += t == rs[k]["sent_order"][0]; gfirst += rs[k]["sent_order"][0] in it["gold"]
            cost += (rs[k].get("usage") or {}).get("cost") or 0
        acc = sum(hit.values()); lo, hi = wilson(acc, n)
        bh = {k: (k in base and top(norm(base[k]["probs"], items[k])) in items[k]["gold"]) for k in keys}
        w1 = sum(hit[k] and not bh[k] for k in keys); l1 = sum(bh[k] and not hit[k] for k in keys)
        wf = sum(hit[k] and not freq_ok[k] for k in keys); lf = sum(freq_ok[k] and not hit[k] for k in keys)
        row = dict(n=len(rs), acc=acc, lo=lo, hi=hi, nll=statistics.mean(nll), ece=ece(co), cov95=coverage(co, .95),
                   cov98=coverage(co, .98), first=first, gold_first=gfirst, cost_per_k=cost / len(rs) * 1000,
                   vs_freq=(wf, lf, mcnemar(wf, lf)), vs_p1=(w1, l1))
        out[(m, v)] = row
        print(f"  {v:4} {len(rs):>4} {acc/n:>6.1%} {lo:>6.1%}-{hi:<6.1%} {'+'+str(w1)+'/-'+str(l1):>9} {'+'+str(wf)+'/-'+str(lf):>9} "
              f"{mcnemar(wf, lf):>6.3f} {row['nll']:>5.2f} {row['ece']:>5.3f} {row['cov95']:>6.1%} {row['cov98']:>6.1%} "
              f"{first:>3}/{gfirst:<3} {row['cost_per_k']:>6.3f}")
    # repeat agreement
    r2 = R.get((m, "P1", "2"), {})
    common = [k for k in keys if k in base and k in r2]
    if common:
        agree = sum(top(norm(base[k]["probs"], items[k])) == top(norm(r2[k]["probs"], items[k])) for k in common)
        acc2 = sum(top(norm(r2[k]["probs"], items[k])) in items[k]["gold"] for k in common)
        print(f"  repeat of P1: same choice {agree}/{len(common)}; accuracy of the repeat {acc2/len(common):.1%}")
    # P8 combinations, per variant
    for v in variants:
        rs = R.get((m, v, "1"), {})
        if len(rs) < n: continue
        mp = {k: norm(rs[k]["probs"], items[k]) for k in keys}
        a_prior = cv(mp, rule_prior, [0, 0.05, 0.1, 0.2, 0.3, 0.5, 0.75, 1.0])
        a_fb = cv(mp, rule_fallback, [0, .4, .5, .6, .7, .8, .9, .95])
        out[(m, "P8:" + v)] = dict(prior=a_prior, fallback=a_fb)
        print(f"  P8 on {v}: with frequency prior {a_prior/n:.1%}, with frequency fallback {a_fb/n:.1%} (5-fold CV)")
    # order average P1+P2
    r1, r2_ = R.get((m, "P1", "1"), {}), R.get((m, "P2", "1"), {})
    if len(r1) == n and len(r2_) == n:
        avg = sum(top({o: (norm(r1[k]["probs"], items[k])[o] + norm(r2_[k]["probs"], items[k])[o]) / 2 for o in items[k]["options"]})
                  in items[k]["gold"] for k in keys)
        print(f"  P1 and P2 averaged: {avg/n:.1%}")
if "--json" in sys.argv:
    json.dump({f"{m}|{v}": r for (m, v), r in out.items()}, open(sys.argv[sys.argv.index("--json") + 1], "w"), indent=1)
