"""usage: python3 -I score_probe.py ITEMS_JSONL RESULTS_JSONL"""
import json, sys, math, statistics, collections
items = {json.loads(l)["key"]: json.loads(l) for l in open(sys.argv[1])}
VARIANT = sys.argv[3] if len(sys.argv) > 3 else "P1"
res = collections.defaultdict(dict)
for l in open(sys.argv[2]):
    r = json.loads(l)
    if r.get("variant", "P1") != VARIANT: continue
    res[r["model_requested"]][r["key"]] = r     # last record wins
rows = []
for m, by in res.items():
    ok = acc = facc = fn = first = 0; nll = []; pg = []; cost = 0.0; lat = []; errs = collections.Counter(); built = set()
    for k, r in by.items():
        it = items[k]; lat.append(r["latency"])
        if r["status"] != 200:
            errs[str(r["status"]) + " " + (r.get("error") or "")[:90]] += 1; continue
        resp = r["response"]; built.add(resp.get("model")); cost += resp.get("usage", {}).get("cost") or 0
        ans = resp.get("answers", {}).get("reading", {})
        ch = ans.get("choice"); pr = ans.get("probabilities") or {}
        if ch not in it["options"]:
            errs["bad choice " + repr(ch)[:40]] += 1; continue
        ok += 1
        hit = ch in it["gold"]; acc += hit
        if it["freq_pick"] not in it["gold"]: fn += 1; facc += hit
        sent = list(it["options"])
        if VARIANT == "P2":
            import random as _r; _r.Random(k).shuffle(sent)
        first += ch == sent[0]
        p = sum(pr.get(g, 0) for g in it["gold"]); pg.append(p); nll.append(-math.log(max(p, 1e-4)))
    n = len(by)
    rows.append((m, n, ok, acc, facc, fn, first, statistics.mean(pg) if pg else 0, statistics.mean(nll) if nll else 0,
                 cost, statistics.median(lat), errs, built))
rows.sort(key=lambda r: (-r[3], r[8]))
print(f"{'model':48} {'ok':>5} {'acc':>5} {'freq✗':>6} {'1st':>4} {'P(gold)':>7} {'NLL':>5} {'cost$':>8} {'p50s':>5}")
for m, n, ok, acc, facc, fn, first, pg, nll, cost, lat, errs, built in rows:
    print(f"{m:48} {ok:>2}/{n:<2} {acc:>5} {facc:>3}/{fn:<2} {first:>4} {pg:>7.2f} {nll:>5.2f} {cost:>8.5f} {lat:>5.1f}")
    for e, c in errs.items(): print(f"    {c} × {e}")
base = sum(it["freq_pick"] in it["gold"] for it in items.values())
print("frequency baseline:", base, "/", len(items), "; random:", round(sum(len(i['gold'])/len(i['options']) for i in items.values()), 1))
print("total cost $", round(sum(r[9] for r in rows), 4))
